// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deferred vector-motion roots survive body removal until dispatch begins.
use super::*;
use crate::events::{Bucket, Event};

const SPAWN: usize = 0;
const REACH: usize = 1;
const TIMEOUT: usize = 2;
const LANDED: usize = 3;
const LANDING_BLOCKED: usize = 4;
const KINDS: usize = 5;

#[derive(Clone, Copy)]
struct Notification {
    frame: u64,
    phase: MotionPhase,
    event: Event,
    prepared: bool,
    impact: bool,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct PendingEvents {
    roots: [Option<Notification>; KINDS],
}

fn kind(bucket: Bucket) -> usize {
    match bucket {
        Bucket::Spawn => SPAWN,
        Bucket::ReachTarget => REACH,
        Bucket::MotionTimeout => TIMEOUT,
        Bucket::Landed => LANDED,
        Bucket::LandingBlocked => LANDING_BLOCKED,
        _ => unreachable!("unsupported vector notification"),
    }
}

fn rank(impact: bool, index: usize) -> usize {
    match (impact, index) {
        (false, LANDED) => 0,
        (false, LANDING_BLOCKED) => 1,
        (false, TIMEOUT) => 2,
        (false, REACH) => 3,
        (_, index) => index,
    }
}
fn hash_handle(h: &mut crate::hash::Fnv, value: Option<SlotHandle>) {
    if let Some(value) = value {
        h.u8(1);
        h.u32(value.slot);
        h.u32(value.generation);
    } else {
        h.u8(0);
    }
}

impl PendingEvents {
    pub(crate) fn hash(&self, h: &mut crate::hash::Fnv) {
        for root in self.roots {
            let Some(root) = root else {
                h.u8(0);
                continue;
            };
            h.u8(1);
            h.u64(root.frame);
            h.u8(root.phase as u8);
            h.u8(u8::from(root.prepared));
            h.u8(u8::from(root.impact));
            let SlotTarget::Entity(subject) = root.event.subject else {
                unreachable!("vector notification requires an entity");
            };
            h.u32(subject.slot);
            h.u32(subject.generation);
            hash_handle(h, root.event.source);
            hash_handle(h, root.event.target);
            if let Some(house) = root.event.caster_house {
                h.u8(1);
                h.u32(house.0);
            } else {
                h.u8(0);
            }
            if let Some(cell) = root.event.target_cell {
                h.u8(1);
                h.u32(cell.x as u32);
                h.u32(cell.y as u32);
            } else {
                h.u8(0);
            }
            if let Some(target) = root.event.target_surface {
                h.u8(1);
                h.u16(target.node.surface.0);
                h.u32(target.node.cell.x as u32);
                h.u32(target.node.cell.y as u32);
                h.i64(target.position.x.to_bits());
                h.i64(target.position.y.to_bits());
            } else {
                h.u8(0);
            }
        }
    }
}

impl Sim {
    pub(crate) fn queue_vector_event(&mut self, phase: MotionPhase, frame: u64, event: Event) {
        let SlotTarget::Entity(entity) = event.subject else {
            unreachable!("vector notification requires an entity");
        };
        debug_assert_eq!(event.depth, 0);
        debug_assert!(event.sequence_parent.is_none());
        let index = kind(event.bucket.expect("vector notification bucket"));
        let impact = self
            .entities
            .vector_bodies
            .get(entity.slot)
            .is_some_and(|body| body.ground_contact == GroundContactPolicy::Impact);
        if self.entities.vector_events.get(entity.slot).is_none() {
            self.entities
                .vector_events
                .insert(entity.slot, PendingEvents::default());
        }
        let events = self
            .entities
            .vector_events
            .get_mut(entity.slot)
            .expect("pending events");
        debug_assert!(events.roots[index].is_none());
        events.roots[index] = Some(Notification {
            frame,
            phase,
            event,
            prepared: false,
            impact,
        });
    }

    pub(crate) fn vector_event_pending(&self, entity: SlotHandle, bucket: Bucket) -> bool {
        self.entities
            .vector_events
            .get(entity.slot)
            .is_some_and(|events| {
                events.roots[kind(bucket)].is_some_and(|root| {
                matches!(root.event.subject, SlotTarget::Entity(subject) if subject == entity)
            })
            })
    }

    pub(crate) fn drain_vector_events<const TRACE: bool>(
        &mut self,
        phase: MotionPhase,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        if self.entities.vector_events.slots.is_empty() {
            return;
        }
        let mut pending = std::mem::take(&mut self.vector_scratch.notification_roots);
        pending.clear();
        for (&slot, events) in self
            .entities
            .vector_events
            .slots
            .iter()
            .zip(&self.entities.vector_events.values)
        {
            for (index, root) in events.roots.iter().enumerate() {
                if let Some(root) = root.filter(|root| root.phase == phase) {
                    pending.push((root.frame, slot, rank(root.impact, index), index));
                }
            }
        }
        pending.sort_unstable();
        for &(frame, slot, _, index) in &pending {
            let Some(mut root) = self
                .entities
                .vector_events
                .get(slot)
                .and_then(|events| events.roots[index])
                .filter(|root| root.phase == phase && root.frame == frame)
            else {
                continue;
            };
            let SlotTarget::Entity(entity) = root.event.subject else {
                unreachable!("vector notification requires an entity");
            };
            if !self.is_alive_slot(entity) {
                self.entities.vector_events.remove(slot);
                continue;
            }
            if matches!(index, REACH | TIMEOUT)
                && self
                    .entities
                    .vector_bodies
                    .get(slot)
                    .and_then(|b| b.waypoints())
                    .is_some_and(|route| {
                        route.pass.is_some() && (index == TIMEOUT || route.len == 0)
                    })
            {
                self.despawn_entity::<TRACE>(entity);
                continue;
            }
            if root.impact && index == REACH && !root.prepared {
                if !self.prepare_reach_notification(entity, &mut root.event) {
                    if let Some(events) = self.entities.vector_events.get_mut(slot) {
                        events.roots[index] = None;
                        if events.roots.iter().all(Option::is_none) {
                            self.entities.vector_events.remove(slot);
                        }
                    }
                    continue;
                }
                root.prepared = true;
                if let Some(events) = self.entities.vector_events.get_mut(slot) {
                    events.roots[index] = Some(root);
                }
            }
            if *fused {
                if root.impact
                    && index == SPAWN
                    && let Some(events) = self.entities.vector_events.get_mut(slot)
                {
                    events.roots[index] = None;
                    if events.roots.iter().all(Option::is_none) {
                        self.entities.vector_events.remove(slot);
                    }
                }
                continue;
            }
            let Some(events) = self.entities.vector_events.get_mut(slot) else {
                continue;
            };
            if events.roots[index].take().is_none() {
                continue;
            }
            if events.roots.iter().all(Option::is_none) {
                self.entities.vector_events.remove(slot);
            }
            self.drain::<TRACE>(root.event, &[], frame_derived, fused);
        }
        pending.clear();
        self.vector_scratch.notification_roots = pending;
    }
}
