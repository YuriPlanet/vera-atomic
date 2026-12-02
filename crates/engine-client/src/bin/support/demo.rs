// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared scenario assembly and frame driver for the graphical and headless clients.

use std::collections::{BTreeSet, VecDeque};
use std::error::Error;
use std::io;
use std::path::Path;
use std::sync::Arc;

use engine_map::{CellCoord, StaticMap};
use engine_math::SimFixed;
use engine_render_proto::{
    Cell, Entity, EntityMeter, Gauge, Handle, Layer, MeterError, RenderFramePacket, TerrainPacket,
};
use engine_schema::{IniLayer, Rules, compile_ini, compile_layers};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, MAX_ENTITIES, Position, Sim};

use super::retail;
use engine_net::{MAX_RECORDING_FRAMES, Recorder, Replay, ReplayError};

const DEMO_RULES: &str = include_str!("demo.ini");
const NEIGHBORS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

fn render_layer(layer: engine_sim::Layer) -> Layer {
    match layer {
        engine_sim::Layer::Ground => Layer::Ground,
        engine_sim::Layer::Air => Layer::Air,
        engine_sim::Layer::Subterranean => Layer::Subterranean,
    }
}

fn render_entity(
    handle: EntityId,
    pose: engine_sim::SpatialPose,
    facing: u16,
    house: HouseId,
    template_id: u32,
    blueprint_pending: bool,
) -> Entity {
    Entity {
        handle: Handle(handle.to_wire()),
        x: pose.position.x.to_bits(),
        y: pose.position.y.to_bits(),
        z: pose.z.to_bits(),
        layer: render_layer(pose.layer),
        surface_id: pose.surface_id,
        facing,
        house: house.0,
        appearance: None,
        template_id,
        blueprint_pending,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    }
}

mod commands;
mod map;
mod replay;
mod scenario;
pub mod ui;
pub use commands::Order;
use map::{center_coordinate, layout, terrain_packet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DemoProgress {
    pub live: usize,
    pub arrived: usize,
    pub cycled: usize,
}

pub struct DemoSession {
    pub(crate) sim: Sim,
    pub(crate) rules: Rules,
    pub(crate) map: Arc<StaticMap>,
    pub(crate) setup: Vec<Command>,
    pub(crate) houses: Vec<HouseSetup>,
    terrain: TerrainPacket,
    waypoints: [(i32, i32); 3],
    capture: Option<Recorder>,
}

mod presentation;

impl DemoSession {
    pub fn visual_alpha(&self) -> Vec<Option<i64>> {
        self.rules
            .templates()
            .iter()
            .map(|entity| entity.alpha)
            .collect()
    }

    pub fn terrain(&self) -> &TerrainPacket {
        &self.terrain
    }

    pub fn snapshot(&self) -> RenderFramePacket {
        self.snapshot_with_audio(&[])
    }

    /// Resolve optional audio mappings on the client, from the same raw frame.
    pub fn snapshot_with_audio(
        &self,
        audio: &[engine_client::presentation::AudioRule],
    ) -> RenderFramePacket {
        self.snapshot_with_budget(audio, 65_536)
    }

    fn snapshot_with_budget(
        &self,
        audio: &[engine_client::presentation::AudioRule],
        mut meter_budget: usize,
    ) -> RenderFramePacket {
        let mut meters = Vec::new();
        let mut meter_errors = Vec::new();
        let mut meter_budget_exhausted = false;
        let entities =
            self.sim
                .entities()
                .filter_map(|handle| {
                    let pose = self.sim.spatial_pose(handle)?;
                    self.map.bounds()?.index(pose.position.cell_floor())?;
                    let mut entity = render_entity(
                        handle,
                        pose,
                        self.sim.facing(handle).unwrap_or(0),
                        self.sim.owner(handle)?,
                        self.sim.template(handle)?.0,
                        self.sim.is_blueprint_pending(handle)?,
                    );
                    entity.health = self
                        .sim
                        .health(handle)
                        .map(|(current, maximum)| Gauge { current, maximum });
                    entity.teleport_seq = self.sim.teleport_seq(handle);
                    if !meter_budget_exhausted {
                        let result =
                            self.sim
                                .visit_entity_bindings(handle, &mut meter_budget, |value| {
                                    match value {
                                        Ok(value) => meters.push(EntityMeter {
                                            entity: Handle(handle.to_wire()),
                                            binding: value.binding.0,
                                            slot: value.slot.0,
                                            counter: value.counter.0,
                                            value: value.value,
                                            min: value.min,
                                            max: value.max,
                                        }),
                                        Err(error) => meter_errors.push(MeterError {
                                            entity: Handle(handle.to_wire()),
                                            binding: Some(error.binding.0),
                                        }),
                                    }
                                });
                        match result {
                            Err(engine_sim::UiObservationError::BudgetExceeded) => {
                                meter_budget_exhausted = true
                            }
                            Err(_) => meter_errors.push(MeterError {
                                entity: Handle(handle.to_wire()),
                                binding: None,
                            }),
                            Ok(()) => {}
                        }
                    }
                    Some(entity)
                })
                .collect();
        let mut transient_fx = self.presentation_frame();
        transient_fx.audio_triggers =
            engine_client::presentation::audio_triggers(&transient_fx.cues, audio);
        RenderFramePacket {
            frame: self.sim.frame(),
            entities,
            meters,
            meter_errors,
            meter_budget_exhausted,
            transient_fx,
        }
    }

    pub fn step(&mut self, order: Option<Order>) -> Result<(), Box<dyn Error>> {
        self.step_command(order.map(Order::command).transpose()?)
    }

    pub(crate) fn step_command(&mut self, command: Option<Command>) -> Result<(), Box<dyn Error>> {
        let commands = command.as_slice();
        if let Some(capture) = &mut self.capture {
            capture.step(&mut self.sim, commands)?;
        } else {
            self.sim.step(commands).map_err(|error| {
                io::Error::other(format!("frame {}: {error:?}", self.sim.frame()))
            })?;
        }
        Ok(())
    }

    pub fn state_hash(&self) -> u64 {
        self.sim.state_hash()
    }

    pub fn order_rejected(&self) -> bool {
        self.sim
            .movement_diagnostics()
            .iter()
            .any(|item| item.kind.is_order_rejection())
    }

    pub fn scenario_fingerprints(&self) -> (u64, u64) {
        (self.rules.fingerprint(), self.map.fingerprint())
    }

    pub fn setup_sizes(&self) -> (usize, usize) {
        (self.houses.len(), self.setup.len())
    }

    pub fn waypoints(&self) -> [(i32, i32); 3] {
        self.waypoints
    }

    pub fn progress(&self) -> DemoProgress {
        let mut progress = DemoProgress {
            live: 0,
            arrived: 0,
            cycled: 0,
        };
        for handle in self.sim.entities() {
            progress.live += 1;
            if let Some(movement) = self.sim.movement_status(handle) {
                progress.arrived += usize::from(movement.arrivals > 0);
                progress.cycled += usize::from(movement.cycles > 0);
            }
        }
        progress
    }

    pub fn scripted_order(&self, frame: usize) -> Option<Order> {
        if frame != 1 && frame != 2 {
            return None;
        }
        let entities = self.sim.entities().map(|e| Handle(e.to_wire())).collect();
        let [a, b, c] = self.waypoints;
        if frame == 1 {
            Some(Order::Move {
                entities,
                target: a,
                append: false,
            })
        } else {
            Some(Order::Patrol {
                entities,
                points: vec![b, c, a],
                append: true,
            })
        }
    }
}

#[cfg(test)]
mod spawn_tests {
    use super::*;
    use engine_map::TerrainCell;

    #[test]
    fn snapshot_propagates_absolute_pose_and_layer_mapping() {
        assert_eq!(render_layer(engine_sim::Layer::Ground), Layer::Ground);
        assert_eq!(render_layer(engine_sim::Layer::Air), Layer::Air);
        assert_eq!(
            render_layer(engine_sim::Layer::Subterranean),
            Layer::Subterranean
        );
        let map = StaticMap::from_cells(
            (0..12)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 3,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let session = DemoSession::from_map(map, 1).unwrap();
        let entity = session.snapshot().entities[0];
        let id = EntityId::from_wire(entity.handle.0).unwrap();
        let pose = session.sim.spatial_pose(id).unwrap();
        assert_eq!(
            (entity.x, entity.y, entity.z),
            (
                pose.position.x.to_bits(),
                pose.position.y.to_bits(),
                engine_math::terrain_level_z(3).to_bits()
            )
        );
        assert_eq!(entity.z, pose.z.to_bits());
        assert_eq!(entity.layer, render_layer(pose.layer));
        assert_eq!(entity.surface_id, pose.surface_id);

        let different_pose = engine_sim::SpatialPose {
            position: Position {
                x: SimFixed::from_bits(-123),
                y: SimFixed::from_bits(456),
            },
            z: SimFixed::from_bits(-789),
            layer: engine_sim::Layer::Air,
            surface_id: 42,
        };
        let converted = render_entity(id, different_pose, 17, HouseId(2), 3, true);
        assert_eq!((converted.x, converted.y, converted.z), (-123, 456, -789));
        assert_eq!((converted.layer, converted.surface_id), (Layer::Air, 42));
        assert_eq!((converted.facing, converted.house), (17, 2));
        assert_eq!(
            (converted.template_id, converted.blueprint_pending),
            (3, true)
        );
    }
    #[test]
    fn ini_alpha_reaches_geometry_before_and_after_blueprint_placement() {
        use engine_client::{
            Camera,
            geometry::{self, CacheStats, StaticGeometry},
            terrain::TerrainIndex,
        };
        let map = StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let mut session = DemoSession::from_map(map, 1).unwrap();
        let compiled = compile_ini("visual.ini", "[Entity:Unit]\nAppearance.Alpha=50%\n[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0)\nAbilities=Place\n[Entity:TintedPlan]\nBlueprint=yes\nFootprint=Offset(0,0)\nAppearance.Alpha=25%\nAbilities=Place\n[Ability:Place]\nTriggerMode=Active\nEffects=Eff_PlaceBlueprint(Self)\n").unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let plan = compiled.symbols.template("Plan").unwrap();
        let tinted = compiled.symbols.template("TintedPlan").unwrap();
        let ability = compiled.symbols.ability("Place").unwrap();
        session.rules = compiled.rules.clone();
        session.sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::clone(&session.map),
        )
        .unwrap();
        let spawn = |template, x| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
            },
        };
        session
            .sim
            .step(&[spawn(unit, 1), spawn(plan, 3), spawn(tinted, 5)])
            .unwrap();
        let ids: Vec<_> = [unit, plan, tinted]
            .into_iter()
            .map(|template| {
                session
                    .sim
                    .entities()
                    .find(|&id| session.sim.template(id) == Some(template))
                    .unwrap()
            })
            .collect();
        let visuals = session.visual_alpha();
        let terrain = session.terrain();
        let index = TerrainIndex::new(terrain);
        let cached = StaticGeometry::new(terrain, &CacheStats::default());
        let camera = Camera::fit(terrain, [800.0, 600.0]);
        let alpha = |session: &DemoSession, id: EntityId| {
            let mut frame = session.snapshot();
            frame.entities.retain(|e| e.handle == Handle(id.to_wire()));
            let result = geometry::build(
                &camera,
                &index,
                &cached,
                (&frame, &visuals),
                &BTreeSet::new(),
                None,
                &[],
            );
            assert_eq!(result.vertices.len(), 3);
            result.vertices[0].color[3]
        };
        assert_eq!(
            [
                alpha(&session, ids[0]),
                alpha(&session, ids[1]),
                alpha(&session, ids[2])
            ],
            [0.5, 0.5, 0.25]
        );
        session
            .sim
            .step(&[
                Command::RequestAbility {
                    house: HouseId(0),
                    caster: ids[1],
                    ability,
                },
                Command::RequestAbility {
                    house: HouseId(0),
                    caster: ids[2],
                    ability,
                },
            ])
            .unwrap();
        assert_eq!(
            [
                alpha(&session, ids[0]),
                alpha(&session, ids[1]),
                alpha(&session, ids[2])
            ],
            [0.5, 1.0, 0.25]
        );
    }

    #[test]
    fn snapshot_hides_off_map_attachments_until_they_return() {
        let map = StaticMap::from_cells(
            (0..12)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let mut session = DemoSession::from_map(map, 1).unwrap();
        let compiled = compile_ini("attached.ini", "[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n[Entity:Host]\nLocomotor=Track\n[Entity:Child]\nAttachment.Offset=Offset3(1,0,0)\nEvents=Mount\n[Filter:FindHost]\nRequireTags=Host\n[SearchArea:Area]\nRadius=5\nMaxTargets=1\nIndexTag=Host\nTargetFilter=FindHost\n[Event:Mount]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Area,Attach)\n[Effect:Attach]\nOp=Eff_AttachEntity(Self,Target)\n").unwrap();
        let host_type = compiled.symbols.template("Host").unwrap();
        let child_type = compiled.symbols.template("Child").unwrap();
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::clone(&session.map),
        )
        .unwrap();
        let spawn = |template, x| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((5_i64 << 32) + (1 << 31)),
            },
        };
        sim.step(&[spawn(host_type, 11), spawn(child_type, 8)])
            .unwrap();
        let host = sim
            .entities()
            .find(|&id| sim.template(id) == Some(host_type))
            .unwrap();
        let child = sim
            .entities()
            .find(|&id| sim.template(id) == Some(child_type))
            .unwrap();
        assert_eq!(sim.position(child).unwrap().cell_floor().x, 12);
        session.sim = sim;
        let frame = session.snapshot();
        assert_eq!(frame.entities.len(), 1);
        assert_eq!(frame.entities[0].handle, Handle(host.to_wire()));
        session
            .sim
            .step(&[Command::Move {
                house: HouseId(0),
                entities: vec![host],
                target: CellCoord { x: 10, y: 5 },
                append: false,
            }])
            .unwrap();
        let frame = session.snapshot();
        assert_eq!(frame.entities.len(), 2);
        assert!(
            frame
                .entities
                .iter()
                .any(|entity| entity.handle == Handle(child.to_wire()))
        );
    }

    #[test]
    fn scene_uses_houses_starts_and_typed_overlay() {
        let map = StaticMap::from_cells(vec![
            (
                CellCoord { x: 1, y: 2 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 3, y: 4 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
        ])
        .unwrap();
        let config=super::super::cncnet::parse("[Settings]\nScenario=map.ini\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n[SpawnLocations]\nMulti1=0\nMulti2=1\n[HouseTeams]\nMulti1=2\nMulti2=2\n", "").unwrap();
        let bytes = b"[Waypoints]\n0=2001\n1=4003\n[Locomotor:Ground]\nSpeed=0.25\n";
        let session = DemoSession::from_match(map.clone(), &config, bytes).unwrap();
        assert_eq!(session.setup_sizes(), (2, 2));
        assert_eq!(session.houses[0].alliance, session.houses[1].alliance);
        assert_ne!(
            session.rules.fingerprint(),
            compile_ini("demo.ini", DEMO_RULES)
                .unwrap()
                .rules
                .fingerprint()
        );
        let invalid = b"[Waypoints]\n0=2001\n1=4003\n[Locomotor:Ground]\nSpeed=bad\n";
        assert!(DemoSession::from_match(map.clone(), &config, invalid).is_err());
        assert!(DemoSession::from_match(map, &config, b"[Waypoints]\n0=2001\n").is_err());
    }

    #[test]
    fn declared_capacity_limits_explicit_and_automatic_starts() {
        let map = StaticMap::from_cells(vec![
            (
                CellCoord { x: 1, y: 2 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 3, y: 4 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 5, y: 6 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
        ])
        .unwrap();
        let base = "[Settings]\nScenario=map.ini\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n";
        let two = super::super::cncnet::parse(base, "").unwrap();
        let bytes = b"[Basic]\nMaxPlayer=2\n[Waypoints]\n0=2001\n1=4003\n20=6005\n21=99999999\n";
        let session = DemoSession::from_match(map.clone(), &two, bytes).unwrap();
        assert_eq!(session.setup_sizes(), (2, 2));
        let explicit =
            super::super::cncnet::parse(&(base.to_owned() + "[SpawnLocations]\nMulti1=20\n"), "")
                .unwrap();
        let error = DemoSession::from_match(map.clone(), &explicit, bytes)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("exceeds map player range"), "{error}");
        let missing = b"[Basic]\nMaxPlayer=2\n[Waypoints]\n0=2001\n20=4003\n21=6005\n";
        let error = DemoSession::from_match(map.clone(), &two, missing)
            .err()
            .unwrap()
            .to_string();
        assert!(
            error.contains("not enough playable starting waypoints"),
            "{error}"
        );
        let too_many = super::super::cncnet::parse(
            "[Settings]\nScenario=map.ini\nAIPlayers=2\n[HouseHandicaps]\nMulti2=1\nMulti3=1\n",
            "",
        )
        .unwrap();
        let error = DemoSession::from_match(map, &too_many, bytes)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("map allows 2 players"), "{error}");
    }
    #[test]
    fn automatic_assignment_reserves_later_explicit_starts_and_skips_blocked() {
        let map = StaticMap::from_cells(vec![
            (
                CellCoord { x: 1, y: 2 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 3, y: 4 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 5, y: 6 },
                TerrainCell {
                    height: 0,
                    blocked: true,
                    edges: 15,
                },
            ),
        ])
        .unwrap();
        let config=super::super::cncnet::parse("[Settings]\nScenario=map.ini\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n[SpawnLocations]\nMulti2=0\n","").unwrap();
        let bytes = b"[Basic]\nMaxPlayer=3\n[Waypoints]\n0=2001\n1=6005\n2=4003\n";
        let session = DemoSession::from_match(map.clone(), &config, bytes).unwrap();
        assert!(
            matches!(session.setup[0],Command::Spawn{house:HouseId(0),position,..} if position.cell_floor()==CellCoord{x:3,y:4})
        );
        assert!(
            matches!(session.setup[1],Command::Spawn{house:HouseId(1),position,..} if position.cell_floor()==CellCoord{x:1,y:2})
        );
        let bad = super::super::cncnet::parse(
            "[Settings]\nScenario=map.ini\n[SpawnLocations]\nMulti1=1\n",
            "",
        )
        .unwrap();
        let error = DemoSession::from_match(map, &bad, bytes)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("blocked"), "{error}");
    }

    #[test]
    fn declared_capacity_can_expose_the_last_of_32_start_slots() {
        let map = StaticMap::from_cells(vec![(
            CellCoord { x: 1, y: 2 },
            TerrainCell {
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap();
        let config = super::super::cncnet::parse(
            "[Settings]\nScenario=map.ini\n[SpawnLocations]\nMulti1=31\n",
            "",
        )
        .unwrap();
        let extended = b"[Basic]\nMaxPlayer=32\n[Waypoints]\n31=2001\n";
        assert_eq!(
            DemoSession::from_match(map.clone(), &config, extended)
                .unwrap()
                .setup_sizes(),
            (1, 1)
        );
        let undeclared = b"[Waypoints]\n31=2001\n";
        assert!(DemoSession::from_match(map, &config, undeclared).is_err());
    }
}
