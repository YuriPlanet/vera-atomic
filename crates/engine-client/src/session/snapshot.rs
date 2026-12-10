// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_render_proto::{
    AimIntent, AimTarget, Entity, EntityMeter, Gauge, Handle, Layer, MeterError, RenderFramePacket,
    ResourceCell,
    fx::{Cue, CueKind},
};
use engine_sim::{HouseId, UiObservationError};
use std::collections::{BTreeMap, BTreeSet};

use super::SessionHost;
use crate::presentation::{AudioRule, audio_triggers};
mod fog;
#[cfg(test)]
mod tests_fog;

pub(super) fn render_layer(layer: engine_sim::Layer) -> Layer {
    match layer {
        engine_sim::Layer::Ground => Layer::Ground,
        engine_sim::Layer::Air => Layer::Air,
        engine_sim::Layer::Subterranean => Layer::Subterranean,
    }
}

impl SessionHost {
    pub fn snapshot(&self) -> RenderFramePacket {
        self.snapshot_with_audio(&[])
    }

    pub fn snapshot_with_audio(&self, audio: &[AudioRule]) -> RenderFramePacket {
        self.snapshot_with_budget(audio, 65_536)
    }

    pub fn snapshot_for(
        &self,
        observer: HouseId,
        previous: Option<&RenderFramePacket>,
    ) -> RenderFramePacket {
        let mut frame = RenderFramePacket::default();
        self.snapshot_for_into(observer, previous, &mut frame);
        frame
    }

    pub(crate) fn snapshot_for_into(
        &self,
        observer: HouseId,
        previous: Option<&RenderFramePacket>,
        frame: &mut RenderFramePacket,
    ) {
        if self.houses().get(observer.0 as usize).is_none() {
            clear_packet(frame);
            frame.frame = self.sim.frame();
            frame.observer = Some(observer.0);
            frame.fog = fog::invalid_view(self, observer);
            frame.radar_enabled = false;
            return;
        }
        self.snapshot_observed_into(&[], 65_536, Some(observer), frame);
        if let Some(view) = &frame.fog {
            let previous = previous.filter(|previous| {
                previous.observer == Some(observer.0)
                    && previous.frame.checked_add(1) == Some(frame.frame)
            });
            let allow_old = |entity: &Entity| {
                self.rules
                    .templates()
                    .get(entity.template_id as usize)
                    .is_some_and(|def| def.visibility_hidden_tag.is_none())
            };
            fog::retain_cues(
                &mut frame.transient_fx.cues,
                &frame.entities,
                previous,
                view,
                allow_old,
            );
            frame.transient_fx.dropped = 0;
            for (sequence, cue) in frame.transient_fx.cues.iter_mut().enumerate() {
                cue.sequence = sequence as u32;
            }
            frame.transient_fx.audio_triggers.clear();
        } else if !frame.transient_fx.cues.is_empty()
            && (frame
                .transient_fx
                .cues
                .iter()
                .any(|cue| matches!(cue.kind, CueKind::EntityTransformed { .. }))
                || self
                    .rules
                    .templates()
                    .iter()
                    .any(|def| def.visibility_hidden_tag.is_some()))
        {
            let previous = previous.filter(|old| {
                old.observer == Some(observer.0) && old.frame.checked_add(1) == Some(frame.frame)
            });
            let allow_old = |entity: &Entity| {
                self.rules
                    .templates()
                    .get(entity.template_id as usize)
                    .is_some_and(|def| def.visibility_hidden_tag.is_none())
            };
            let transforms_only = !self
                .rules
                .templates()
                .iter()
                .any(|def| def.visibility_hidden_tag.is_some());
            retain_observed_cues(
                &mut frame.transient_fx.cues,
                &frame.entities,
                previous,
                transforms_only,
                allow_old,
            );
        }
    }

    pub(super) fn snapshot_with_budget(
        &self,
        audio: &[AudioRule],
        meter_budget: usize,
    ) -> RenderFramePacket {
        let mut frame = RenderFramePacket::default();
        self.snapshot_observed_into(audio, meter_budget, None, &mut frame);
        frame
    }

    fn snapshot_observed_into(
        &self,
        audio: &[AudioRule],
        mut meter_budget: usize,
        observer: Option<HouseId>,
        frame: &mut RenderFramePacket,
    ) {
        let mut entities = std::mem::take(&mut frame.entities);
        let mut meters = std::mem::take(&mut frame.meters);
        let mut meter_errors = std::mem::take(&mut frame.meter_errors);
        entities.clear();
        meters.clear();
        meter_errors.clear();
        let mut meter_budget_exhausted = false;
        let mut visibility_budget = 65_536;
        let bounds = self.map().playable_bounds();
        let fog_enabled = self.sim.fog_mode().is_some();
        let allies = if fog_enabled {
            observer
                .and_then(|house| self.sim.fog_allied_mask(house))
                .unwrap_or(0)
        } else {
            0
        };
        let fog = observer.filter(|_| fog_enabled).and_then(|house| {
            fog::view(self, house, allies).or_else(|| fog::invalid_view(self, house))
        });
        let mut resources = Vec::new();
        let mut aim_intents = Vec::new();
        self.sim.visit_tile_resources(|view| {
            if fog.as_ref().is_some_and(|fog| {
                fog.get(view.cell.x, view.cell.y) != engine_render_proto::fog::FogCell::Visible
            }) {
                return;
            }
            if self.map().is_playable(view.cell) == Some(false) {
                return;
            }
            if let Some(cell) = self.map().cell(view.cell) {
                resources.push(ResourceCell {
                    x: view.cell.x,
                    y: view.cell.y,
                    height: cell.height,
                    resource: view.resource.0,
                    amount: view.amount,
                    capacity: view.capacity,
                });
            }
        });
        self.sim.visit_render_entities(|view| {
            if fog.as_ref().is_some_and(|fog| {
                let allied = 1_u32
                    .checked_shl(view.owner.0)
                    .is_some_and(|bit| fog.allied_houses & bit != 0);
                let cell = view.pose.position.cell_floor();
                !allied && fog.get(cell.x, cell.y) != engine_render_proto::fog::FogCell::Visible
            }) {
                return;
            }
            if view.blueprint_pending && observer.is_some_and(|house| house != view.owner) {
                return;
            }
            if observer.is_some_and(|house| {
                self.sim
                    .visible_to(house, view.entity, &mut visibility_budget)
                    != Ok(true)
            }) {
                return;
            }
            if self.map().is_playable(view.pose.position.cell_floor()) == Some(false) {
                return;
            }
            if bounds
                .and_then(|bounds| bounds.index(view.pose.position.cell_floor()))
                .is_none()
            {
                return;
            }
            let handle = Handle(view.entity.to_wire());
            if let Some(target) = view.aim_target() {
                let target = match target {
                    engine_sim::RenderAimTarget::Entity(id) => {
                        AimTarget::Entity(Handle(id.to_wire()))
                    }
                    engine_sim::RenderAimTarget::Cell(cell) => AimTarget::Cell {
                        x: cell.x,
                        y: cell.y,
                    },
                };
                aim_intents.push(AimIntent {
                    source: handle,
                    target,
                });
            }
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
        if observer.is_some() {
            retain_observed_aims(&mut aim_intents, &entities);
            if let Some(fog) = &fog {
                aim_intents.retain(|intent| match intent.target {
                    AimTarget::Cell { x, y } => {
                        fog.get(x, y) == engine_render_proto::fog::FogCell::Visible
                    }
                    AimTarget::Entity(_) => true,
                });
            }
        }
        if observer.is_none() {
            transient_fx.audio_triggers = audio_triggers(&transient_fx.cues, audio);
        }
        *frame = RenderFramePacket {
            frame: self.sim.frame(),
            observer: observer.map(|house| house.0),
            fog,
            radar_enabled: observer.is_none_or(|house| self.sim.radar_enabled(house)),
            entities,
            resources: resources.into(),
            aim_intents: aim_intents.into(),
            meters,
            meter_errors,
            meter_budget_exhausted,
            transient_fx,
        };
    }
}

fn clear_packet(frame: &mut RenderFramePacket) {
    frame.entities.clear();
    frame.meters.clear();
    frame.meter_errors.clear();
    let entities = std::mem::take(&mut frame.entities);
    let meters = std::mem::take(&mut frame.meters);
    let meter_errors = std::mem::take(&mut frame.meter_errors);
    *frame = RenderFramePacket {
        entities,
        meters,
        meter_errors,
        ..Default::default()
    };
}

fn retain_observed_aims(aims: &mut Vec<AimIntent>, entities: &[Entity]) {
    if aims.is_empty() {
        return;
    }
    let visible: BTreeSet<_> = entities.iter().map(|entity| entity.handle).collect();
    aims.retain(|intent| {
        visible.contains(&intent.source)
            && match intent.target {
                AimTarget::Entity(target) => visible.contains(&target),
                AimTarget::Cell { .. } => true,
            }
    });
}

fn retain_observed_cues(
    cues: &mut Vec<Cue>,
    entities: &[Entity],
    previous: Option<&RenderFramePacket>,
    transforms_only: bool,
    allow_old: impl Fn(&Entity) -> bool,
) {
    let visible: BTreeMap<_, _> = entities
        .iter()
        .map(|entity| (entity.handle, entity))
        .collect();
    let previous_handles: BTreeMap<_, _> = previous
        .into_iter()
        .flat_map(|frame| &frame.entities)
        .map(|entity| (entity.handle, entity))
        .collect();
    let launched: BTreeSet<_> = cues
        .iter()
        .filter_map(|cue| match cue.kind {
            CueKind::ProjectileLaunched {
                projectile, source, ..
            } if visible.contains_key(&source) => Some(projectile),
            _ => None,
        })
        .collect();
    let destroyed: BTreeSet<_> = cues
        .iter()
        .filter_map(|cue| match cue.kind {
            CueKind::EntityDestroyed { entity, .. } if previous_handles.contains_key(&entity) => {
                Some(entity)
            }
            _ => None,
        })
        .collect();
    cues.retain(|cue| {
        if transforms_only && !matches!(cue.kind, CueKind::EntityTransformed { .. }) {
            return true;
        }
        match cue.kind {
            CueKind::WeaponFired { source, .. } | CueKind::ProjectileLaunched { source, .. } => {
                visible.contains_key(&source)
            }
            CueKind::ProjectileArrived {
                projectile, target, ..
            } => {
                previous_handles.contains_key(&projectile)
                    || launched.contains(&projectile)
                    || target.is_some_and(|target| {
                        visible.contains_key(&target) || destroyed.contains(&target)
                    })
            }
            CueKind::EntityDestroyed { entity, .. } => {
                destroyed.contains(&entity) || visible.contains_key(&entity)
            }
            CueKind::DamageApplied { entity, .. } => {
                visible.contains_key(&entity) || destroyed.contains(&entity)
            }
            CueKind::UnitProduced { entity, .. } | CueKind::BlueprintPlaced { entity, .. } => {
                visible.contains_key(&entity)
            }
            CueKind::EntityTransformed {
                old_entity,
                old_template,
                new_entity,
                new_template,
                ..
            } => {
                visible
                    .get(&new_entity)
                    .is_some_and(|entity| entity.template_id == new_template)
                    && old_entity
                        .and_then(|id| previous_handles.get(&id))
                        .is_some_and(|entity| {
                            entity.template_id == old_template && allow_old(entity)
                        })
            }
        }
    });
    for (sequence, cue) in cues.iter_mut().enumerate() {
        cue.sequence = sequence as u32;
        if let CueKind::EntityTransformed {
            old_entity,
            old_pose,
            ..
        } = &mut cue.kind
        {
            *old_entity = None;
            *old_pose = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_fog_transform_still_requires_authorized_previous_source() {
        use engine_render_proto::fx::{Point, Pose};
        let actor = |handle, house, template_id| Entity {
            handle: Handle(handle),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            house,
            template_id,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        };
        let old = actor(1, 1, 4);
        let target = actor(2, 0, 5);
        let previous = RenderFramePacket {
            observer: Some(0),
            frame: 1,
            entities: vec![old],
            ..Default::default()
        };
        let pose = Pose {
            position: Point { x: 0, y: 0, z: 0 },
            layer: Layer::Ground,
            surface_id: 0,
        };
        let transform = Cue {
            frame: 2,
            sequence: 0,
            kind: CueKind::EntityTransformed {
                old_entity: Some(old.handle),
                old_template: 4,
                old_pose: Some(pose),
                new_entity: target.handle,
                new_template: 5,
                new_pose: pose,
            },
        };
        let mut cues = vec![transform];
        retain_observed_cues(&mut cues, &[target], Some(&previous), true, |_| false);
        assert!(
            cues.is_empty(),
            "target transferred to observer cannot authorize a hidden source"
        );
        let mut cues = vec![transform];
        retain_observed_cues(&mut cues, &[target], None, true, |_| true);
        assert!(
            cues.is_empty(),
            "a current target cannot prove an unseen former source"
        );
        let other = Cue {
            frame: 2,
            sequence: 1,
            kind: CueKind::BlueprintPlaced {
                entity: target.handle,
                template: 5,
                pose,
            },
        };
        let mut cues = vec![transform, other];
        retain_observed_cues(&mut cues, &[target], None, true, |_| true);
        assert_eq!(cues.len(), 1);
        assert_eq!(
            cues[0].sequence, 0,
            "filtered frames must remain valid for the cue handoff"
        );
        assert!(matches!(cues[0].kind, CueKind::BlueprintPlaced { .. }));
        let mut cues = vec![transform];
        retain_observed_cues(&mut cues, &[target], Some(&previous), true, |_| true);
        assert_eq!(cues.len(), 1);
        assert!(matches!(
            cues[0].kind,
            CueKind::EntityTransformed {
                old_entity: None,
                old_pose: None,
                ..
            }
        ));
    }

    #[test]
    fn aim_intents_only_expose_visible_generations() {
        let entity = |handle| Entity {
            handle: Handle(handle),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            house: 0,
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        };
        let mut aims = vec![
            AimIntent {
                source: Handle(1),
                target: AimTarget::Entity(Handle(2)),
            },
            AimIntent {
                source: Handle(1),
                target: AimTarget::Entity(Handle((1 << 32) | 2)),
            },
            AimIntent {
                source: Handle(9),
                target: AimTarget::Cell { x: 1, y: 2 },
            },
            AimIntent {
                source: Handle(1),
                target: AimTarget::Cell { x: 3, y: 4 },
            },
        ];
        retain_observed_aims(&mut aims, &[entity(1), entity(2)]);
        assert_eq!(aims.len(), 2);
        assert_eq!(aims[0].target, AimTarget::Entity(Handle(2)));
        assert_eq!(aims[1].target, AimTarget::Cell { x: 3, y: 4 });
    }

    #[test]
    fn observer_effects_do_not_disclose_hidden_damage_or_death() {
        let formerly_seen = Handle(1);
        let hidden = Handle(2);
        let previous = RenderFramePacket {
            entities: vec![Entity {
                handle: formerly_seen,
                x: 0,
                y: 0,
                z: 0,
                layer: Layer::Ground,
                surface_id: 0,
                facing: 0,
                house: 1,
                template_id: 0,
                blueprint_pending: false,
                health: None,
                turret_facing: None,
                teleport_seq: None,
            }],
            ..Default::default()
        };
        let mut cues = vec![
            Cue {
                frame: 2,
                sequence: 0,
                kind: CueKind::DamageApplied {
                    entity: hidden,
                    template: 0,
                    pose: None,
                },
            },
            Cue {
                frame: 2,
                sequence: 1,
                kind: CueKind::EntityDestroyed {
                    entity: hidden,
                    template: 0,
                    pose: None,
                    warhead: Some(2),
                },
            },
            Cue {
                frame: 2,
                sequence: 2,
                kind: CueKind::DamageApplied {
                    entity: formerly_seen,
                    template: 0,
                    pose: None,
                },
            },
            Cue {
                frame: 2,
                sequence: 3,
                kind: CueKind::EntityDestroyed {
                    entity: formerly_seen,
                    template: 0,
                    pose: None,
                    warhead: Some(2),
                },
            },
        ];
        retain_observed_cues(&mut cues, &[], Some(&previous), false, |_| true);
        assert_eq!(
            cues.iter().map(|cue| cue.sequence).collect::<Vec<_>>(),
            [0, 1]
        );
    }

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
