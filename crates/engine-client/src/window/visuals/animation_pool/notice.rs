// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Independent clips at the committed anchor. Explicitly granted audio or
//! text alone does not authorize an unidentified actor's visual port.
use super::*;

impl Pool {
    pub(in crate::window::visuals) fn accept_notice(
        &mut self,
        config: &VisualConfig,
        observation: &mut Observation<'_>,
        notice: engine_sim::Notice,
        bounds: Option<CellBounds>,
    ) -> usize {
        let tag = notice.tag.0;
        let Some(bindings) = config
            .animations
            .by_key
            .get(&(AnimationTrigger::Notice, tag))
        else {
            return 0;
        };
        let frame = observation.frame;
        // Reuse the index already needed by attached clips. An independent
        // configuration only pays for the index on an actual matching event.
        if observation.entities.is_empty() {
            observation
                .entities
                .extend(frame.entities.iter().map(|e| (e.handle, e)));
        }
        let handle = Handle(notice.anchor.to_wire());
        let Some(actor) = observation.entities.get(&handle).filter(|e| {
            e.identity.identified() && e.template_id == notice.template.0 && !e.blueprint_pending
        }) else {
            return 0;
        };
        let base = Point {
            x: notice.pose.position.x.to_bits(),
            y: notice.pose.position.y.to_bits(),
            z: notice.pose.z.to_bits(),
        };
        let mut dropped = 0;
        for &i in bindings {
            let point = if let Some(port) = config.animations.bindings[i].notice_port() {
                let Some(point) =
                    config.firing_point(actor.template_id, port, base, actor.facing, None)
                else {
                    continue;
                };
                point
            } else {
                base
            };
            if in_bounds(bounds, point) {
                let position = [point.x, point.y, point.z].map(|q| (q as f64 / CELL) as f32);
                dropped += self.emit_tagged(config, i, tag, frame.frame, actor, position);
            }
        }
        dropped
    }
}
