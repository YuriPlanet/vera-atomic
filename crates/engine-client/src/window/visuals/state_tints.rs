// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only, opt-in state effects for observed entity sprites.
use super::observe;
use crate::{session::SessionHost, sprite::SpriteScene, visuals::VisualConfig};
use engine_render_proto::{Handle, RenderFramePacket};
use engine_sim::EntityId;
use std::collections::HashMap;

#[derive(Clone, Default)]
pub(super) struct StateTints(HashMap<Handle, ([f32; 3], f32)>);

impl StateTints {
    pub(super) fn snapshot(&self, handle: Handle) -> ([f32; 3], f32) {
        self.0.get(&handle).copied().unwrap_or(([1.0; 3], 1.0))
    }

    pub(super) fn observe(
        &mut self,
        frame: &RenderFramePacket,
        config: Option<&VisualConfig>,
        host: &SessionHost,
    ) {
        self.0.clear();
        let Some(config) = config.filter(|config| config.has_state_tints()) else {
            return;
        };
        for entity in &frame.entities {
            let legacy = config
                .state_tint(entity.template_id)
                .filter(|style| observe::has_tag(Some(host), entity, style.tag))
                .map(|style| style.multiplier);
            let styles = config.state_styles(entity.template_id);
            if styles.is_empty() && legacy.is_none() {
                continue;
            }
            let Some(id) = EntityId::from_wire(entity.handle.0) else {
                continue;
            };
            let mut tint = legacy.unwrap_or([1.0; 3]).map(f64::from);
            let mut brightness = 1.0_f64;
            let mut matched = legacy.is_some();
            for style in styles {
                if style
                    .pulse
                    .is_some_and(|(period, on)| frame.frame % u64::from(period) >= u64::from(on))
                {
                    continue;
                }
                if style
                    .tag
                    .is_some_and(|tag| !observe::has_tag(Some(host), entity, tag))
                {
                    continue;
                }
                let level = match (style.status, &style.envelope) {
                    (Some(status), Some(env)) => {
                        let Some((left, total)) = host.sim().observe_status_remaining(id, status)
                        else {
                            continue;
                        };
                        env.sample(left, total)
                    }
                    (Some(status), None)
                        if !host
                            .sim()
                            .active_statuses(id)
                            .any(|current| current == status) =>
                    {
                        continue;
                    }
                    _ => 1.,
                };
                if style.owner_compare.is_some_and(|(a, b, below)| {
                    !observe::owner_counter(Some(host), entity, a)
                        .zip(observe::owner_counter(Some(host), entity, b))
                        .is_some_and(|(a, b)| (a < b) == below)
                }) {
                    continue;
                }
                for (value, factor) in tint.iter_mut().zip(style.tint) {
                    *value *= f64::from(factor);
                }
                brightness *= f64::from(style.brightness * level);
                matched = true;
            }
            if matched {
                self.0.insert(
                    entity.handle,
                    (tint.map(|c| c.clamp(0.0, 1.0) as f32), brightness as f32),
                );
            }
        }
    }

    pub(super) fn apply(&self, scene: &mut SpriteScene) {
        if self.0.is_empty() {
            return;
        }
        for sprite in &mut scene.instances {
            if let Some((tint, brightness)) = self.0.get(&sprite.entity) {
                for (value, factor) in sprite.tint.iter_mut().zip(tint) {
                    *value *= factor;
                }
                sprite.lighting[3] = (sprite.lighting[3] * brightness).clamp(0.0, 2.0);
            }
        }
    }
}

#[cfg(test)]
#[path = "state_tints_tests.rs"]
mod tests;
