// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only, opt-in state effects for observed entity sprites.
mod playback;
use super::observe;
use crate::{session::SessionHost, sprite::SpriteScene, visuals::VisualConfig};
use engine_render_proto::{Handle, RenderFramePacket};
use engine_sim::EntityId;
use playback::Clock;
use std::collections::HashMap;

/// Last visible material correction. The live scene and its fog snapshot
/// use the same composition after cell lighting, without replaying effects.
#[derive(Clone, Copy)]
pub(super) struct ObservedTint {
    pub color: [f32; 3],
    pub brightness: f32,
    pub offset: f32,
}

impl Default for ObservedTint {
    fn default() -> Self {
        Self {
            color: [1.; 3],
            brightness: 1.,
            offset: 0.,
        }
    }
}

impl ObservedTint {
    pub(super) fn apply(self, sprite: &mut crate::sprite::SpriteInstance) {
        if sprite.frame.darken() {
            return;
        }
        for (value, factor) in sprite.tint.iter_mut().zip(self.color) {
            *value *= factor;
        }
        sprite.lighting[3] = (sprite.lighting[3] * self.brightness + self.offset).clamp(0.0, 2.0);
    }
}

#[derive(Clone, Default)]
pub(super) struct StateTints {
    #[cfg(test)]
    pub(super) audit: Option<Vec<(engine_render_proto::Entity, usize)>>,
    values: HashMap<Handle, ObservedTint>,
    clocks: HashMap<Handle, Clock>,
    observation: u64,
}

impl StateTints {
    pub(super) fn playback(
        &mut self,
        sprite: &mut super::animation::Animated,
        now: u64,
    ) -> playback::Playback {
        self.clocks.get_mut(&sprite.entity.handle).map_or_else(
            || playback::Playback::running(now),
            |clock| clock.apply(sprite),
        )
    }

    pub(super) fn snapshot(&self, handle: Handle) -> ObservedTint {
        self.values.get(&handle).copied().unwrap_or_default()
    }

    pub(super) fn observe(
        &mut self,
        frame: &RenderFramePacket,
        config: Option<&VisualConfig>,
        host: &SessionHost,
    ) {
        self.observation = self.observation.wrapping_add(1);
        self.values.clear();
        #[cfg(test)]
        if let Some(audit) = self.audit.as_mut() {
            audit.clear();
        }
        let Some(config) = config.filter(|config| config.has_state_tints()) else {
            self.clocks.clear();
            return;
        };
        for entity in frame.entities.iter().filter(|e| e.identity.identified()) {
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
            let mut offset = 0.0_f64;
            let mut matched = legacy.is_some();
            let mut paused = false;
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
                if let Some(status) = style.status
                    && !host.sim().status_visible_to(
                        frame.observer.map(engine_sim::HouseId),
                        id,
                        status,
                    )
                {
                    continue;
                }
                if style.owner_compare.is_some_and(|(a, b, below)| {
                    !observe::owner_counter(Some(host), entity, a)
                        .zip(observe::owner_counter(Some(host), entity, b))
                        .is_some_and(|(a, b)| (a < b) == below)
                }) {
                    continue;
                }
                let age = style.pause_opacity.map(|opacity| {
                    let age = self
                        .clocks
                        .entry(entity.handle)
                        .or_insert_with(|| Clock::new(entity, frame.frame))
                        .advance(entity, self.observation, frame.frame, Some(opacity));
                    paused = true;
                    age
                });
                let level = match (style.status, &style.envelope) {
                    (Some(status), Some(env)) => {
                        let Some((left, total)) = host.sim().observe_status_remaining(id, status)
                        else {
                            continue;
                        };
                        age.map_or_else(
                            || env.sample(left, total),
                            |age| env.sample_at_age(left, age),
                        )
                    }
                    _ => 1.,
                };
                for (value, factor) in tint.iter_mut().zip(style.tint) {
                    *value *= f64::from(factor);
                }
                brightness *= f64::from(style.brightness * level);
                offset += f64::from(style.brightness_offset);
                #[cfg(test)]
                if let Some(audit) = self.audit.as_mut() {
                    let index = styles
                        .iter()
                        .position(|item| std::ptr::eq(item, style))
                        .unwrap();
                    audit.push((*entity, index));
                }
                matched = true;
            }
            if !paused && let Some(clock) = self.clocks.get_mut(&entity.handle) {
                clock.advance(entity, self.observation, frame.frame, None);
            }
            if matched {
                self.values.insert(
                    entity.handle,
                    ObservedTint {
                        color: tint.map(|c| c.clamp(0.0, 1.0) as f32),
                        brightness: brightness as f32,
                        offset: offset as f32,
                    },
                );
            }
        }
        self.clocks
            .retain(|_, clock| clock.observation == self.observation);
    }

    pub(super) fn apply(&self, scene: &mut SpriteScene) {
        if self.values.is_empty() {
            return;
        }
        for sprite in &mut scene.instances {
            if let Some(style) = self.values.get(&sprite.entity) {
                style.apply(sprite);
            }
        }
    }
}

/// Live target effects belong to the authorized connection, never to fog memory.
/// Multiple sources designating the same target share the first visible clock.
struct Mark {
    key: engine_render_proto::ObservedKey,
    style: std::num::NonZeroU16,
    first: u64,
    visible: bool,
}

#[derive(Default)]
pub(super) struct TargetMarks {
    active: HashMap<Handle, Mark>,
    observer: Option<u32>,
    now: u64,
}

impl TargetMarks {
    pub(super) fn begin(&mut self, frame: &RenderFramePacket) {
        if self.observer != frame.observer
            || !(self.now..=self.now.saturating_add(1)).contains(&frame.frame)
        {
            self.active.clear();
        }
        self.now = frame.frame;
        self.observer = frame.observer;
        for state in self.active.values_mut() {
            state.visible = false;
        }
    }

    pub(super) fn record(
        &mut self,
        victim: &engine_render_proto::Entity,
        style: std::num::NonZeroU16,
    ) {
        let key = victim.observed_key();
        let mark = self.active.entry(victim.handle).or_insert(Mark {
            key,
            style,
            first: self.now,
            visible: false,
        });
        // Authorized channels are in stable entity and binding order.
        if mark.visible {
            return;
        }
        if key != mark.key || style != mark.style {
            mark.key = key;
            mark.style = style;
            mark.first = self.now;
        }
        mark.visible = true;
    }

    pub(super) fn finish(&mut self) {
        self.active.retain(|_, mark| mark.visible);
    }

    pub(super) fn apply(&self, config: &VisualConfig, scene: &mut SpriteScene, frame: u64) {
        if self.active.is_empty() || frame != self.now {
            return;
        }
        for part in &mut scene.instances {
            let Some(mark) = self.active.get(&part.entity) else {
                continue;
            };
            if part.frame.darken() || part.frame.unlit || part.frame.depth_only {
                continue;
            }
            let style = &config.target_tints[usize::from(mark.style.get() - 1)];
            part.color_mask = style.mask;
            if let Some(envelope) = &style.envelope {
                part.lighting[3] =
                    (part.lighting[3] * envelope.at_age(self.now - mark.first)).clamp(0., 2.);
            }
        }
    }
}

#[cfg(test)]
#[path = "state_tints_tests.rs"]
mod tests;
