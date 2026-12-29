// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Revoke active and queued positional sounds on the game thread. The mixer
//! only samples a bit per voice per buffer. It never owns or drops a fog grid.
use super::*;
use crate::presentation::audio::{
    AudioEvent::{Ambient, MoveLoop, SustainLoop, TurretLoop},
    SourceVisibility,
};
use engine_render_proto::RenderFramePacket;
use std::collections::HashMap;

struct Slot {
    alive: Arc<AtomicBool>,
    cell: [i32; 2],
    visibility: SourceVisibility,
    follow: Option<FollowKey>,
    renewed: bool,
    moving_until: Option<u64>,
}

/// At most one buffer of requests can wait behind one mixer of live voices.
/// Recycle a slot only when the sender is again its sole owner.
#[derive(Default)]
pub(super) struct Sources {
    slots: Vec<Slot>,
    loops: HashMap<FollowKey, usize>,
    free: Vec<usize>,
}

impl Sources {
    pub(super) fn bind(
        &mut self,
        follow: Option<FollowKey>,
        cell: [i32; 2],
        visibility: SourceVisibility,
        moving_until: Option<u64>,
    ) -> Option<Arc<AtomicBool>> {
        if let Some(&i) = follow.as_ref().and_then(|id| self.loops.get(id)) {
            let slot = &mut self.slots[i];
            slot.cell = cell;
            slot.renewed = true;
            slot.visibility = visibility;
            slot.moving_until = moving_until;
            return Some(slot.alive.clone());
        }
        let i = if let Some(i) = self.free.pop() {
            let slot = &mut self.slots[i];
            slot.alive.store(true, Ordering::Release);
            slot.follow = follow;
            slot.moving_until = moving_until;
            slot.cell = cell;
            slot.renewed = true;
            slot.visibility = visibility;
            i
        } else {
            if self.slots.len() >= 2 * VOICES {
                return None;
            }
            let i = self.slots.len();
            self.slots.push(Slot {
                alive: Arc::new(AtomicBool::new(true)),
                cell,
                visibility,
                follow,
                renewed: true,
                moving_until,
            });
            i
        };
        if let Some(id) = follow {
            self.loops.insert(id, i);
        }
        Some(self.slots[i].alive.clone())
    }

    // A decay is audible only for a visible stop, never on destruction, loss
    // of authority, a template change, or eviction from the listener's range.
    fn stop(&mut self, id: FollowKey, cell: [i32; 2], tx: Option<&SyncSender<Message>>) {
        if let Some(i) = self.loops.remove(&id) {
            let slot = &mut self.slots[i];
            slot.follow = None;
            slot.cell = cell;
            if !tx.is_some_and(|t| t.try_send(Message::End(id)).is_ok()) {
                slot.alive.store(false, Ordering::Release);
            }
        }
    }

    pub(super) fn reclaim_finished(&mut self) {
        if self.free.is_empty() && self.slots.len() >= VOICES {
            self.free
                .extend(self.slots.iter().enumerate().filter_map(|(i, s)| {
                    (s.follow.is_none() && Arc::strong_count(&s.alive) == 1).then_some(i)
                }));
        }
    }

    fn finish(&mut self, frame: &RenderFramePacket, reset: bool) {
        self.free.clear();
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let free = Arc::strong_count(&slot.alive) == 1;
            if free
                || reset
                || (slot.follow.is_some() && !slot.renewed)
                || !slot.visibility.allows(frame, slot.cell)
            {
                if let Some(id) = slot.follow.take() {
                    self.loops.remove(&id);
                }
                slot.alive.store(false, Ordering::Release);
            }
            if free {
                self.free.push(i);
            }
            slot.renewed = false;
        }
    }
}

impl AudioPlayer {
    pub(crate) fn follow_motion(
        &mut self,
        config: &AudioConfig,
        previous: &RenderFramePacket,
        frame: &RenderFramePacket,
        sustaining: impl Fn(u64) -> bool,
    ) {
        let reset = spatial::listener_changed(previous, frame);
        if reset {
            self.sources.finish(frame, true);
            self.reset_pending = true;
        }
        if self.reset_pending {
            if self
                .sender
                .as_ref()
                .is_some_and(|tx| tx.try_send(Message::Clear).is_err())
            {
                return;
            }
            self.reset_pending = false;
            self.eva.store(0, Ordering::Release);
        }
        if reset {
            return;
        }
        if config
            .events
            .keys()
            .any(|(k, _)| matches!(k, MoveLoop | Ambient | TurretLoop | SustainLoop))
            && (!self.attempted || self.sender.is_some())
        {
            self.drive_loops(config, previous, frame, sustaining);
        }
        self.sources.finish(frame, false);
    }

    fn drive_loops(
        &mut self,
        config: &AudioConfig,
        previous: &RenderFramePacket,
        frame: &RenderFramePacket,
        sustaining: impl Fn(u64) -> bool,
    ) {
        let mut counts = HashMap::<u32, u16>::new();
        let mut active = 0;
        let old: HashMap<_, _> = previous
            .entities
            .iter()
            .filter(|e| {
                !e.blueprint_pending
                    && [MoveLoop, TurretLoop]
                        .iter()
                        .any(|event| config.events.contains_key(&(*event, Some(e.template_id))))
            })
            .map(|e| (e.handle, e))
            .collect();
        for e in &frame.entities {
            for event in [Ambient, MoveLoop, TurretLoop, SustainLoop] {
                let Some(&sound) = config.events.get(&(event, Some(e.template_id))) else {
                    continue;
                };
                let index = sound as usize;
                let (volume, spatial) = self.mix[index];
                let cell = [(e.x >> 32) as i32, (e.y >> 32) as i32];
                if e.blueprint_pending || !spatial.visibility.allows(frame, cell) {
                    continue;
                }
                let source = Some(crate::project_entity(e));
                if self
                    .listener
                    .is_some_and(|l| l.mix(source, spatial).is_none())
                {
                    continue;
                }
                let id = (e.handle.0, event);
                let mut moving_until = None;
                if event == SustainLoop {
                    if !sustaining(e.handle.0) {
                        self.sources.stop(id, cell, self.sender.as_ref());
                        continue;
                    }
                } else if event != Ambient {
                    // Gaps, teleports and identity changes are discontinuities.
                    // Let finish revoke the old loop without a false landing tail.
                    let Some(o) = old.get(&e.handle).filter(|o| {
                        previous.frame.checked_add(1) == Some(frame.frame)
                            && crate::presentation::can_interpolate(o, e)
                    }) else {
                        continue;
                    };
                    if event == TurretLoop {
                        let Some((before, after)) = o.turret_facing.zip(e.turret_facing) else {
                            continue;
                        };
                        if before == after {
                            self.sources.stop(id, cell, self.sender.as_ref());
                            continue;
                        }
                    } else if (o.x, o.y, o.z) != (e.x, e.y, e.z) {
                        moving_until = Some(config.movement_until(frame.frame));
                    } else {
                        moving_until = self
                            .sources
                            .loops
                            .get(&id)
                            .and_then(|&slot| self.sources.slots[slot].moving_until);
                        if moving_until.is_none_or(|until| until < frame.frame) {
                            self.sources.stop(id, cell, self.sender.as_ref());
                            continue;
                        }
                    }
                }
                if active >= VOICES / 2 {
                    continue;
                }
                let count = counts.entry(sound).or_default();
                if *count >= config.sounds[index].limit {
                    continue;
                }
                let Some(&AudioControl::Loop(a, d)) = self.controls.get(index) else {
                    continue;
                };
                let (a, d) = (usize::from(a), usize::from(d));
                let n = self.clips[index].len();
                if !self.attempted {
                    self.open();
                }
                let Some(sender) = &self.sender else { break };
                let Some(grant) =
                    self.sources
                        .bind(Some(id), cell, spatial.visibility, moving_until)
                else {
                    continue;
                };
                let seed = e.handle.0 as usize;
                let request = Request {
                    spatial,
                    volume,
                    follow: Some(id),
                    grant: Some(grant),
                    speaker: None,
                    sound: index,
                    variant: seed % if a == 0 { n - d } else { a },
                    sustain: Some(a + seed % (n - a - d)),
                    decay: (d != 0).then(|| n - d + seed % d),
                    all: false,
                    channel: AudioChannel::Effect,
                    source,
                };
                if sender.try_send(Message::Follow(request)).is_ok() {
                    *count += 1;
                    active += 1;
                }
            }
        }
    }
}
