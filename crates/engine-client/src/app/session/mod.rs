// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Demo scene construction, scripted orders and movement progress reporting.
use std::collections::{BTreeSet, VecDeque};
use std::error::Error;
use std::io;
use std::path::Path;
use std::sync::Arc;

use crate::session::SessionHost;
use engine_map::{CellCoord, StaticMap};
use engine_math::SimFixed;
use engine_net::{MAX_RECORDING_FRAMES, Replay};
use engine_render_proto::Handle;
#[cfg(test)]
use engine_schema::compile_ini;
use engine_schema::{IniLayer, compile_layers};
use engine_sim::{Command, HouseId, HouseSetup, MAX_ENTITIES, Position};

pub const BASE_RULES: &str = include_str!("demo.ini");
const NEIGHBORS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

mod commands;
mod map;
mod pack;
mod replay;
mod retail_scene;
pub(crate) use retail_scene::RetailPlan;
mod scenario;
pub use commands::Order;
use map::{center_coordinate, layout};
pub use scenario::{RuleLayerFile, compile_demo_rules};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DemoProgress {
    pub live: usize,
    pub arrived: usize,
    pub cycled: usize,
}

pub struct ScenarioSession {
    pub(crate) host: SessionHost,
    waypoints: [(i32, i32); 3],
    #[cfg(feature = "window")]
    retail_plan: Option<Arc<RetailPlan>>,
}

impl ScenarioSession {
    #[cfg(feature = "window")]
    pub(crate) fn retail_plan(&self) -> Option<Arc<RetailPlan>> {
        self.retail_plan.clone()
    }

    pub fn step(&mut self, order: Option<Order>) -> Result<(), Box<dyn Error>> {
        self.host
            .step(order.map(Order::command).transpose()?.as_slice())
    }

    pub fn order_rejected(&self) -> bool {
        self.host
            .sim()
            .movement_diagnostics()
            .iter()
            .any(|item| item.kind.is_order_rejection())
    }

    pub fn waypoints(&self) -> [(i32, i32); 3] {
        self.waypoints
    }

    pub fn progress(&self) -> DemoProgress {
        let sim = self.host.sim();
        let mut progress = DemoProgress {
            live: 0,
            arrived: 0,
            cycled: 0,
        };
        for handle in sim.entities() {
            progress.live += 1;
            if let Some(movement) = sim.movement_status(handle) {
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
        let entities = self
            .host
            .sim()
            .entities()
            .map(|e| Handle(e.to_wire()))
            .collect();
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
    use engine_render_proto::Layer;
    use engine_sim::EntityId;

    #[test]
    fn snapshot_propagates_absolute_pose_and_layer_mapping() {
        let map = StaticMap::from_cells(
            (0..12)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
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
        let session = ScenarioSession::from_map(map, 1).unwrap();
        let entity = session.host.snapshot().entities[0];
        let id = EntityId::from_wire(entity.handle.0).unwrap();
        let pose = session.host.sim().spatial_pose(id).unwrap();
        assert_eq!(
            (entity.x, entity.y, entity.z),
            (
                pose.position.x.to_bits(),
                pose.position.y.to_bits(),
                engine_math::terrain_level_z(3).to_bits()
            )
        );
        assert_eq!(entity.z, pose.z.to_bits());
        assert_eq!(entity.layer, Layer::Ground);
        assert_eq!(entity.surface_id, pose.surface_id);
    }
    #[test]
    fn ini_alpha_reaches_geometry_before_and_after_blueprint_placement() {
        use crate::{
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
                                ramp: 0,
                                land_type: 0,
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
        let compiled = compile_ini("visual.ini", "[Entity:Unit]\n[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0)\nAbilities=Place\n[Entity:TintedPlan]\nBlueprint=yes\nFootprint=Offset(0,0)\nAbilities=Place\n[Ability:Place]\nTriggerMode=Active\nEffects=Eff_PlaceBlueprint(Self)\n").unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let plan = compiled.symbols.template("Plan").unwrap();
        let tinted = compiled.symbols.template("TintedPlan").unwrap();
        let ability = compiled.symbols.ability("Place").unwrap();
        let spawn = |template, x| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
            },
        };
        let mut session = SessionHost::new(
            map,
            compiled,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            vec![spawn(unit, 1), spawn(plan, 3), spawn(tinted, 5)],
        )
        .unwrap();
        let ids: Vec<_> = [unit, plan, tinted]
            .into_iter()
            .map(|template| {
                session
                    .sim()
                    .entities()
                    .find(|&id| session.sim().template(id) == Some(template))
                    .unwrap()
            })
            .collect();
        let visuals = crate::visuals::VisualConfig::compile("visuals.ini", "[Visual:Unit]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nAlpha=50%\n[Visual:TintedPlan]\nKind=SHP\nImage=plan.shp\nPalette=unit.pal\nAlpha=25%\n", session.rules(), session.symbols()).unwrap().marker_alphas();
        let terrain = session.terrain();
        let index = TerrainIndex::new(terrain);
        let cached = StaticGeometry::new(terrain, &CacheStats::default());
        let camera = Camera::fit(terrain, [800.0, 600.0]);
        let alpha = |session: &SessionHost, id: EntityId| {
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
            .step(&[
                Command::RequestAbility {
                    house: HouseId(0),
                    caster: ids[1].into(),
                    ability,
                },
                Command::RequestAbility {
                    house: HouseId(0),
                    caster: ids[2].into(),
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
                                ramp: 0,
                                land_type: 0,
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
        let compiled = compile_ini("attached.ini", "[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1.5625\n[Entity:Host]\nLocomotor=Track\n[Entity:Child]\nAttachment.Offset=Offset3(1,0,0)\nEvents=Mount\n[Filter:FindHost]\nRequireTags=Host\n[SearchArea:Area]\nRadius=5\nMaxTargets=1\nIndexTag=Host\nTargetFilter=FindHost\n[Event:Mount]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Area,Attach)\n[Effect:Attach]\nOp=Eff_AttachEntity(Self,Target)\n").unwrap();
        let host_type = compiled.symbols.template("Host").unwrap();
        let child_type = compiled.symbols.template("Child").unwrap();
        let spawn = |template, x| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((5_i64 << 32) + (1 << 31)),
            },
        };
        let mut session = SessionHost::new(
            map,
            compiled,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            vec![spawn(host_type, 11), spawn(child_type, 8)],
        )
        .unwrap();
        let sim = session.sim();
        let host = sim
            .entities()
            .find(|&id| sim.template(id) == Some(host_type))
            .unwrap();
        let child = sim
            .entities()
            .find(|&id| sim.template(id) == Some(child_type))
            .unwrap();
        assert_eq!(sim.position(child).unwrap().cell_floor().x, 12);
        let frame = session.snapshot();
        assert_eq!(frame.entities.len(), 1);
        assert_eq!(frame.entities[0].handle, Handle(host.to_wire()));
        session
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
                    ramp: 0,
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 3, y: 4 },
                TerrainCell {
                    ramp: 0,
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
        ])
        .unwrap();
        let config=crate::app::cncnet::parse("[Settings]\nScenario=map.ini\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n[SpawnLocations]\nMulti1=0\nMulti2=1\n[HouseTeams]\nMulti1=2\nMulti2=2\n", "").unwrap();
        let bytes = b"[Waypoints]\n0=2001\n1=4003\n[Locomotor:Ground]\nSpeedPerTick=0.390625\n";
        let session = ScenarioSession::from_match(map.clone(), &config, bytes).unwrap();
        assert_eq!(
            (
                session.host.houses().len(),
                session.host.setup_commands().len()
            ),
            (2, 2)
        );
        assert_eq!(
            session.host.houses()[0].alliance,
            session.host.houses()[1].alliance
        );
        assert_ne!(
            session.host.rules().fingerprint(),
            compile_ini("demo.ini", BASE_RULES)
                .unwrap()
                .rules
                .fingerprint()
        );
        let invalid = b"[Waypoints]\n0=2001\n1=4003\n[Locomotor:Ground]\nSpeedPerTick=bad\n";
        assert!(ScenarioSession::from_match(map.clone(), &config, invalid).is_err());
        assert!(ScenarioSession::from_match(map, &config, b"[Waypoints]\n0=2001\n").is_err());
    }

    #[test]
    fn declared_capacity_limits_explicit_and_automatic_starts() {
        let map = StaticMap::from_cells(vec![
            (
                CellCoord { x: 1, y: 2 },
                TerrainCell {
                    ramp: 0,
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 3, y: 4 },
                TerrainCell {
                    ramp: 0,
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 5, y: 6 },
                TerrainCell {
                    ramp: 0,
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
        ])
        .unwrap();
        let base = "[Settings]\nScenario=map.ini\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n";
        let two = crate::app::cncnet::parse(base, "").unwrap();
        let bytes = b"[Basic]\nMaxPlayer=2\n[Waypoints]\n0=2001\n1=4003\n20=6005\n21=99999999\n";
        let session = ScenarioSession::from_match(map.clone(), &two, bytes).unwrap();
        assert_eq!(
            (
                session.host.houses().len(),
                session.host.setup_commands().len()
            ),
            (2, 2)
        );
        let explicit =
            crate::app::cncnet::parse(&(base.to_owned() + "[SpawnLocations]\nMulti1=20\n"), "")
                .unwrap();
        let error = ScenarioSession::from_match(map.clone(), &explicit, bytes)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("exceeds map player range"), "{error}");
        let missing = b"[Basic]\nMaxPlayer=2\n[Waypoints]\n0=2001\n20=4003\n21=6005\n";
        let error = ScenarioSession::from_match(map.clone(), &two, missing)
            .err()
            .unwrap()
            .to_string();
        assert!(
            error.contains("not enough playable starting waypoints"),
            "{error}"
        );
        let too_many = crate::app::cncnet::parse(
            "[Settings]\nScenario=map.ini\nAIPlayers=2\n[HouseHandicaps]\nMulti2=1\nMulti3=1\n",
            "",
        )
        .unwrap();
        let error = ScenarioSession::from_match(map, &too_many, bytes)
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
                    ramp: 0,
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 3, y: 4 },
                TerrainCell {
                    ramp: 0,
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 5, y: 6 },
                TerrainCell {
                    ramp: 0,
                    land_type: 0,
                    height: 0,
                    blocked: true,
                    edges: 15,
                },
            ),
        ])
        .unwrap();
        let config=crate::app::cncnet::parse("[Settings]\nScenario=map.ini\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n[SpawnLocations]\nMulti2=0\n","").unwrap();
        let bytes = b"[Basic]\nMaxPlayer=3\n[Waypoints]\n0=2001\n1=6005\n2=4003\n";
        let session = ScenarioSession::from_match(map.clone(), &config, bytes).unwrap();
        assert!(
            matches!(session.host.setup_commands()[0],Command::Spawn{house:HouseId(0),position,..} if position.cell_floor()==CellCoord{x:3,y:4})
        );
        assert!(
            matches!(session.host.setup_commands()[1],Command::Spawn{house:HouseId(1),position,..} if position.cell_floor()==CellCoord{x:1,y:2})
        );
        let bad = crate::app::cncnet::parse(
            "[Settings]\nScenario=map.ini\n[SpawnLocations]\nMulti1=1\n",
            "",
        )
        .unwrap();
        let error = ScenarioSession::from_match(map, &bad, bytes)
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
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap();
        let config = crate::app::cncnet::parse(
            "[Settings]\nScenario=map.ini\n[SpawnLocations]\nMulti1=31\n",
            "",
        )
        .unwrap();
        let extended = b"[Basic]\nMaxPlayer=32\n[Waypoints]\n31=2001\n";
        let extended_session = ScenarioSession::from_match(map.clone(), &config, extended).unwrap();
        assert_eq!(
            (
                extended_session.host.houses().len(),
                extended_session.host.setup_commands().len()
            ),
            (1, 1)
        );
        let undeclared = b"[Waypoints]\n31=2001\n";
        assert!(ScenarioSession::from_match(map, &config, undeclared).is_err());
    }
}
