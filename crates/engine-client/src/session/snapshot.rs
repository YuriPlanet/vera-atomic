// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_render_proto::{
    Entity, EntityMeter, Gauge, Handle, Layer, MeterError, RenderFramePacket,
};
use engine_sim::UiObservationError;

use super::SessionHost;
use crate::presentation::{AudioRule, audio_triggers};

pub(super) fn render_layer(layer: engine_sim::Layer) -> Layer {
    match layer {
        engine_sim::Layer::Ground => Layer::Ground,
        engine_sim::Layer::Air => Layer::Air,
        engine_sim::Layer::Subterranean => Layer::Subterranean,
    }
}

impl SessionHost {
    pub fn visual_alpha(&self) -> Vec<Option<i64>> {
        self.rules
            .templates()
            .iter()
            .map(|entity| entity.alpha)
            .collect()
    }

    pub fn snapshot(&self) -> RenderFramePacket {
        self.snapshot_with_audio(&[])
    }

    pub fn snapshot_with_audio(&self, audio: &[AudioRule]) -> RenderFramePacket {
        self.snapshot_with_budget(audio, 65_536)
    }

    pub(super) fn snapshot_with_budget(
        &self,
        audio: &[AudioRule],
        mut meter_budget: usize,
    ) -> RenderFramePacket {
        let mut entities = Vec::new();
        let mut meters = Vec::new();
        let mut meter_errors = Vec::new();
        let mut meter_budget_exhausted = false;
        let bounds = self.map().bounds();
        self.sim.visit_render_entities(|view| {
            if bounds
                .and_then(|bounds| bounds.index(view.pose.position.cell_floor()))
                .is_none()
            {
                return;
            }
            let handle = Handle(view.entity.to_wire());
            entities.push(Entity {
                handle,
                x: view.pose.position.x.to_bits(),
                y: view.pose.position.y.to_bits(),
                z: view.pose.z.to_bits(),
                layer: render_layer(view.pose.layer),
                surface_id: view.pose.surface_id,
                facing: view.facing,
                house: view.owner.0,
                template_id: view.template.0,
                blueprint_pending: view.blueprint_pending,
                health: view
                    .health
                    .map(|(current, maximum)| Gauge { current, maximum }),
                turret_facing: None,
                teleport_seq: view.teleport_seq,
            });
            if meter_budget_exhausted {
                return;
            }
            let result = view.visit_bindings(&mut meter_budget, |value| match value {
                Ok(value) => meters.push(EntityMeter {
                    entity: handle,
                    binding: value.binding.0,
                    slot: value.slot.0,
                    counter: value.counter.0,
                    value: value.value,
                    min: value.min,
                    max: value.max,
                }),
                Err(error) => meter_errors.push(MeterError {
                    entity: handle,
                    binding: Some(error.binding.0),
                }),
            });
            match result {
                Err(UiObservationError::BudgetExceeded) => meter_budget_exhausted = true,
                Err(_) => meter_errors.push(MeterError {
                    entity: handle,
                    binding: None,
                }),
                Ok(()) => {}
            }
        });
        let mut transient_fx = self.presentation_frame();
        transient_fx.audio_triggers = audio_triggers(&transient_fx.cues, audio);
        RenderFramePacket {
            frame: self.sim.frame(),
            entities,
            meters,
            meter_errors,
            meter_budget_exhausted,
            transient_fx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_the_frame_protocol_layer_values() {
        assert_eq!(render_layer(engine_sim::Layer::Ground), Layer::Ground);
        assert_eq!(render_layer(engine_sim::Layer::Air), Layer::Air);
        assert_eq!(
            render_layer(engine_sim::Layer::Subterranean),
            Layer::Subterranean,
        );
    }
}
