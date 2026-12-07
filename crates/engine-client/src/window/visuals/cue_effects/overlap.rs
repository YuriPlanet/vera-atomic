// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Conservative, same-frame matching of built-in fallback flares.
use engine_render_proto::fx::{Cue, CueKind, Point, Pose};
use std::collections::BTreeMap;

type Key = (u64, u64, i64, i64, i64);
type ProjectileKey = (Key, u8, u16);

#[derive(Clone, Copy, Default)]
enum Slot {
    #[default]
    Empty,
    One(usize),
    Many,
}
impl Slot {
    fn add(&mut self, index: usize) {
        *self = match self {
            Self::Empty => Self::One(index),
            _ => Self::Many,
        };
    }
    fn one(self) -> Option<usize> {
        if let Self::One(index) = self {
            Some(index)
        } else {
            None
        }
    }
    fn many(self) -> bool {
        matches!(self, Self::Many)
    }
}
#[derive(Default)]
struct Group {
    arrival: Slot,
    damage: Slot,
    death: Slot,
}

fn key(frame: u64, handle: u64, point: Point) -> Key {
    (frame, handle, point.x, point.y, point.z)
}
fn projectile_key(frame: u64, handle: u64, pose: Pose) -> ProjectileKey {
    (
        key(frame, handle, pose.position),
        pose.layer as u8,
        pose.surface_id,
    )
}

/// An authored animation can establish that its arrival is visible, but is never suppressed.
pub(super) fn suppressed(
    cues: &[Cue],
    fallback: impl Fn(&Cue) -> bool,
    arrival_visible: impl Fn(&Cue) -> bool,
) -> Vec<bool> {
    let mut result = vec![false; cues.len()];
    if cues.len() < 2 {
        return result;
    }
    let mut targets = BTreeMap::<Key, Group>::new();
    let mut projectiles = BTreeMap::<ProjectileKey, Group>::new();
    for (index, cue) in cues.iter().enumerate() {
        match cue.kind {
            CueKind::ProjectileArrived {
                projectile,
                target,
                pose,
                ..
            } => {
                projectiles
                    .entry(projectile_key(cue.frame, projectile.0, pose))
                    .or_default()
                    .arrival
                    .add(index);
                if let Some(target) = target {
                    targets
                        .entry(key(cue.frame, target.0, pose.position))
                        .or_default()
                        .arrival
                        .add(index);
                }
            }
            CueKind::DamageApplied {
                entity,
                pose: Some(pose),
                ..
            } => {
                targets
                    .entry(key(cue.frame, entity.0, pose.position))
                    .or_default()
                    .damage
                    .add(index);
            }
            CueKind::EntityDestroyed {
                entity,
                pose: Some(pose),
                ..
            } => {
                projectiles
                    .entry(projectile_key(cue.frame, entity.0, pose))
                    .or_default()
                    .death
                    .add(index);
                targets
                    .entry(key(cue.frame, entity.0, pose.position))
                    .or_default()
                    .death
                    .add(index);
            }
            _ => {}
        }
    }
    for group in projectiles.values() {
        if let (Some(arrival), Some(death)) = (group.arrival.one(), group.death.one())
            && ordered(cues, arrival, death)
            && arrival_visible(&cues[arrival])
            && fallback(&cues[death])
        {
            result[death] = true;
        }
    }
    for group in targets.values() {
        if group.arrival.many() || group.damage.many() || group.death.many() {
            continue;
        }
        let (arrival, damage, death) = (group.arrival.one(), group.damage.one(), group.death.one());
        if let (Some(arrival), Some(damage)) = (arrival, damage)
            && !ordered(cues, arrival, damage)
        {
            continue;
        }
        if let (Some(arrival), Some(death)) = (arrival, death)
            && !ordered(cues, arrival, death)
        {
            continue;
        }
        if let (Some(damage), Some(death)) = (damage, death)
            && !ordered(cues, damage, death)
        {
            continue;
        }
        if let (Some(damage), Some(death)) = (damage, death)
            && pose(&cues[damage]) != pose(&cues[death])
        {
            continue;
        }
        let has_visible_arrival = arrival.is_some_and(|index| arrival_visible(&cues[index]));
        if !has_visible_arrival && !(damage.is_some() && death.is_some()) {
            continue;
        }
        let candidates = [death, damage, arrival];
        let mut winner = false;
        for index in candidates.into_iter().flatten() {
            if result[index] || !fallback(&cues[index]) {
                continue;
            }
            if winner {
                result[index] = true;
            } else {
                winner = true;
            }
        }
    }
    result
}

fn ordered(cues: &[Cue], first: usize, second: usize) -> bool {
    first < second && cues[first].sequence < cues[second].sequence
}

fn pose(cue: &Cue) -> Option<Pose> {
    match cue.kind {
        CueKind::DamageApplied { pose, .. } | CueKind::EntityDestroyed { pose, .. } => pose,
        _ => None,
    }
}
