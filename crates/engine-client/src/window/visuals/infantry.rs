// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Select client animation actions from visible state and the occupied surface.
use crate::{
    session::SessionHost,
    visuals::{VisualDef, VisualPose},
};
use engine_map::{CellCoord, SurfaceId, SurfaceNode};
use engine_render_proto::{Entity, Layer};
use engine_schema::LandType;
use std::collections::HashMap;

const CHUNK_SIDE: i32 = 64;

#[derive(Default)]
pub(super) struct WaterIndex {
    chunks: HashMap<(u16, i32, i32), Vec<[i32; 4]>>,
}

impl WaterIndex {
    pub fn new(host: &SessionHost, needed: bool) -> Self {
        let mut result = Self::default();
        if !needed {
            return result;
        }
        for span in host
            .rules()
            .surface_spans
            .iter()
            .filter(|span| span.land_type == LandType::Water)
        {
            let rect = [span.from.0, span.from.1, span.to.0, span.to.1];
            for y in span.from.1.div_euclid(CHUNK_SIDE)..=span.to.1.div_euclid(CHUNK_SIDE) {
                for x in span.from.0.div_euclid(CHUNK_SIDE)..=span.to.0.div_euclid(CHUNK_SIDE) {
                    result
                        .chunks
                        .entry((span.surface_id, x, y))
                        .or_default()
                        .push(rect);
                }
            }
        }
        result
    }

    fn contains(&self, surface: u16, cell: CellCoord) -> bool {
        self.chunks
            .get(&(
                surface,
                cell.x.div_euclid(CHUNK_SIDE),
                cell.y.div_euclid(CHUNK_SIDE),
            ))
            .is_some_and(|rects| {
                rects
                    .iter()
                    .any(|r| (r[0]..=r[2]).contains(&cell.x) && (r[1]..=r[3]).contains(&cell.y))
            })
    }
}

fn wet(host: Option<&SessionHost>, water: Option<&WaterIndex>, entity: &Entity) -> bool {
    if entity.layer != Layer::Ground {
        return false;
    }
    let Some(host) = host else {
        return false;
    };
    let cell = CellCoord {
        x: (entity.x >> 32) as i32,
        y: (entity.y >> 32) as i32,
    };
    let node = SurfaceNode {
        surface: SurfaceId(entity.surface_id),
        cell,
    };
    if let Some(terrain) = host.map().surface_cell(node) {
        return terrain.land_type == LandType::Water as u8;
    }
    if entity.surface_id == 0 {
        return false;
    }
    water.is_some_and(|index| index.contains(entity.surface_id, cell))
}

#[derive(Default, Clone, Copy)]
pub(super) struct Attack {
    pub airborne: bool,
    pub secondary: bool,
}

/// Reactions use only successive visible observations. Losing sight resets the clock.
pub(super) fn reaction(
    seq: &crate::visuals::InfantrySequence,
    now: u64,
    stance: (bool, Option<u64>),
    idle_since: u64,
    moving: Option<u64>,
    firing: Option<u64>,
    attack: Attack,
) -> Option<VisualPose> {
    let duration = |action| seq.layout(action).map_or(0, |l| l.duration());
    let action = seq.firing_action(attack.airborne, stance.0, attack.secondary, false);
    let elapsed = firing.and_then(|start| now.checked_sub(start));
    let fire = elapsed.filter(|&elapsed| elapsed < duration(action));
    if attack.airborne && seq.layout(23).is_some() {
        if let Some(age) = fire {
            return seq.action_pose(usize::from(action), age);
        }
        if let Some(start) = moving
            && let Some(pose) = seq.action_pose(24, now.saturating_sub(start))
        {
            return Some(pose);
        }
        return seq.action_pose(23, now.saturating_sub(idle_since));
    }
    {
        let (prone, since) = stance;
        let age = since.map_or(now.saturating_add(duration(5).max(duration(7))), |start| {
            now.saturating_sub(start)
        });
        if prone {
            let down = duration(5);
            if age < down {
                return seq.action_pose(5, age);
            }
            if let Some(elapsed) = firing
                .filter(|&start| since.is_none_or(|change| start >= change))
                .and_then(|start| now.checked_sub(start))
                .filter(|&n| n < duration(action))
            {
                return seq.action_pose(usize::from(action), elapsed);
            }
            return if let Some(start) = moving {
                seq.action_pose(6, (age - down).min(now.saturating_sub(start)))
            } else {
                seq.action_pose(2, age - down)
            };
        }
        if age < duration(7) {
            return seq.action_pose(7, age);
        }
    }
    if attack.secondary
        && let Some(elapsed) = fire
    {
        return seq.action_pose(usize::from(action), elapsed);
    }
    let delay = u64::from(seq.idle_interval);
    if delay > 0 && moving.is_none() && fire.is_none() {
        let elapsed = now.saturating_sub(idle_since);
        let cycle = delay + duration(9).max(duration(10));
        let action = if elapsed / cycle % 2 == 1 && seq.layout(10).is_some() {
            10
        } else {
            9
        };
        let stage = (elapsed % cycle).checked_sub(delay)?;
        if stage < duration(action) {
            return seq.action_pose(usize::from(action), stage);
        }
    }
    None
}

pub(super) fn pose(
    host: Option<&SessionHost>,
    water: Option<&WaterIndex>,
    def: &VisualDef,
    entity: &Entity,
    now: u64,
    firing: Option<u64>,
    moving: Option<u64>,
) -> VisualPose {
    if let Some(&(action, _)) = def
        .action_tags
        .iter()
        .find(|(_, tag)| super::observe::has_tag(host, entity, *tag))
    {
        return VisualPose::Action {
            action,
            elapsed_frames: now,
        };
    }
    let uses_water = def.infantry.as_ref().is_some_and(|sequence| {
        [16, 17, 22]
            .into_iter()
            .any(|action| sequence.layout(action).is_some())
    });
    let base = def.pose_on_surface(now, firing, moving, uses_water && wet(host, water, entity));
    if let Some(seq) = &def.infantry
        && (seq.layout(38).is_some() || seq.layout(39).is_some())
        && let Some(host) = host
        && let Some(id) = engine_sim::EntityId::from_wire(entity.handle.0)
        && let Some((loading, loaded)) = host.sim().route_activity(id)
    {
        match base {
            VisualPose::Action { action: 0 | 1, .. } if loading.is_some() => {
                return seq
                    .action_pose(38, loading.unwrap_or_default())
                    .unwrap_or(base);
            }
            VisualPose::Action {
                action: 3,
                elapsed_frames,
            } if loaded => return seq.action_pose(39, elapsed_frames).unwrap_or(base),
            _ => {}
        }
    }
    base
}

pub(super) fn death_selection(
    host: Option<&SessionHost>,
    water: Option<&WaterIndex>,
    def: &VisualDef,
    entity: &Entity,
    warhead: Option<u32>,
) -> Option<(Option<u8>, u64)> {
    if let Some(layout) = warhead.and_then(|id| def.inf_death_warheads.get(&id)) {
        return Some((None, layout.duration()));
    }
    if let Some(sequence) = &def.infantry {
        let action = if sequence.layout(20).is_some() && wet(host, water, entity) {
            20
        } else {
            11
        };
        if let Some(layout) = sequence.layout(action) {
            return Some((Some(action), layout.duration()));
        }
    }
    def.inf_death.map(|layout| (None, layout.duration()))
}

#[cfg(test)]
mod tests;
