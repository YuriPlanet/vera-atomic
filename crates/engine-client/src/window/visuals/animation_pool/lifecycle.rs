// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Release observations before wake, tag, flight, attachment and event admissions.
use super::*;

impl Pool {
    pub(in crate::window::visuals) fn begin<'a>(
        &mut self,
        config: &VisualConfig,
        frame: &'a RenderFramePacket,
        sim: Option<&'a engine_sim::Sim>,
    ) -> Observation<'a> {
        let defs = &config.animations;
        self.replaced.clear();
        self.stamps.clear();
        if defs.clips.is_empty() {
            self.instances.clear();
            return Observation {
                frame,
                sim,
                entities: BTreeMap::new(),
            };
        }
        let now = frame.frame;
        if self
            .last_frame
            .is_some_and(|(who, t)| who != frame.observer || now < t)
        {
            self.instances.clear();
            self.sounds.clear();
            self.previous.clear();
        }
        let needs_entities = self.instances.iter().any(|item| item.owner.is_some())
            || defs
                .bindings
                .iter()
                .any(|binding| binding.follow || binding.trigger == AnimationTrigger::Attached);
        let entities: BTreeMap<_, _> = if needs_entities {
            frame
                .entities
                .iter()
                .map(|entity| (entity.handle, entity))
                .collect()
        } else {
            BTreeMap::new()
        };
        let current = attachments::current(frame, sim);
        let sounds = &mut self.sounds;
        self.instances.retain_mut(|item| {
            let Some(clip) = defs.clips.get(item.clip) else {
                return false;
            };
            if let Some(owner) = item.owner {
                let Some(entity) = entities.get(&owner.handle).filter(|e| {
                    e.observed_key() == owner
                        && below(e.health, item.until_healed)
                        && item.attached.is_none_or(|a| {
                            attachments::active(config, frame, current, a.binding, e)
                                && a.seat.is_none_or(|(seat, member)| {
                                    attachments::member(frame, current, e, seat) == Some(member)
                                })
                        })
                }) else {
                    if item.started && sounds.len() < MAX_ANIMATIONS * 2 {
                        sounds.push(sound(
                            clip.name.clone(),
                            false,
                            now,
                            item.sequence,
                            item.position,
                        ));
                    }
                    return false;
                };
                if let Some(a) = &mut item.attached {
                    a.facing = entity.facing;
                }
                let pos = [entity.x, entity.y, entity.z].map(|v| (v as f64 / CELL) as f32);
                item.position = std::array::from_fn(|axis| pos[axis] + item.offset[axis]);
            }
            let duration = clip.duration();
            if item
                .attached
                .is_none_or(|a| defs.bindings[a.binding].pulse.is_some())
                && now >= item.start
                && item.phase.elapsed(now - item.start) >= duration
            {
                // A skipped draw must still consume a crossed mark at most once.
                item.stamp(clip, duration, &mut self.stamps);
                if item.started && sounds.len() < MAX_ANIMATIONS * 2 {
                    sounds.push(sound(
                        clip.name.clone(),
                        false,
                        now,
                        item.sequence,
                        item.position,
                    ));
                }
                return false;
            }
            true
        });
        Observation {
            frame,
            sim,
            entities,
        }
    }
}
