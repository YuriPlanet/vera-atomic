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
        let input = self.input_frame(frame, observer)?;
        let mut current = Vec::new();
        let mut ground = Vec::new();
        for id in input.selected(selection, InputCapability::Movable) {
            let Some(pose) = self.sim.spatial_pose(id) else {
                continue;
            };
            match pose.layer {
                engine_sim::Layer::Air => current.push(id),
                engine_sim::Layer::Ground if pose.surface_id == 0 && ground_walkable => {
                    current.push(id)
                }
                engine_sim::Layer::Ground if pose.surface_id != 0 => {
                    if self.sim.current_surface_contains_cell(id, target) {
                        current.push(id);
                    } else if ground_walkable
                        && self.sim.ground_surface_accepts_move_target(id, target)
                    {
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
                target: engine_map::SurfaceNode {
                    cell: target,
                    surface: engine_map::SurfaceId(0),
                },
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
        if frame.frame != self.sim.frame() || observer.0 as usize >= self.houses.len() {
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
            template.air_movable && entity.layer == Layer::Air,
        )
    }
    fn selected_template(
        &self,
        entity: &Entity,
        selection: &BTreeSet<Handle>,
    ) -> Option<TemplateCapabilities> {
        if entity.house != self.observer.0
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
        result
    }

    fn relation_of(&self, entity: &Entity) -> Option<InputRelation> {
        if entity.house >= self.house_count {
            return None;
        }
        if entity.house == self.observer.0 {
            Some(InputRelation::Owned)
        } else if self.allied & (1_u32 << entity.house) != 0 {
            Some(InputRelation::Ally)
        } else {
            Some(InputRelation::Enemy)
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
mod tests {
    use super::*;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;

    #[test]
    fn force_attack_capability_uses_targeted_abilities_including_active_only() {
        let rules = engine_schema::compile_ini("capabilities.ini", "[SearchArea:Range]\nRadius=4\n[Ability:Manual]\nTriggerMode=Active\nSearchArea=Range\n[Ability:Auto]\nTriggerMode=Auto\nSearchArea=Range\n[Ability:Other]\nTriggerMode=Active\n[Entity:ManualUnit]\nAbilities=Manual\n[Entity:AutoUnit]\nAbilities=Auto\n[Entity:NonCombat]\nAbilities=Other\n").unwrap();
        let caps = template_capabilities(&rules.rules);
        assert!(caps[rules.symbols.template("ManualUnit").unwrap().0 as usize].armed);
        assert!(caps[rules.symbols.template("AutoUnit").unwrap().0 as usize].armed);
        assert!(!caps[rules.symbols.template("NonCombat").unwrap().0 as usize].armed);
    }
    use engine_schema::{IniLayer, compile_layers};
    use engine_sim::{Command, HouseSetup, Position};

    #[test]
    fn all_supported_ground_locomotors_are_movable_inputs() {
        let rules = engine_schema::compile_ini(
            "input-modes.ini",
            "[Locomotor:A]\nMode=Ground\n[Locomotor:B]\nMode=Ground\n[Locomotor:C]\nMode=Ground\n[Locomotor:D]\nMode=Flight\n[Entity:A]\nLocomotor=A\n[Entity:B]\nLocomotor=B\n[Entity:C]\nLocomotor=C\n[Entity:D]\nLocomotor=D\n",
        ).unwrap().rules;
        let capabilities = template_capabilities(&rules);
        assert!(capabilities[0].ground_movable);
        assert!(capabilities[1].ground_movable);
        assert!(capabilities[2].ground_movable);
        assert!(!capabilities[3].ground_movable);
        assert!(capabilities[3].air_movable);
    }

    #[test]
    fn frame_pose_and_mixed_selection_control_movement_inputs() {
        let compiled = engine_schema::compile_ini(
            "input-poses.ini",
            "[Locomotor:Ground]\nMode=Ground\n[Locomotor:Jump]\nMode=Teleport\n[Locomotor:Air]\nMode=Flight\n[Entity:Ground]\nLocomotor=Ground\n[Entity:Jump]\nLocomotor=Jump\n[Entity:Air]\nLocomotor=Air\n",
        ).unwrap();
        let templates = template_capabilities(&compiled.rules);
        let entity = |handle, name, layer, house, blueprint_pending| Entity {
            handle: Handle(handle),
            x: 0,
            y: 0,
            z: 0,
            layer,
            surface_id: 0,
            facing: 0,
            house,
            template_id: compiled.symbols.template(name).unwrap().0,
            blueprint_pending,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        };
        let mut deck = entity(7, "Ground", Layer::Ground, 0, false);
        deck.surface_id = 7;
        let frame = RenderFramePacket {
            entities: vec![
                entity(0, "Ground", Layer::Ground, 0, false),
                entity(1, "Ground", Layer::Air, 0, false),
                entity(2, "Jump", Layer::Ground, 0, false),
                entity(3, "Air", Layer::Air, 0, false),
                entity(4, "Air", Layer::Ground, 0, false),
                entity(5, "Air", Layer::Air, 1, false),
                entity(6, "Ground", Layer::Ground, 0, true),
                deck,
            ],
            ..RenderFramePacket::default()
        };
        let input = InputFrame {
            frame: &frame,
            observer: HouseId(0),
            allied: 1,
            house_count: 2,
            templates: &templates,
        };
        let selection = (0..=7).map(Handle).collect::<BTreeSet<_>>();
        let handles = |capability| {
            input
                .selected(&selection, capability)
                .into_iter()
                .map(EntityId::to_wire)
                .collect::<Vec<_>>()
        };
        assert_eq!(handles(InputCapability::Movable), vec![0, 2, 3, 7]);
        assert_eq!(handles(InputCapability::GroundMovable), vec![0, 2, 7]);
        assert_eq!(handles(InputCapability::AirMovable), vec![3]);
        let summary = input.selection_summary(&selection, None);
        assert!(summary.movable && summary.ground_movable && summary.air_movable);
        assert_eq!(
            summary.movement_capability(true),
            Some(InputCapability::Movable)
        );
        assert_eq!(
            summary.movement_capability(false),
            Some(InputCapability::AirMovable)
        );
        let ground = input.selection_summary(&BTreeSet::from([Handle(0), Handle(2)]), None);
        assert_eq!(ground.movement_capability(false), None);
        let inactive =
            input.selection_summary(&BTreeSet::from([Handle(1), Handle(4), Handle(6)]), None);
        assert!(!inactive.movable && !inactive.ground_movable && !inactive.air_movable);
    }

    #[test]
    fn movement_targets_preserve_surface_policy_and_fall_back_to_ground() {
        let compiled = engine_schema::compile_ini(
            "input-surface.ini",
            "\
[SurfaceSpan:Start]\nSurfaceId=7\nFrom=0,0\nTo=0,0\nHeight=1\nLandType=Clear\n\
[SurfaceSpan:Target]\nSurfaceId=7\nFrom=1,0\nTo=1,0\nHeight=1\nLandType=Clear\n\
[Locomotor:Drive]\nMode=Ground\nSpeed=100\n\
[Entity:Unit]\nLocomotor=Drive\n\
[Entity:Clock]\nOccupiesCell=no\nEvents=Arm,Close\n\
[Event:Arm]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Close,2)\n\
[Event:Close]\nEvent=OnCustomSignal(Close)\nEffect=Eff_SetSurfaceSpan(Target,false,Reject)\n",
        )
        .unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let clock = compiled.symbols.template("Clock").unwrap();
        let map = StaticMap::from_cells(
            (0..4)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: if x == 3 {
                                engine_schema::LandType::Water as u8
                            } else {
                                0
                            },
                            height: 0,
                            blocked: x == 1,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap();
        let position = |x: i64| Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        };
        let mut host = SessionHost::new(
            map,
            compiled,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 1,
                    alliance: 1,
                },
            ],
            vec![
                Command::Spawn {
                    template: unit,
                    house: HouseId(0),
                    position: position(0),
                },
                Command::SpawnOnSurface {
                    template: unit,
                    house: HouseId(0),
                    position: position(0),
                    surface_id: 7,
                },
                Command::Spawn {
                    template: unit,
                    house: HouseId(1),
                    position: position(2),
                },
                Command::Spawn {
                    template: clock,
                    house: HouseId(0),
                    position: position(2),
                },
            ],
        )
        .unwrap();
        let ids: Vec<_> = host.sim().entities().collect();
        let selected = ids.iter().map(|id| Handle(id.to_wire())).collect();
        let frame = host.snapshot();
        let before = host.sim().state_hash();
        let to_deck = host
            .move_commands_for_selection(
                &frame,
                HouseId(0),
                &selected,
                CellCoord { x: 1, y: 0 },
                false,
            )
            .unwrap();
        assert_eq!(
            to_deck,
            vec![Command::Move {
                house: HouseId(0),
                entities: vec![ids[1]],
                target: CellCoord { x: 1, y: 0 },
                append: false
            }]
        );
        let off_deck = host
            .move_commands_for_selection(
                &frame,
                HouseId(0),
                &selected,
                CellCoord { x: 2, y: 0 },
                true,
            )
            .unwrap();
        assert_eq!(
            off_deck,
            vec![
                Command::Move {
                    house: HouseId(0),
                    entities: vec![ids[0]],
                    target: CellCoord { x: 2, y: 0 },
                    append: false
                },
                Command::MoveOnSurface {
                    house: HouseId(0),
                    entities: vec![ids[1]],
                    target: engine_map::SurfaceNode {
                        cell: CellCoord { x: 2, y: 0 },
                        surface: engine_map::SurfaceId(0)
                    },
                    append: false
                },
            ]
        );
        let upper_only = BTreeSet::from([Handle(ids[1].to_wire())]);
        assert!(
            host.move_commands_for_selection(
                &frame,
                HouseId(0),
                &upper_only,
                CellCoord { x: 3, y: 0 },
                true
            )
            .unwrap()
            .is_empty()
        );
        assert_eq!(host.sim().state_hash(), before);
        for _ in 0..3 {
            host.step(&[]).unwrap();
        }
        assert!(
            host.move_commands_for_selection(
                &frame,
                HouseId(0),
                &selected,
                CellCoord { x: 1, y: 0 },
                false
            )
            .is_none()
        );
        let current = host.snapshot();
        // A disabled but present surface keeps ordinary target-policy handling.
        assert_eq!(
            host.move_commands_for_selection(
                &current,
                HouseId(0),
                &selected,
                CellCoord { x: 1, y: 0 },
                false
            )
            .unwrap(),
            to_deck
        );
        assert!(
            host.move_commands_for_selection(
                &current,
                HouseId(0),
                &selected,
                CellCoord { x: 2, y: 0 },
                false
            )
            .unwrap()
            .is_empty()
        );
    }

    #[test]
    fn input_frame_tracks_capabilities_alliance_ownership_and_generations() {
        let extra = "\
[Tag:Observed]\n\
[Entity:Scout]\nTags=Observed\n\
[Entity:Captor]\nEvents=Steal\n\
[Filter:ObservedFilter]\nRequireTags=Observed\n\
[SearchArea:CaptureArea]\nRadius=2\nMaxTargets=1\nIndexTag=Observed\nTargetFilter=ObservedFilter\n\
[Event:Steal]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,CaptureArea,Capture)\n\
[Effect:Capture]\nOp=Eff_TransferOwner(Target,OwnerHouse)\n";
        let compiled = compile_layers(&[
            IniLayer {
                name: "demo",
                text: include_str!("../app/session/demo.ini"),
            },
            IniLayer {
                name: "rts",
                text: include_str!("../../tests/fixtures/rts-controls.ini"),
            },
            IniLayer {
                name: "capture",
                text: extra,
            },
        ])
        .unwrap();
        let scout = compiled.symbols.template("Scout").unwrap();
        let outpost = compiled.symbols.template("Outpost").unwrap();
        let annex = compiled.symbols.template("Annex").unwrap();
        let captor = compiled.symbols.template("Captor").unwrap();
        let map = StaticMap::from_cells(
            (0..12)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap();
        let spawn = |template, house, x| Command::Spawn {
            template,
            house: HouseId(house),
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits(1 << 31),
            },
        };
        let mut host = SessionHost::new(
            map,
            compiled,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 1,
                    alliance: 1,
                },
            ],
            vec![
                spawn(scout, 0, 1),
                spawn(outpost, 0, 4),
                spawn(annex, 0, 6),
                spawn(scout, 1, 10),
            ],
        )
        .unwrap();
        let ids: Vec<_> = host.sim().entities().collect();
        let selection: BTreeSet<_> = ids.iter().map(|id| Handle(id.to_wire())).collect();
        let original = host.snapshot();
        let hash = host.sim().state_hash();
        let observation = host.input_frame(&original, HouseId(0)).unwrap();
        assert_eq!(
            observation.relation(Handle(ids[3].to_wire())),
            Some(InputRelation::Enemy)
        );
        let summary = observation.selection_summary(&selection, Some(Handle(ids[3].to_wire())));
        assert!(summary.selected && summary.movable && summary.armed);
        assert!(!summary.factories_only);
        assert_eq!(summary.hovered, Some(InputRelation::Enemy));
        let factory_selection = BTreeSet::from([Handle(ids[1].to_wire())]);
        let factory = observation.selection_summary(&factory_selection, None);
        assert!(factory.selected && factory.factories_only);
        assert!(!factory.movable && !factory.armed);
        assert_eq!(
            observation.selection_summary(&BTreeSet::new(), None),
            InputSummary::default()
        );
        for handles in [
            selection.clone(),
            factory_selection,
            BTreeSet::from([Handle(ids[0].to_wire()), Handle(ids[3].to_wire())]),
            BTreeSet::from([Handle(u64::MAX)]),
        ] {
            let flags = observation.selection_summary(&handles, None);
            let all = observation.selected(&handles, InputCapability::Any);
            let factories = observation.selected(&handles, InputCapability::Factory);
            assert_eq!(flags.selected, !all.is_empty());
            assert_eq!(
                flags.movable,
                !observation
                    .selected(&handles, InputCapability::Movable)
                    .is_empty()
            );
            assert_eq!(
                flags.armed,
                !observation
                    .selected(&handles, InputCapability::Armed)
                    .is_empty()
            );
            assert_eq!(flags.factory, !factories.is_empty());
            assert_eq!(
                flags.factories_only,
                !all.is_empty() && all.len() == factories.len()
            );
        }
        assert_eq!(
            observation.selected(&selection, InputCapability::Any),
            ids[..3]
        );
        assert_eq!(
            observation.selected(&selection, InputCapability::Movable),
            vec![ids[0]]
        );
        assert_eq!(
            observation.selected(&selection, InputCapability::Armed),
            vec![ids[0]]
        );
        assert_eq!(
            observation.selected(&selection, InputCapability::Factory),
            vec![ids[1]]
        );
        assert_eq!(host.sim().state_hash(), hash);
        assert!(host.input_frame(&original, HouseId(2)).is_none());
        host.step(&[Command::SetAlliance {
            house: HouseId(1),
            alliance: 0,
        }])
        .unwrap();
        assert!(host.input_frame(&original, HouseId(0)).is_none());
        let allied_frame = host.snapshot();
        assert_eq!(
            host.input_frame(&allied_frame, HouseId(0))
                .unwrap()
                .relation(Handle(ids[3].to_wire())),
            Some(InputRelation::Ally)
        );
        host.step(&[
            Command::SetAlliance {
                house: HouseId(1),
                alliance: 1,
            },
            spawn(captor, 1, 2),
        ])
        .unwrap();
        let captured = host.snapshot();
        let observation = host.input_frame(&captured, HouseId(0)).unwrap();
        assert_eq!(
            observation.relation(Handle(ids[0].to_wire())),
            Some(InputRelation::Enemy)
        );
        assert!(
            !observation
                .selected(&selection, InputCapability::Any)
                .contains(&ids[0])
        );
        host.step(&[Command::Despawn { entity: ids[0] }, spawn(scout, 0, 1)])
            .unwrap();
        let fresh = host.snapshot();
        let replacement = host
            .sim()
            .entities()
            .find(|&id| {
                id != ids[0]
                    && host.sim().template(id) == Some(scout)
                    && host.sim().owner(id) == Some(HouseId(0))
            })
            .unwrap();
        assert_ne!(replacement, ids[0]);
        let observation = host.input_frame(&fresh, HouseId(0)).unwrap();
        assert_eq!(observation.relation(Handle(ids[0].to_wire())), None);
        let selected = BTreeSet::from([Handle(ids[0].to_wire()), Handle(replacement.to_wire())]);
        assert_eq!(
            observation.selected(&selected, InputCapability::Armed),
            vec![replacement]
        );
    }
}
