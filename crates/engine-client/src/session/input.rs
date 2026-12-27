// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-bound input projection over the same visible frame used for picking.
use std::collections::BTreeSet;

use engine_map::CellCoord;
use engine_render_proto::{Entity, Handle, Layer, RenderFramePacket};
use engine_schema::{LocomotorMode, Rules};
use engine_sim::{EntityId, HouseId};

use super::SessionHost;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct TemplateCapabilities {
    ground_movable: bool,
    air_movable: bool,
    grounded_takeoff: bool,
    armed: bool,
    factory: bool,
}

pub(super) fn template_capabilities(rules: &Rules) -> Vec<TemplateCapabilities> {
    rules
        .templates()
        .iter()
        .map(|template| TemplateCapabilities {
            ground_movable: template.footprint.len() <= 1
                && template
                    .locomotor
                    .and_then(|id| rules.locomotors.get(id.0 as usize))
                    .is_some_and(|locomotor| {
                        matches!(
                            locomotor.mode,
                            Some(LocomotorMode::Ground | LocomotorMode::Teleport)
                        )
                    }),
            air_movable: template
                .locomotor
                .and_then(|id| rules.locomotors.get(id.0 as usize))
                .is_some_and(|locomotor| locomotor.mode == Some(LocomotorMode::Flight)),
            grounded_takeoff: template
                .locomotor
                .and_then(|id| rules.locomotors.get(id.0 as usize))
                .and_then(|l| l.vector_motion.as_ref())
                .is_some_and(|m| m.lands_when_idle()),
            armed: template.abilities.iter().any(|id| {
                rules
                    .abilities
                    .get(id.0 as usize)
                    .is_some_and(|ability| ability.search_area.is_some())
            }),
            factory: template.abilities.iter().any(|id| {
                rules
                    .abilities
                    .get(id.0 as usize)
                    .is_some_and(|ability| ability.queue_manager.is_some())
            }),
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputCapability {
    Any,
    Movable,
    GroundMovable,
    AirMovable,
    Armed,
    Factory,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputRelation {
    Owned,
    Ally,
    Enemy,
    /// A visible appearance which does not, by itself, grant an attack cursor.
    Apparent,
}

/// Allocation-free capability and hover summary for a single input frame.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct InputSummary {
    pub selected: bool,
    pub movable: bool,
    pub ground_movable: bool,
    pub surface_movable: bool,
    pub air_movable: bool,
    pub armed: bool,
    /// A local shooter other than the entity under the pointer.
    pub force_fire: bool,
    pub factory: bool,
    pub factories_only: bool,
    pub hovered: Option<InputRelation>,
}

impl InputSummary {
    /// A non-walkable surface can be addressed only by selected active aircraft.
    pub fn movement_capability(self, walkable: bool) -> Option<InputCapability> {
        if walkable && self.movable {
            Some(InputCapability::Movable)
        } else if self.air_movable {
            Some(InputCapability::AirMovable)
        } else {
            None
        }
    }
}

/// Borrowed for one frame. Selection queries scan visible entities once, then
/// preserve the stable selected-handle order; no rule traversal occurs per entity.
pub struct InputFrame<'a> {
    frame: &'a RenderFramePacket,
    sim: &'a engine_sim::Sim,
    observer: HouseId,
    allied: u32,
    house_count: u32,
    templates: &'a [TemplateCapabilities],
}

impl SessionHost {
    /// Bind a click to owned movers. A node on the current plane retains normal
    /// target-policy handling; only a missing node falls back to ground.
    pub fn move_commands_for_selection(
        &self,
        frame: &RenderFramePacket,
        observer: HouseId,
        selection: &BTreeSet<Handle>,
        target: CellCoord,
        ground_walkable: bool,
    ) -> Option<Vec<engine_sim::Command>> {
        self.move_commands_for_node(
            frame,
            observer,
            selection,
            engine_map::SurfaceNode {
                cell: target,
                surface: engine_map::SurfaceId(0),
            },
            ground_walkable,
        )
    }

    pub fn move_commands_for_node(
        &self,
        frame: &RenderFramePacket,
        observer: HouseId,
        selection: &BTreeSet<Handle>,
        node: engine_map::SurfaceNode,
        ground_walkable: bool,
    ) -> Option<Vec<engine_sim::Command>> {
        let target = node.cell;
        let input = self.input_frame(frame, observer)?;
        let mut current = Vec::new();
        let mut ground = Vec::new();
        for id in input.selected(selection, InputCapability::Movable) {
            let Some(pose) = self.sim.spatial_pose(id) else {
                continue;
            };
            match pose.layer {
                _ if self.sim.uses_flight_orders(id) => current.push(id),
                engine_sim::Layer::Ground if node.surface.0 != 0 => {
                    if self.sim.surface_accepts_move_target(id, node) {
                        ground.push(id);
                    }
                }
                engine_sim::Layer::Ground if pose.surface_id == 0 && ground_walkable => {
                    current.push(id)
                }
                engine_sim::Layer::Ground if pose.surface_id != 0 => {
                    if self.sim.current_surface_contains_cell(id, target) {
                        current.push(id);
                    } else if ground_walkable && self.sim.surface_accepts_move_target(id, node) {
                        ground.push(id);
                    }
                }
                _ => {}
            }
        }
        let mut commands = Vec::new();
        if !current.is_empty() {
            commands.push(engine_sim::Command::Move {
                house: observer,
                entities: current,
                target,
                append: false,
            });
        }
        if !ground.is_empty() {
            commands.push(engine_sim::Command::MoveOnSurface {
                house: observer,
                entities: ground,
                target: node,
                append: false,
            });
        }
        Some(commands)
    }

    /// Returns None for an invalid observer or a stale frame. `frame` must come
    /// from this host's active observation stream, not a different session.
    pub fn input_frame<'a>(
        &'a self,
        frame: &'a RenderFramePacket,
        observer: HouseId,
    ) -> Option<InputFrame<'a>> {
        if frame.observer != Some(observer.0)
            || frame
                .fog
                .as_ref()
                .is_some_and(|view| view.observer != observer.0)
            || frame.frame != self.sim.frame()
            || observer.0 as usize >= self.houses.len()
        {
            return None;
        }
        let mut allied = 0_u32;
        for house in 0..self.houses.len() {
            if self
                .sim
                .houses_are_allied(observer, HouseId(house as u32))?
            {
                allied |= 1_u32 << house;
            }
        }
        Some(InputFrame {
            frame,
            sim: &self.sim,
            observer,
            allied,
            house_count: self.houses.len() as u32,
            templates: &self.input_templates,
        })
    }
}

impl InputFrame<'_> {
    fn movement(template: TemplateCapabilities, entity: &Entity) -> (bool, bool) {
        if entity.blueprint_pending {
            return (false, false);
        }
        (
            template.ground_movable && entity.layer == Layer::Ground,
            template.air_movable && (entity.layer == Layer::Air || template.grounded_takeoff),
        )
    }
    fn selected_template(
        &self,
        entity: &Entity,
        selection: &BTreeSet<Handle>,
    ) -> Option<TemplateCapabilities> {
        if !entity.identity.controlled_by(self.observer.0)
            || !selection.contains(&entity.handle)
            || EntityId::from_wire(entity.handle.0).is_none()
        {
            return None;
        }
        self.templates.get(entity.template_id as usize).copied()
    }

    /// Evaluate selection capabilities and the hovered relation in one scan.
    pub fn selection_summary(
        &self,
        selection: &BTreeSet<Handle>,
        hovered: Option<Handle>,
    ) -> InputSummary {
        if selection.is_empty() && hovered.is_none() {
            return InputSummary::default();
        }
        let mut result = InputSummary::default();
        let mut non_factory = false;
        for entity in &self.frame.entities {
            if hovered == Some(entity.handle) && result.hovered.is_none() {
                result.hovered = self.relation_of(entity);
            }
            if let Some(template) = self.selected_template(entity, selection) {
                result.selected = true;
                let (ground, air) = Self::movement(template, entity);
                result.ground_movable |= ground;
                result.surface_movable |= ground && entity.surface_id != 0;
                result.air_movable |= air;
                result.movable |= ground || air;
                result.armed |= template.armed;
                result.force_fire |= template.armed && hovered != Some(entity.handle);
                let factory = template.factory && !entity.blueprint_pending;
                result.factory |= factory;
                non_factory |= !factory;
            }
        }
        result.factories_only = result.selected && !non_factory;
        if result.hovered == Some(InputRelation::Apparent) {
            result.force_fire = result.armed
                && hovered
                    .and_then(|id| EntityId::from_wire(id.0))
                    .is_some_and(|target| self.local_detectors(selection, target).next().is_some());
            if result.force_fire {
                result.hovered = Some(InputRelation::Enemy);
            }
        }
        result
    }

    fn relation_of(&self, entity: &Entity) -> Option<InputRelation> {
        if entity.identity.controlled_by(self.observer.0) {
            return Some(InputRelation::Owned);
        }
        if let Some(house) = entity.identity.known_house() {
            if house >= self.house_count {
                return None;
            }
            if self.allied & (1_u32 << house) != 0 {
                return Some(InputRelation::Ally);
            }
        }
        Some(if entity.identity.manual_attack() {
            InputRelation::Enemy
        } else {
            InputRelation::Apparent
        })
    }

    // A detector carried by a single shooter must never grant the rest of
    // the selection a firing solution. Use the same bounded order for the
    // hover preview and the actual command.
    fn local_detectors<'a>(
        &'a self,
        selection: &'a BTreeSet<Handle>,
        target: EntityId,
    ) -> impl Iterator<Item = EntityId> + 'a {
        let mut budget = 65_536;
        self.frame.entities.iter().filter_map(move |entity| {
            let shooter = EntityId::from_wire(entity.handle.0)?;
            (shooter != target
                && self.selected_template(entity, selection)?.armed
                && self
                    .sim
                    .manual_attack_permitted(self.observer, shooter, target, &mut budget)
                    == Ok(true))
            .then_some(shooter)
        })
    }

    pub fn attackers(&self, selection: &BTreeSet<Handle>, target: EntityId) -> Vec<EntityId> {
        match self.relation(Handle(target.to_wire())) {
            None => Vec::new(),
            Some(InputRelation::Apparent) => {
                let mut detected: Vec<_> = self.local_detectors(selection, target).collect();
                detected.sort_unstable_by_key(|id| id.to_wire());
                detected.dedup();
                detected
            }
            Some(_) => self.selected(selection, InputCapability::Armed),
        }
    }

    pub fn relation(&self, handle: Handle) -> Option<InputRelation> {
        let entity = self
            .frame
            .entities
            .iter()
            .find(|entity| entity.handle == handle)?;
        self.relation_of(entity)
    }

    pub fn selected(
        &self,
        selection: &BTreeSet<Handle>,
        capability: InputCapability,
    ) -> Vec<EntityId> {
        let mut result = Vec::new();
        for entity in &self.frame.entities {
            let Some(template) = self.selected_template(entity, selection) else {
                continue;
            };
            let allowed = match capability {
                InputCapability::Any => true,
                InputCapability::Movable => {
                    let (ground, air) = Self::movement(template, entity);
                    ground || air
                }
                InputCapability::GroundMovable => Self::movement(template, entity).0,
                InputCapability::AirMovable => Self::movement(template, entity).1,
                InputCapability::Armed => template.armed,
                InputCapability::Factory => template.factory && !entity.blueprint_pending,
            };
            if allowed && let Some(id) = EntityId::from_wire(entity.handle.0) {
                result.push((entity.handle, id));
            }
        }
        result.sort_unstable_by_key(|(handle, _)| *handle);
        result.dedup_by_key(|(handle, _)| *handle);
        result.into_iter().map(|(_, id)| id).collect()
    }
}

#[cfg(test)]
mod tests;
