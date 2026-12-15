// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-owned frozen building and resource observations.
use crate::sprite::{SpriteInstance, SpriteScene};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket, ResourceCell,
    fog::{FogCell, FogView},
};
use std::collections::BTreeMap;

#[cfg(test)]
#[path = "fog_memory_tests.rs"]
mod tests;

const MAX_BUILDINGS: usize = 8_192;
const MAX_BUILDING_BYTES: usize = 64 * 1024 * 1024;
const MAX_RESOURCES: usize = 65_536;

/// Only last-observed data, suitable for the minimap as well as world rendering.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RememberedBuilding {
    pub cell: [i32; 2],
    pub house: u32,
    pub position: [f32; 3],
}

struct Building {
    info: RememberedBuilding,
    // Preserve submission order and each resolved material. Never consult a live
    // entity or advance an attachment clock when drawing a memory.
    parts: Box<[SpriteInstance]>,
    bytes: usize,
    observed: u64,
    tint: [f32; 3],
    brightness: f32,
}

#[derive(Default)]
pub(super) struct Memory {
    observer: Option<u32>,
    last_frame: u64,
    view: Option<FogView>,
    buildings: BTreeMap<Handle, Building>,
    resources: BTreeMap<(i32, i32, u32), ResourceCell>,
    bytes: usize,
    styles: Vec<(usize, [f32; 3], f32)>,
}

impl Memory {
    pub(super) fn begin(&mut self, frame: &RenderFramePacket) {
        let view = frame
            .fog
            .as_ref()
            .filter(|view| frame.observer == Some(view.observer));
        if view.map(|v| v.observer) != self.observer || frame.frame < self.last_frame {
            *self = Self::default();
        }
        let Some(view) = view else {
            *self = Self::default();
            return;
        };
        self.observer = Some(view.observer);
        self.last_frame = frame.frame;
        self.view = Some(view.clone());
        self.styles.clear();
        self.buildings.retain(|_, item| {
            let hostile = 1_u32
                .checked_shl(item.info.house)
                .is_some_and(|bit| view.allied_houses & bit == 0);
            let retained =
                hostile && view.get(item.info.cell[0], item.info.cell[1]) == FogCell::Fog;
            if !retained {
                self.bytes -= item.bytes;
            }
            retained
        });
        // A currently admitted identity supersedes every older observation,
        // including a now-allied building whose old owner was an enemy.
        if !self.buildings.is_empty() {
            for entity in &frame.entities {
                if let Some(item) = self.buildings.remove(&entity.handle) {
                    self.bytes -= item.bytes;
                }
                if self.buildings.is_empty() {
                    break;
                }
            }
        }
        self.resources
            .retain(|&(x, y, _), _| view.get(x, y) == FogCell::Fog);
        for resource in frame
            .resources
            .iter()
            .filter(|r| r.amount > 0 && r.capacity > 0 && view.get(r.x, r.y) == FogCell::Visible)
        {
            if self.resources.len() >= MAX_RESOURCES {
                break;
            }
            self.resources
                .insert((resource.x, resource.y, resource.resource), *resource);
        }
    }

    pub(super) fn observe(
        &mut self,
        frame: &RenderFramePacket,
        entity: &Entity,
        parts: &[SpriteInstance],
    ) {
        let Some(view) = &self.view else {
            return;
        };
        let cell = [(entity.x >> 32) as i32, (entity.y >> 32) as i32];
        if entity.blueprint_pending
            || view.get(cell[0], cell[1]) != FogCell::Visible
            || 1_u32
                .checked_shl(entity.house)
                .is_none_or(|bit| view.allied_houses & bit != 0)
        {
            return;
        }
        let Some(body) = parts.iter().find(|part| part.primary) else {
            return;
        };
        // Charge each frozen surface at full size even if its Arc is currently
        // shared with the frame cache. Evicting a material must not grow memory.
        let bytes = parts
            .iter()
            .fold(std::mem::size_of::<Building>(), |sum, part| {
                sum.saturating_add(std::mem::size_of::<SpriteInstance>())
                    .saturating_add(std::mem::size_of::<crate::sprite::SpriteFrame>())
                    .saturating_add(part.frame.rgba().len())
                    .saturating_add(std::mem::size_of_val(part.frame.depth()))
            });
        if let Some(previous) = self.buildings.remove(&entity.handle) {
            self.bytes -= previous.bytes;
        }
        if self.buildings.len() >= MAX_BUILDINGS
            || self.bytes.saturating_add(bytes) > MAX_BUILDING_BYTES
        {
            return;
        }
        let clone_part = |part: &SpriteInstance| {
            let mut result = part.clone();
            result.entity = Handle(u64::MAX);
            result.primary = false;
            result.pickable = false;
            result.pick_through = true;
            result
        };
        self.buildings.insert(
            entity.handle,
            Building {
                info: RememberedBuilding {
                    cell,
                    house: entity.house,
                    position: body.position,
                },
                parts: parts.iter().map(clone_part).collect(),
                bytes,
                observed: frame.frame,
                tint: [1.0; 3],
                brightness: 1.0,
            },
        );
        self.bytes += bytes;
    }

    pub(super) fn apply_observed_tints(
        &mut self,
        frame: u64,
        styles: &super::state_tints::StateTints,
    ) {
        for (handle, item) in &mut self.buildings {
            if item.observed == frame
                && self.view.as_ref().is_some_and(|view| {
                    view.get(item.info.cell[0], item.info.cell[1]) == FogCell::Visible
                })
            {
                (item.tint, item.brightness) = styles.snapshot(*handle);
            }
        }
    }

    pub(super) fn append(&mut self, sprites: &mut SpriteScene) {
        let Some(view) = &self.view else {
            return;
        };
        for item in self
            .buildings
            .values()
            .filter(|item| view.get(item.info.cell[0], item.info.cell[1]) == FogCell::Fog)
        {
            for part in &item.parts {
                if !part.frame.darken() {
                    self.styles
                        .push((sprites.instances.len(), item.tint, item.brightness));
                }
                sprites.instances.push(part.clone());
            }
        }
    }

    pub(super) fn apply_tints(&self, sprites: &mut SpriteScene) {
        for &(index, tint, brightness) in &self.styles {
            if let Some(sprite) = sprites.instances.get_mut(index) {
                for (channel, factor) in sprite.tint.iter_mut().zip(tint) {
                    *channel *= factor;
                }
                sprite.lighting[3] = (sprite.lighting[3] * brightness).clamp(0.0, 2.0);
            }
        }
    }

    pub(super) fn resources(&self) -> impl Iterator<Item = &ResourceCell> {
        self.resources.values().filter(|r| {
            self.view
                .as_ref()
                .is_some_and(|v| v.get(r.x, r.y) == FogCell::Fog)
        })
    }

    pub(super) fn buildings(&self) -> impl Iterator<Item = &RememberedBuilding> {
        self.buildings
            .values()
            .filter(|b| {
                self.view
                    .as_ref()
                    .is_some_and(|v| v.get(b.info.cell[0], b.info.cell[1]) == FogCell::Fog)
            })
            .map(|b| &b.info)
    }
}
