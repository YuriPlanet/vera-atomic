// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Skirmish pack surface authority and damage isolation.
use std::{path::Path, sync::Arc};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Compilation, RuleSources, compile_layers};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, InitialScene, Position, Sim};

fn pack_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine-client/scenarios/skirmish-pack")
}

fn pack(layer: &str) -> Compilation {
    let path = pack_root().join("rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    let mut layers = sources.layers().collect::<Vec<_>>();
    layers.push(engine_schema::IniLayer {
        name: "contract.ini",
        text: layer,
    });
    compile_layers(&layers).unwrap()
}

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn center(at: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(at.x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(at.y) << 32) + (1_i64 << 31)),
    }
}

fn scenario() -> (Sim, engine_schema::Symbols) {
    with_layer("")
}
fn with_layer(layer: &str) -> (Sim, engine_schema::Symbols) {
    let compiled = pack(layer);
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..64)
                .flat_map(|y| {
                    (0..64).map(move |x| {
                        (
                            cell(x, y),
                            if x >= 20 && y >= 40 {
                                TerrainCell {
                                    land_type: 3,
                                    ..terrain
                                }
                            } else {
                                terrain
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap()
        .with_topology(
            (8..=14)
                .flat_map(|x| {
                    (9..=11).map(move |y| SurfaceCell {
                        node: SurfaceNode {
                            surface: SurfaceId(7),
                            cell: cell(x, y),
                        },
                        terrain: TerrainCell {
                            height: 4,
                            ..terrain
                        },
                    })
                })
                .collect(),
            vec![],
        )
        .unwrap(),
    );
    let sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 5,
                alliance: 1,
            },
        ],
        map,
        &InitialScene::default(),
        &[],
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn spawn(sim: &mut Sim, symbols: &engine_schema::Symbols, name: &str, at: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(0),
        position: center(at),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

use engine_map::{SurfaceCell, SurfaceId, SurfaceNode};
use engine_sim::{AbilityTarget, SurfaceTarget};
fn deck(sim: &mut Sim, symbols: &engine_schema::Symbols, name: &str, at: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::SpawnOnSurface {
        template: symbols.template(name).unwrap(),
        house: HouseId(0),
        position: center(at),
        surface_id: 7,
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

fn point(cell: CellCoord, surface: u16) -> AbilityTarget {
    AbilityTarget::Surface(SurfaceTarget {
        node: SurfaceNode {
            surface: SurfaceId(surface),
            cell,
        },
        position: center(cell),
    })
}
fn fire(sim: &mut Sim, unit: EntityId, target: AbilityTarget) {
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![unit],
        target,
    }])
    .unwrap();
}
#[test]
fn rhino_round_stays_on_the_struck_surface() {
    for upper in [true, false] {
        for entity in [false, true] {
            let (mut sim, syms) = scenario();
            let pos = cell(12, 10);
            let shooter = if upper {
                deck(&mut sim, &syms, "HTNK", cell(8, 10))
            } else {
                spawn(&mut sim, &syms, "HTNK", cell(8, 10))
            };
            let above = deck(&mut sim, &syms, "MTNK", pos);
            let below = spawn(&mut sim, &syms, "MTNK", pos);
            let (hit, safe) = if upper {
                (above, below)
            } else {
                (below, above)
            };
            fire(
                &mut sim,
                shooter,
                if entity {
                    AbilityTarget::Entity(hit)
                } else {
                    point(pos, if upper { 7 } else { 0 })
                },
            );
            for _ in 0..35 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(
                sim.health(hit),
                Some((210, 300)),
                "upper {upper}, entity {entity}"
            );
            assert_eq!(
                sim.health(safe),
                Some((300, 300)),
                "upper {upper}, entity {entity}"
            );
        }
    }
}
#[test]
fn rhino_normal_arrival_deals_damage_on_base_ground() {
    for by_entity in [false, true] {
        let (mut sim, syms) = scenario();
        let pos = cell(26, 10);
        let shooter = spawn(&mut sim, &syms, "HTNK", cell(22, 10));
        let victim = spawn(&mut sim, &syms, "MTNK", pos);
        fire(
            &mut sim,
            shooter,
            if by_entity {
                AbilityTarget::Entity(victim)
            } else {
                point(pos, 0)
            },
        );
        for _ in 0..35 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(victim), Some((210, 300)));
    }
}
#[test]
fn explicit_surface_requires_current_sight_before_order_replacement() {
    let (mut sim, syms) = scenario();
    let shooter = spawn(&mut sim, &syms, "HTNK", cell(1, 10));
    let pos = cell(12, 10);
    assert_eq!(
        sim.fog_at(HouseId(0), pos),
        Some(engine_sim::FogCell::Unexplored)
    );
    for id in [7, 0, 42] {
        fire(&mut sim, shooter, point(pos, id));
        assert_eq!(sim.weapon_diagnostics().len(), 1);
        sim.visit_render_entities(|v| {
            if v.entity == shooter {
                assert!(v.aim_target().is_none());
            }
        });
    }
}

fn move_to(id: EntityId, target: CellCoord) -> Command {
    Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target,
        append: false,
    }
}
fn ticks(sim: &mut Sim, count: usize) {
    for _ in 0..count {
        sim.step(&[]).unwrap();
    }
}

#[test]
fn lift_waits_for_departure_clearance_and_accounts_for_ahead_deck() {
    let (mut sim, symbols) = scenario();
    let id = spawn(&mut sim, &symbols, "SHAD", cell(5, 10));
    ticks(&mut sim, 80);
    let first = sim.spatial_pose(id).unwrap();
    sim.step(&[move_to(id, cell(17, 10))]).unwrap();
    ticks(&mut sim, 7);
    let climbing = sim.spatial_pose(id).unwrap();
    assert!(
        climbing.z > first.z && climbing.position == first.position,
        "{first:?} -> {climbing:?}"
    );
    let mut above = false;
    for _ in 0..240 {
        sim.step(&[]).unwrap();
        let pose = sim.spatial_pose(id).unwrap();
        if (8..=14).contains(&pose.position.cell_floor().x) {
            assert!(
                pose.z.to_bits() >= (4 * engine_math::TERRAIN_LEVEL_Q32),
                "{pose:?}"
            );
            above = true;
        }
    }
    assert!(above, "{:?}", sim.spatial_pose(id));
    assert_eq!(sim.position(id).unwrap().cell_floor(), cell(17, 10));
    assert_eq!(
        sim.spatial_pose(id).unwrap().layer,
        engine_sim::Layer::Ground
    );
}
#[test]
fn suspension_is_relative_to_the_leased_surface_and_restores_after_stopping() {
    let (mut sim, symbols) = scenario();
    let vehicle = deck(&mut sim, &symbols, "LCRF", cell(8, 10));
    let base = 4 * engine_math::TERRAIN_LEVEL_Q32;
    let desired = base + (120_i64 << 24);
    let start = sim.spatial_pose(vehicle).unwrap().z.to_bits();
    assert!((base..desired).contains(&start));
    ticks(&mut sim, 600);
    let pose = sim.spatial_pose(vehicle).unwrap();
    assert_eq!(pose.z.to_bits(), desired);
    assert_eq!(pose.surface_id, 7);
    sim.step(&[move_to(vehicle, cell(12, 10))]).unwrap();
    ticks(&mut sim, 180);
    let end = sim.spatial_pose(vehicle).unwrap();
    assert_eq!(end.z.to_bits(), desired);
    assert_eq!(end.position.cell_floor(), cell(12, 10));
    assert_eq!(end.surface_id, 7);
}

#[test]
fn timed_shift_locks_only_after_commit_and_default_return_is_untimed() {
    for (distance, delay) in [(2, 16), (9, 48)] {
        let (mut sim, symbols) = with_layer(
            "[Locomotor:Shift]\n@Preset=YRTimedDisplacement()\n[Entity:Probe]\nLocomotor=Shift\n",
        );
        let id = spawn(&mut sim, &symbols, "Probe", cell(20, 20));
        let first = cell(20 + distance, 20);
        sim.step(&[move_to(id, first)]).unwrap();
        for _ in 0..8 {
            if sim.position(id).unwrap().cell_floor() == first {
                break;
            }
            ticks(&mut sim, 1);
        }
        assert_eq!(sim.position(id).unwrap().cell_floor(), first);
        let next = cell(22, 21);
        sim.step(&[move_to(id, next)]).unwrap();
        ticks(&mut sim, delay - 2);
        assert_eq!(sim.position(id).unwrap().cell_floor(), first);
        ticks(&mut sim, 2);
        assert_eq!(sim.position(id).unwrap().cell_floor(), next);
    }
    let base = pack("");
    let shift = base
        .symbols
        .iter()
        .find(|s| s.kind == engine_schema::RuleKind::Locomotor && s.name == "Motion_ReturnShift")
        .unwrap();
    assert!(
        base.rules.locomotors[shift.id as usize]
            .response
            .recovery
            .is_none()
    );
}

#[test]
fn guided_air_hits_keep_altitude_and_leave_the_ground_occupant_alive() {
    for (name, round, x) in [
        ("AEGIS", "Medusa_Projectile", 20),
        ("FV", "HoverMissile_Projectile", 18),
    ] {
        let (mut sim, symbols) = scenario();
        let gun = spawn(&mut sim, &symbols, name, cell(x, 45));
        let tank = symbols.template("MTNK").unwrap();
        sim.step(&[Command::Spawn {
            house: HouseId(1),
            template: tank,
            position: center(cell(14, 45)),
        }])
        .unwrap();
        let under = sim
            .entities()
            .find(|&e| sim.template(e) == Some(tank))
            .unwrap();
        let before = sim.health(under).unwrap();
        let jet = symbols.template("JUMPJET").unwrap();
        sim.step(&[Command::Spawn {
            house: HouseId(1),
            template: jet,
            position: center(cell(14, 45)),
        }])
        .unwrap();
        let target = sim
            .entities()
            .find(|&e| sim.template(e) == Some(jet))
            .unwrap();
        let hp = sim.health(target).unwrap().0;
        fire(&mut sim, gun, AbilityTarget::Entity(target));
        let mut fired = false;
        for _ in 0..100 {
            fired |= sim
                .entities()
                .any(|e| sim.template(e) == symbols.template(round));
            if sim.health(target).is_none_or(|v| v.0 < hp) {
                break;
            }
            ticks(&mut sim, 1);
        }
        assert!(fired, "{name} never fired");
        assert!(sim.health(target).is_none_or(|v| v.0 < hp), "{name} missed");
        assert_eq!(sim.health(under), Some(before), "{name} hit through air");
    }
}

#[test]
fn fixed_wing_crosses_the_requested_approach_and_keeps_moving() {
    let (mut sim, symbols) = scenario();
    let plane = spawn(&mut sim, &symbols, "ORCA", cell(4, 16));
    let goal = cell(30, 16);
    sim.step(&[move_to(plane, goal)]).unwrap();
    let mut passed = false;
    let mut peak = 0;
    for _ in 0..360 {
        let pose = sim.spatial_pose(plane).unwrap();
        peak = peak.max(pose.z.to_bits());
        if pose.position.cell_floor() == goal {
            passed = true;
            break;
        }
        ticks(&mut sim, 1);
    }
    assert!(passed, "{:?}", sim.spatial_pose(plane));
    assert_eq!(peak, 1500_i64 << 24);
    let at = sim.position(plane);
    ticks(&mut sim, 10);
    assert_ne!(at, sim.position(plane));
}
