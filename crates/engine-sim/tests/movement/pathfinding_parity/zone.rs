// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! PR2 observations: wire orders and reference click resolution stay distinct.
#[path = "crowded_gates.rs"]
mod crowded_gates;
#[path = "zone_nonexclusive.rs"]
mod zone_nonexclusive;

use std::sync::Arc;

use engine_map::{StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Layer,
    ScopeTarget, Sim,
};

use super::fixture::{Move, coord, sections};
use super::{RULES, cell, fixture, run::execute};

const EXTRA_RULES: &str = include_str!("../../fixtures/pathfinding_parity/zone-rules.ini");

fn terrain(land_type: u8, blocked: bool) -> TerrainCell {
    TerrainCell {
        ramp: 0,
        land_type,
        height: 0,
        blocked,
        edges: 15,
    }
}

#[test]
fn unique_reference_click_has_one_nearest_shore_candidate() {
    let clicks = sections(include_str!(
        "../../fixtures/pathfinding_parity/reference-clicks.ini"
    ));
    let input = &clicks["ClickUnique"];
    assert_eq!(input["DefaultTerrain"], "Water");
    assert_eq!(input["Map"], "32,32");
    assert_eq!(input["ClearRectangle"], "0,12,13,12");
    assert_eq!(input["Actor"], "TANK,Americans,6,12");
    let requested = coord(input["Requested"]);
    let resolved: Vec<_> = input["Resolved"].split('|').map(coord).collect();
    let expected: Vec<_> = input["Final"].split('|').map(coord).collect();
    assert_eq!(resolved, vec![cell(13, 12); 4]);
    assert_eq!(expected, resolved);
    let frames: Vec<u64> = input["BinaryFrames"]
        .split(',')
        .map(|s| s.parse().unwrap())
        .collect();
    assert_eq!(frames, [1, 2, 3, 4]);

    // The reference click resolves before the wire Move. Feed that observed
    // resolved cell to Atomic; a raw blocked-water target is a different input.
    for (frame, final_cell) in frames.into_iter().zip(expected) {
        assert_ne!(requested, final_cell);
        let mut case = fixture("island-projection");
        case.map = StaticMap::from_cells(
            (0..32)
                .flat_map(|y| {
                    (0..32).map(move |x| {
                        (
                            cell(x, y),
                            terrain(if y == 12 && x < 14 { 0 } else { 3 }, false),
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        case.actors.truncate(1);
        case.actors[0].cell = cell(6, 12);
        case.obstacles.clear();
        case.retire.clear();
        case.moves = vec![Move {
            actor: 0,
            frame,
            target: final_cell,
        }];
        let result = execute(&case, RULES);
        assert!(
            result.rejections.is_empty(),
            "frame {frame}: {:?}",
            result.rejections
        );
        assert_eq!(result.accepted, 1);
        assert_eq!(
            result.actors[0].cells.last(),
            Some(&final_cell),
            "frame {frame}"
        );
        assert_eq!(result.actors[0].house, Some(HouseId(0)));

        // The raw reference click is one cell from shore, so Adjacent can
        // produce the same result without claiming the inputs are identical.
        case.moves[0].target = requested;
        let raw = execute(&case, RULES);
        assert_eq!(raw.actors[0].cells.last(), Some(&final_cell));

        // Further out there is no traversable neighbor. Adjacent must not
        // silently become a whole-map projection.
        case.moves[0].target = cell(23, 12);
        let distant = execute(&case, RULES);
        assert_eq!(distant.actors[0].cells.last(), Some(&cell(6, 12)));
    }
}

fn corridor(blocker: &str, blocker_house: HouseId) -> (Sim, EntityId, EntityId) {
    corridor_with_mover("Tank", blocker, blocker_house)
}

fn corridor_with_mover(
    mover: &str,
    blocker: &str,
    blocker_house: HouseId,
) -> (Sim, EntityId, EntityId) {
    let rules = if matches!(blocker, "Infantry" | "ZoneCrushableBarrier") {
        RULES.replace(
            "[Pathfinding]",
            "[Pathfinding]\nPassageRules=Rule(Tank,Crushable,Enemy,Any,Prospective(8))",
        )
    } else {
        RULES.to_owned()
    };
    let compiled = compile_ini("zone-regressions.ini", &format!("{rules}\n{EXTRA_RULES}")).unwrap();
    let map = StaticMap::from_cells(
        (0..3)
            .flat_map(|y| (0..14).map(move |x| (cell(x, y), terrain(0, y != 1))))
            .collect(),
    )
    .unwrap();
    let spawn = |name: &str, house, x| InitialEntitySpawn {
        surface_id: 0,
        cell: cell(x, 1),
        template: compiled.symbols.template(name).unwrap(),
        house,
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![
            spawn(mover, HouseId(0), 1),
            spawn(blocker, blocker_house, 6),
        ],
        ..InitialScene::default()
    };
    let houses = (0..2)
        .map(|id| HouseSetup {
            side: id,
            alliance: id,
        })
        .collect();
    let sim = Sim::try_start_on_map(compiled.rules, houses, Arc::new(map), &scene, &[]).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(ids.len(), 2);
    (sim, ids[0], ids[1])
}

fn move_to_end(sim: &mut Sim, mover: EntityId) {
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: cell(12, 1),
        append: false,
    }])
    .unwrap();
}

#[test]
fn removed_wall_and_multicell_building_reopen_the_same_order() {
    for blocker in ["Wall", "WideBlocker"] {
        let (mut sim, mover, object) = corridor(blocker, HouseId(1));
        move_to_end(&mut sim, mover);
        for _ in 0..160 {
            assert!(
                sim.position(mover).unwrap().cell_floor().x < 6,
                "{blocker}: crossed live obstacle"
            );
            assert!(sim.is_alive(object));
            sim.step(&[]).unwrap();
        }
        sim.step(&[Command::Despawn { entity: object }]).unwrap();
        assert!(!sim.is_alive(object));
        move_to_end(&mut sim, mover);
        let mut passed = [false; 2];
        for _ in 0..1200 {
            let current = sim.position(mover).unwrap().cell_floor();
            for (index, x) in [6, 7].into_iter().enumerate() {
                passed[index] |= current == cell(x, 1);
            }
            if current == cell(12, 1) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.position(mover).unwrap().cell_floor(),
            cell(12, 1),
            "{blocker}"
        );
        assert_eq!(
            passed,
            [true, true],
            "{blocker}: did not cross cleared cells"
        );
    }
}

#[test]
fn crushable_and_airborne_entities_do_not_seal_a_ground_corridor() {
    for (obstacle, house) in [("Infantry", HouseId(1)), ("ZoneAircraft", HouseId(0))] {
        let (mut sim, mover, object) = corridor(obstacle, house);
        if obstacle == "ZoneAircraft" {
            assert_eq!(sim.spatial_pose(object).unwrap().layer, Layer::Air);
        }
        move_to_end(&mut sim, mover);
        let mut crossed = false;
        for _ in 0..1200 {
            let position = sim.position(mover).unwrap().cell_floor();
            crossed |= position == cell(6, 1);
            if position == cell(12, 1) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(crossed, "{obstacle}: no entry into the occupied cell");
        assert_eq!(
            sim.position(mover).unwrap().cell_floor(),
            cell(12, 1),
            "{obstacle}"
        );
        assert_eq!(
            sim.is_alive(object),
            obstacle == "ZoneAircraft",
            "{obstacle}"
        );
    }
}

#[test]
fn structural_contact_requires_matching_mover_and_enemy_relation() {
    for (tank, house, can_crush) in [
        ("Tank", HouseId(1), true),
        ("Tank", HouseId(0), false),
        ("ZoneNoCrushTank", HouseId(1), false),
    ] {
        let (mut sim, mover, barrier) = corridor_with_mover(tank, "ZoneCrushableBarrier", house);
        move_to_end(&mut sim, mover);
        let mut rejected = sim.movement_work().zone_rejects;
        let mut crossed = false;
        for _ in 0..if can_crush { 1200 } else { 80 } {
            let current = sim.position(mover).unwrap().cell_floor();
            crossed |= current == cell(6, 1);
            if !can_crush {
                assert_eq!(current, cell(1, 1), "{tank}: approached sealed structure");
                assert_eq!(sim.health(barrier), Some((125, 125)));
            }
            if current == cell(12, 1) {
                break;
            }
            sim.step(&[]).unwrap();
            rejected += sim.movement_work().zone_rejects;
        }
        if can_crush {
            assert!(!sim.is_alive(barrier));
            assert!(crossed, "tank did not traverse the crushed structure");
            assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(12, 1));
        } else {
            assert!(sim.is_alive(barrier));
            assert!(!crossed);
            assert!(rejected > 0, "{tank}: no structural zone rejection");
            assert_eq!(sim.movement_status(mover).unwrap().arrivals, 0);
        }
    }
}

fn relocated_gate_trace() -> Vec<u64> {
    let compiled = compile_ini("zone-relocate.ini", &format!("{RULES}\n{EXTRA_RULES}")).unwrap();
    let ability = compiled.symbols.ability("ZoneMoveGate").unwrap();
    let spawn = |name: &str, x, y| InitialEntitySpawn {
        surface_id: 0,
        cell: cell(x, y),
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![
            spawn("ZoneRunner", 1, 1),
            spawn("ZoneRunner", 1, 3),
            spawn("ZoneGate", 6, 1),
            spawn("ZoneCaster", 0, 1),
        ],
        ..InitialScene::default()
    };
    let map = StaticMap::from_cells(
        (0..5)
            .flat_map(|y| (0..14).map(move |x| (cell(x, y), terrain(0, y != 1 && y != 3))))
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
        &scene,
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (old_runner, new_runner, gate, caster) = (ids[0], ids[1], ids[2], ids[3]);
    let mut hashes = vec![sim.state_hash()];
    let tick = |sim: &mut Sim, commands: &[Command], hashes: &mut Vec<u64>| {
        sim.step(commands).unwrap();
        hashes.push(sim.state_hash());
        sim.movement_work().zone_rejects
    };
    let order = |entity, y| Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: cell(12, y),
        append: false,
    };
    let mut rejected = tick(&mut sim, &[order(old_runner, 1)], &mut hashes);
    for _ in 0..40 {
        rejected += tick(&mut sim, &[], &mut hashes);
        assert_eq!(sim.position(old_runner).unwrap().cell_floor(), cell(1, 1));
    }
    assert!(
        rejected > 0,
        "the old gate must be rejected at the zone stage"
    );
    tick(
        &mut sim,
        &[Command::Stop {
            house: HouseId(0),
            entities: vec![old_runner],
        }],
        &mut hashes,
    );

    tick(
        &mut sim,
        &[Command::RequestAbility {
            house: HouseId(0),
            caster: caster.into(),
            ability,
        }],
        &mut hashes,
    );
    for target in [cell(6, 1), cell(6, 3)] {
        let pending = sim.cast_sessions(caster).into_iter().next().unwrap();
        let cast = pending.id;
        tick(
            &mut sim,
            &[Command::SelectAbilityTarget {
                stage: pending.stage,
                attempt: pending.attempt,
                house: HouseId(0),
                caster: caster.into(),
                cast,
                target: AbilityTarget::Cell(target),
            }],
            &mut hashes,
        );
    }
    assert_eq!(sim.position(gate).unwrap().cell_floor(), cell(6, 3));

    let mut rejected = tick(&mut sim, &[order(new_runner, 3)], &mut hashes);
    for _ in 0..40 {
        rejected += tick(&mut sim, &[], &mut hashes);
        assert_eq!(sim.position(new_runner).unwrap().cell_floor(), cell(1, 3));
    }
    assert!(
        rejected > 0,
        "the relocated gate must be rejected at the zone stage"
    );
    tick(
        &mut sim,
        &[Command::Stop {
            house: HouseId(0),
            entities: vec![new_runner],
        }],
        &mut hashes,
    );
    tick(&mut sim, &[order(old_runner, 1)], &mut hashes);
    let mut crossed = false;
    for _ in 0..150 {
        let current = sim.position(old_runner).unwrap().cell_floor();
        crossed |= current == cell(6, 1);
        if current == cell(12, 1) {
            break;
        }
        tick(&mut sim, &[], &mut hashes);
    }
    assert!(crossed, "the old gate cell never opened");
    assert_eq!(sim.position(old_runner).unwrap().cell_floor(), cell(12, 1));
    assert_eq!(sim.position(gate).unwrap().cell_floor(), cell(6, 3));
    hashes
}

#[test]
fn moving_a_stationary_gate_opens_its_old_zone_and_seals_its_new_zone() {
    assert_eq!(relocated_gate_trace(), relocated_gate_trace());
}

#[test]
fn multicell_structure_stays_a_seal_with_a_ground_locomotor_override() {
    let compiled = compile_ini("zone-override.ini", &format!("{RULES}\n{EXTRA_RULES}")).unwrap();
    let counter = compiled.symbols.counter("ZoneOverrideSwitch").unwrap();
    let status = engine_schema::StatusId(
        compiled
            .symbols
            .iter()
            .find(|entry| {
                entry.kind == engine_schema::RuleKind::Status && entry.name == "ZoneGroundOverride"
            })
            .unwrap()
            .id,
    );
    let (mut sim, mover, building) = corridor("WideOverride", HouseId(1));
    let toggle = |delta| Command::AddCounter {
        target: ScopeTarget::Entity(building),
        counter,
        delta,
    };
    let order = || Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: cell(12, 1),
        append: false,
    };
    sim.step(&[toggle(1), order()]).unwrap();
    assert!(sim.active_statuses(building).any(|id| id == status));
    let mut rejects = sim.movement_work().zone_rejects;
    for _ in 0..40 {
        assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(1, 1));
        sim.step(&[]).unwrap();
        rejects += sim.movement_work().zone_rejects;
    }
    assert!(
        rejects > 0,
        "the active override hid a multi-cell structure from zones"
    );
    sim.step(&[toggle(-1), order()]).unwrap();
    assert!(!sim.active_statuses(building).any(|id| id == status));
    let mut rejects = sim.movement_work().zone_rejects;
    for _ in 0..40 {
        assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(1, 1));
        sim.step(&[]).unwrap();
        rejects += sim.movement_work().zone_rejects;
    }
    assert!(
        rejects > 0,
        "removing the override must leave the building sealed"
    );
    sim.step(&[Command::Despawn { entity: building }]).unwrap();
    sim.step(&[order()]).unwrap();
    let mut crossed = [false; 2];
    for _ in 0..1200 {
        let current = sim.position(mover).unwrap().cell_floor();
        for (index, x) in [6, 7].into_iter().enumerate() {
            crossed[index] |= current == cell(x, 1);
        }
        if current == cell(12, 1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(crossed, [true, true]);
    assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(12, 1));
}

#[test]
fn blocked_near_gate_falls_back_to_the_far_gate_within_the_shared_budget() {
    let compiled = compile_ini("zone-two-gates.ini", &format!("{RULES}\n{EXTRA_RULES}")).unwrap();
    let spawn = |name: &str, x, y| InitialEntitySpawn {
        surface_id: 0,
        cell: cell(x, y),
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        facing: 0,
        health_override: None,
    };
    let mut scene = InitialScene::default();
    scene.spawns.push(spawn("ZoneRunner", 5, 8));
    scene.spawns.push(spawn("ZoneIdleAlly", 24, 8));
    for y in 0..32 {
        if y != 8 && y != 28 {
            scene.spawns.push(spawn("Wall", 24, y));
        }
    }
    let map = StaticMap::from_cells(
        (0..32)
            .flat_map(|y| (0..48).map(move |x| (cell(x, y), terrain(0, false))))
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
        &scene,
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (mover, ally) = (ids[0], ids[1]);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: cell(42, 8),
        append: false,
    }])
    .unwrap();
    let mut fallbacks = sim.movement_work().corridor_fallbacks;
    let mut crossed_far_gate = false;
    for _ in 0..1600 {
        let work = sim.movement_work();
        assert!(
            work.corridor_checks + work.search_pops + work.path_cost_checks + work.straight_checks
                <= 100_000,
            "one request exceeded its shared search budget: {work:?}"
        );
        assert_eq!(sim.position(ally).unwrap().cell_floor(), cell(24, 8));
        assert_eq!(sim.health(ally), Some((125, 125)));
        let current = sim.position(mover).unwrap().cell_floor();
        crossed_far_gate |= current == cell(24, 28);
        if current == cell(42, 8) {
            break;
        }
        sim.step(&[]).unwrap();
        fallbacks += sim.movement_work().corridor_fallbacks;
    }
    assert!(fallbacks > 0, "the restricted corridor never fell back");
    assert!(crossed_far_gate, "the alternate gate was not crossed");
    assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(42, 8));
}

#[test]
fn sparse_island_projection_scans_once_and_stably_stops_at_the_reachable_cell() {
    let rules = RULES.replace("[Pathfinding]", "[Pathfinding]\nUnreachableGoal=Project");
    let compiled =
        compile_ini("zone-sparse-island.ini", &format!("{rules}\n{EXTRA_RULES}")).unwrap();
    let spawn = |name: &str, x, y| InitialEntitySpawn {
        surface_id: 0,
        cell: cell(x, y),
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn("ZoneRunner", 0, 0), spawn("Wall", 2, 0)],
        ..InitialScene::default()
    };
    let map = StaticMap::from_cells(vec![
        (cell(0, 0), terrain(0, false)),
        (cell(1, 0), terrain(0, false)),
        (cell(2, 0), terrain(0, false)),
        (cell(80, 80), terrain(0, false)),
        (cell(511, 511), terrain(0, true)),
    ])
    .unwrap();
    assert_eq!(map.bounds().unwrap().len(), 512 * 512);
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
        &scene,
        &[],
    )
    .unwrap();
    let mover = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: cell(80, 80),
        append: false,
    }])
    .unwrap();
    let mut checks = sim.movement_work().projection_checks;
    for _ in 0..80 {
        assert!(
            sim.movement_diagnostics()
                .iter()
                .all(|item| item.kind != engine_sim::MovementDiagnosticKind::SearchBudget)
        );
        sim.step(&[]).unwrap();
        checks += sim.movement_work().projection_checks;
    }
    assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(1, 0));
    assert!(
        (1..=65_536).contains(&checks),
        "projection scanned repeatedly: {checks}"
    );
}

#[test]
fn a_resumed_coarse_query_does_not_starve_a_short_order_during_topology_churn() {
    let compiled = compile_ini("zone-fairness.ini", &format!("{RULES}\n{EXTRA_RULES}")).unwrap();
    let wall_type = compiled.symbols.template("Wall").unwrap();
    let spawn = |name: &str, x, y| InitialEntitySpawn {
        surface_id: 0,
        cell: cell(x, y),
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![
            spawn("ZoneRunner", 0, 0),
            spawn("ZoneRunner", 10, 10),
            spawn("Wall", 11, 10),
            spawn("Wall", 256, 256),
        ],
        ..InitialScene::default()
    };
    let map = StaticMap::from_cells(
        (0..512)
            .flat_map(|y| (0..512).map(move |x| (cell(x, y), terrain(0, false))))
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
        &scene,
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (owner, short) = (ids[0], ids[1]);
    let mut changing_wall = Some(ids[3]);
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![owner],
            target: cell(500, 500),
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![short],
            target: cell(12, 10),
            append: false,
        },
    ])
    .unwrap();
    let mut deferred = sim.movement_work().corridor_deferred;
    let short_start = sim.position(short).unwrap();
    let mut short_moved_early = false;
    let owner_start = sim.position(owner).unwrap();
    let mut owner_progress_or_budget = false;
    for frame in 2..=20 {
        let commands = if let Some(entity) = changing_wall.take() {
            vec![Command::Despawn { entity }]
        } else {
            vec![Command::Spawn {
                template: wall_type,
                house: HouseId(0),
                position: engine_sim::Position {
                    x: SimFixed::from_bits((256_i64 << 32) + (1_i64 << 31)),
                    y: SimFixed::from_bits((256_i64 << 32) + (1_i64 << 31)),
                },
            }]
        };
        sim.step(&commands).unwrap();
        if frame % 2 == 1 {
            changing_wall = sim.entities().find(|&id| {
                sim.position(id)
                    .is_some_and(|p| p.cell_floor() == cell(256, 256))
            });
            assert!(changing_wall.is_some());
        }
        deferred += sim.movement_work().corridor_deferred;
        if frame < 9 && sim.position(short) != Some(short_start) {
            short_moved_early = true;
        }
        owner_progress_or_budget |= sim.position(owner) != Some(owner_start)
            || sim.movement_diagnostics().iter().any(|item| {
                item.entity == Some(owner)
                    && item.kind == engine_sim::MovementDiagnosticKind::SearchBudget
            });
    }
    assert!(
        deferred > 0,
        "long coarse query did not exercise continuation"
    );
    assert!(
        short_moved_early,
        "short order waited for the owner to expire"
    );
    assert!(
        owner_progress_or_budget,
        "the invalidated owner did not advance or report its budget"
    );
    assert!(sim.movement_status(short).unwrap().arrivals > 0);
}
