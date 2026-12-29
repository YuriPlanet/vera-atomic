// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Occupation of a single launch path is independent from the paid queue.
//! Only an active path has a deadline. The child index is derived.
use super::*;
use crate::slot_deadline::EntityDeadline;
use engine_schema::ExitTrackDef;

mod motion;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Phase {
    Initial,
    Clear,
    Open,
    Leave,
    Close,
}

#[derive(Clone, Copy)]
struct Transit {
    host: SlotHandle,
    child: Option<SlotHandle>,
    ability: AbilityId,
    exit: CellCoord,
    rally: Option<CellCoord>,
    phase: Phase,
    poll: u64,
    door: u64,
    distance: u64,
}

#[derive(Default)]
pub(super) struct Tracks {
    hosts: storage::DenseSparseSet<Transit>,
    links: storage::DenseSparseSet<SlotHandle>,
    active: storage::BitSet,
    due: SlotDeadlineHeap<EntityDeadline>,
}

impl Tracks {
    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        // A distinct prefix before the optional produced notice (0 or 1).
        if self.hosts.values.is_empty() {
            return;
        }
        h.u8(2);
        h.u32(self.hosts.values.len() as u32);
        for slot in self.active.iter_from(0) {
            let t = self.hosts.get(slot as u32).expect("mounted track");
            h.u32(t.host.slot);
            h.u32(t.host.generation);
            h.u32(t.ability.0);
            h.u8(t.phase as u8);
            h.u64(t.poll);
            h.u64(t.door);
            h.u64(t.distance);
            h.u32(t.exit.x as u32);
            h.u32(t.exit.y as u32);
            h.u8(t.rally.is_some() as u8);
            if let Some(cell) = t.rally {
                h.u32(cell.x as u32);
                h.u32(cell.y as u32);
            }
            h.u8(t.child.is_some() as u8);
            if let Some(child) = t.child {
                h.u32(child.slot);
                h.u32(child.generation);
            }
        }
    }

    fn schedule(&mut self, t: Transit, now: u64) {
        let due = if t.phase == Phase::Leave && t.child.is_some() {
            now.saturating_add(1)
        } else {
            t.poll
        };
        self.due.set(EntityDeadline { due, owner: t.host });
        self.hosts.insert(t.host.slot, t);
    }

    fn remove(&mut self, host: SlotHandle) -> Option<Transit> {
        let t = self.hosts.remove(host.slot)?;
        self.due.remove(host);
        self.active.set(host.slot as usize, false);
        if let Some(child) = t.child {
            self.links.remove(child.slot);
        }
        Some(t)
    }

    pub(super) fn busy(&self, host: SlotHandle) -> bool {
        self.hosts.get(host.slot).is_some_and(|t| t.host == host)
    }
    pub(super) fn open(&self, host: SlotHandle, now: u64) -> Option<AbilityId> {
        let t = self.hosts.get(host.slot)?;
        (t.host == host && t.phase != Phase::Initial && (t.phase != Phase::Close || now < t.door))
            .then_some(t.ability)
    }
}

fn offset(cell: CellCoord, (dx, dy): (i32, i32)) -> Option<CellCoord> {
    Some(CellCoord {
        x: cell.x.checked_add(dx)?,
        y: cell.y.checked_add(dy)?,
    })
}

impl Sim {
    pub fn exit_product(&self, factory: EntityId) -> Option<EntityId> {
        let host = self.registry.get(factory)?;
        self.registry
            .id(self.production.tracks.hosts.get(host.slot)?.child?)
    }
    pub fn exit_tethered(&self, unit: EntityId) -> bool {
        self.registry
            .get(unit)
            .is_some_and(|id| self.on_exit_track(id))
    }
    pub(crate) fn on_exit_track(&self, unit: SlotHandle) -> bool {
        self.production
            .tracks
            .links
            .get(unit.slot)
            .and_then(|host| self.production.tracks.hosts.get(host.slot))
            .is_some_and(|t| t.child == Some(unit))
    }

    pub(super) fn track_geometry(
        &self,
        host: SlotHandle,
        ability: AbilityId,
        path: ExitTrackDef,
    ) -> Option<(Position, CellCoord)> {
        if self.production.tracks.busy(host) {
            return None;
        }
        let base = self.position_slot(host)?.cell_floor();
        let manager = self.rules.abilities[ability.0 as usize].queue_manager?;
        let exit = offset(
            base,
            self.rules.queue_managers[manager.0 as usize].exit_offsets[0],
        )?;
        let start = offset(base, path.origin)?;
        self.ground_pose_at_cell(start)?;
        self.ground_pose_at_cell(exit)?;
        Some((Position::at_cell_center(start), exit))
    }

    pub(super) fn begin_exit_track(
        &mut self,
        host: SlotHandle,
        child: SlotHandle,
        ability: AbilityId,
        exit: CellCoord,
    ) {
        let rally = self.entities.rally_points.get(host.slot).copied();
        let t = Transit {
            host,
            child: Some(child),
            ability,
            exit,
            rally,
            phase: Phase::Initial,
            poll: self.frame.saturating_add(1),
            door: 0,
            distance: 0,
        };
        self.production.tracks.active.set(host.slot as usize, true);
        self.production.tracks.links.insert(child.slot, host);
        self.production.tracks.schedule(t, self.frame);
    }

    pub(super) fn advance_exit_tracks<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        while !*fused {
            let Some(deadline) = self.production.tracks.due.pop_due(self.frame) else {
                break;
            };
            let mut t = *self
                .production
                .tracks
                .hosts
                .get(deadline.owner.slot)
                .expect("scheduled exit");
            let path = self.rules.abilities[t.ability.0 as usize]
                .exit_track()
                .expect("track policy");
            let already_moving = t.phase == Phase::Leave;
            if self.frame >= t.poll {
                // The poll stream is local to this path, independent of unrelated draws.
                let seed = self.frame
                    ^ (u64::from(t.host.slot) << 32)
                    ^ u64::from(t.host.generation).rotate_left(16);
                let jitter = engine_math::mix_u64(seed) % (u64::from(path.poll_jitter) + 1);
                t.poll = self
                    .frame
                    .saturating_add(u64::from(path.poll_ticks) + jitter);
                match t.phase {
                    Phase::Close if self.frame >= t.door => {
                        self.production.tracks.remove(t.host);
                        continue;
                    }
                    Phase::Close => (),
                    _ if t.child.is_none() => {
                        t.phase = Phase::Close;
                        t.door = self.frame.saturating_add(u64::from(path.door_ticks));
                    }
                    Phase::Initial => {
                        t.phase = Phase::Clear;
                        t.door = self.frame.saturating_add(u64::from(path.door_ticks));
                    }
                    Phase::Clear if self.probe_track(&t, false) => t.phase = Phase::Open,
                    Phase::Open if self.frame >= t.door && self.probe_track(&t, true) => {
                        t.phase = Phase::Leave
                    }
                    _ => (),
                }
            }
            // A grounded flight controller enters ascent on this update.
            // Its first change in altitude occurs on the following update.
            if t.phase == Phase::Leave
                && let Some(child) = t.child
                && (already_moving
                    || self
                        .template_air_profile(self.entities.templates[child.slot as usize])
                        .is_none())
                && self.step_track(&mut t, child, path)
            {
                self.production.tracks.links.remove(child.slot);
                t.child = None;
                self.production.tracks.schedule(t, self.frame);
                let event = Event {
                    bucket: None,
                    subject: SlotTarget::Entity(child),
                    source: Some(t.host),
                    caster_house: self.owner_slot(child),
                    target: Some(child),
                    target_cell: self.track_destination(t, child, path),
                    target_surface: None,
                    depth: 0,
                    sequence_parent: None,
                };
                self.dispatch_eject_effects::<TRACE>(t.ability, event, derived, fused);
                if let Some(template) = self.template_slot(child) {
                    self.mount_route_cycle(child, template);
                }
            } else {
                self.production.tracks.schedule(t, self.frame);
            }
        }
    }

    pub(crate) fn capture_exit_product(&mut self, host: SlotHandle, house: HouseId) {
        if let Some(t) = self.production.tracks.hosts.get(host.slot).copied()
            && self.rules.abilities[t.ability.0 as usize].transfers_release()
            && t.phase != Phase::Leave
            && let Some(child) = t.child
            && self.is_alive_slot(child)
        {
            self.commit_owner_change(child, house);
        }
    }

    pub(crate) fn retire_exit_track<const TRACE: bool>(
        &mut self,
        entity: SlotHandle,
        destroyed: bool,
    ) {
        if let Some(host) = self.production.tracks.links.remove(entity.slot)
            && let Some(t) = self.production.tracks.hosts.get_mut(host.slot)
        {
            t.child = None;
        }
        if let Some(t) = self.production.tracks.remove(entity)
            && let Some(child) = t.child
            && self.is_alive_slot(child)
            && !self.escape_track(t, child)
        {
            self.remove_entity::<TRACE>(child, false, destroyed, None, None);
        }
    }
}
