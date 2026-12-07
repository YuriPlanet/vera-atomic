// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

const RULES: &str = "[Tag:Permit]\n[Pathfinding]\nOutsidePlayableTag=Permit\nUnreachableGoal=Stop\n\
[Counter:PermitSwitch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Event:RemovePermit]\nEvent=OnCounterChanged(PermitSwitch)\nCondition=Cond_CounterGT(Self,PermitSwitch,0)\nEffect=Eff_SetTag(Self,Permit,false)\n\
[Event:RestorePermit]\nEvent=OnCounterChanged(PermitSwitch)\nCondition=Cond_CounterLT(Self,PermitSwitch,1)\nEffect=Eff_SetTag(Self,Permit,true)\n\
[Locomotor:Drive]\nMode=GroundTrack\nSpeed=0.25\n\
[Entity:Scout]\nLocomotor=Drive\nTags=Permit\nComponents=Transform,CommandQueue,Counters\nCounters=PermitSwitch\nEvents=RemovePermit,RestorePermit\n\
[Entity:Unit]\nLocomotor=Drive\n";

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn position(c: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(c.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(c.y) << 32) + (1 << 31)),
    }
}
fn terrain(blocked: bool) -> TerrainCell {
    TerrainCell {
        height: 0,
        blocked,
        edges: 15,
        land_type: 0,
    }
}
fn setup(kind: &str, map: StaticMap) -> (Sim, EntityId, engine_schema::CounterId) {
    setup_with_rules(kind, map, RULES)
}
fn setup_with_rules(
    kind: &str,
    map: StaticMap,
    rules: &str,
) -> (Sim, EntityId, engine_schema::CounterId) {
    let compiled = compile_ini("outside.ini", rules).unwrap();
    let template = compiled.symbols.template(kind).unwrap();
    let counter = compiled.symbols.counter("PermitSwitch").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: position(cell(0, 0)),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    (sim, id, counter)
}

#[test]
fn adjacent_goal_skips_unpermitted_outside_neighbor() {
    let map = StaticMap::from_cells_with_playability(
        (0..2)
            .flat_map(|y| {
                (0..3).map(move |x| (cell(x, y), terrain(x == 2 && y == 0), !(x == 1 && y == 0)))
            })
            .collect(),
    )
    .unwrap();
    let rules = RULES.replace(
        "UnreachableGoal=Stop",
        "UnreachableGoal=Stop\nBlockedGoal=Adjacent",
    );
    let (mut sim, id, _) = setup_with_rules("Unit", map, &rules);
    move_to(&mut sim, id, cell(2, 0));
    run(&mut sim, id, 150);
    assert_eq!(
        sim.position(id).unwrap().cell_floor(),
        cell(1, 1),
        "{:?}",
        sim.movement_diagnostics()
    );
}

#[test]
fn projected_goal_skips_outside_and_finds_reachable_interior() {
    let map = StaticMap::from_cells_with_playability(
        (0..2)
            .flat_map(|y| {
                (0..4).map(move |x| {
                    (
                        cell(x, y),
                        terrain((x == 3 && y == 1) || (x == 1 && y == 0)),
                        !(x == 2 && y == 0),
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let rules = RULES.replace(
        "UnreachableGoal=Stop",
        "UnreachableGoal=Project\nCornerMode=Strict",
    );
    let (mut sim, id, _) = setup_with_rules("Unit", map, &rules);
    move_to(&mut sim, id, cell(3, 0));
    run(&mut sim, id, 150);
    assert_eq!(
        sim.position(id).unwrap().cell_floor(),
        cell(2, 1),
        "{:?}",
        sim.movement_diagnostics()
    );
}
fn move_to(sim: &mut Sim, id: EntityId, target: CellCoord) {
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target,
        append: false,
    }])
    .unwrap();
}
fn run(sim: &mut Sim, id: EntityId, frames: usize) -> Vec<CellCoord> {
    let mut result = Vec::new();
    for _ in 0..frames {
        sim.step(&[]).unwrap();
        result.push(sim.position(id).unwrap().cell_floor());
    }
    result
}
fn map() -> StaticMap {
    StaticMap::from_cells_with_playability(
        (0..2)
            .flat_map(|y| (0..5).map(move |x| (cell(x, y), terrain(x == 2 && y == 0), y == 0)))
            .collect(),
    )
    .unwrap()
}

#[test]
fn permitted_unit_uses_outside_route_unmarked_unit_cannot() {
    for (kind, allowed) in [("Scout", true), ("Unit", false)] {
        let (mut sim, id, _) = setup(kind, map());
        move_to(&mut sim, id, cell(4, 0));
        let seen = run(&mut sim, id, 100);
        assert_eq!(seen.contains(&cell(4, 0)), allowed, "{kind}: {seen:?}");
        if !allowed {
            assert!(seen.iter().all(|c| c.y == 0));
        }
    }
}

#[test]
fn revoked_permission_can_return_inside_and_restored_permission_can_leave_again() {
    let map = StaticMap::from_cells_with_playability(
        (0..2)
            .flat_map(|y| (0..3).map(move |x| (cell(x, y), terrain(false), y == 0)))
            .collect(),
    )
    .unwrap();
    let (mut sim, id, counter) = setup("Scout", map);
    move_to(&mut sim, id, cell(1, 1));
    assert!(run(&mut sim, id, 40).contains(&cell(1, 1)));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter,
        delta: 1,
    }])
    .unwrap();
    move_to(&mut sim, id, cell(1, 0));
    assert!(
        run(&mut sim, id, 40).contains(&cell(1, 0)),
        "must leave the current outside cell"
    );
    move_to(&mut sim, id, cell(2, 1));
    assert!(run(&mut sim, id, 30).iter().all(|c| c.y == 0));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter,
        delta: -1,
    }])
    .unwrap();
    move_to(&mut sim, id, cell(2, 1));
    assert!(run(&mut sim, id, 40).contains(&cell(2, 1)));
}

#[test]
fn missing_cell_remains_forbidden_even_with_permission() {
    let map = StaticMap::from_cells_with_playability(vec![
        (cell(0, 0), terrain(false), true),
        (cell(2, 0), terrain(false), false),
    ])
    .unwrap();
    let (mut sim, id, _) = setup("Scout", map);
    move_to(&mut sim, id, cell(2, 0));
    assert!(run(&mut sim, id, 50).iter().all(|c| *c == cell(0, 0)));
}

#[test]
fn revocation_before_crossing_does_not_enter_reserved_outside_cell() {
    let map = StaticMap::from_cells_with_playability(
        (0..2)
            .map(|y| (cell(0, y), terrain(false), y == 0))
            .collect(),
    )
    .unwrap();
    let (mut sim, id, counter) = setup("Scout", map);
    move_to(&mut sim, id, cell(0, 1));
    let center = 1_i64 << 31;
    for _ in 0..10 {
        if sim.position(id).unwrap().y.to_bits() > center {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let y = sim.position(id).unwrap().y.to_bits();
    assert!(
        y > center && y < (1_i64 << 32),
        "unit must be in flight before revocation: {y}"
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter,
        delta: 1,
    }])
    .unwrap();
    assert!(run(&mut sim, id, 40).iter().all(|c| *c == cell(0, 0)));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter,
        delta: -1,
    }])
    .unwrap();
    move_to(&mut sim, id, cell(0, 1));
    assert!(run(&mut sim, id, 40).contains(&cell(0, 1)));
}

#[test]
fn all_playable_classification_preserves_default_raw_hashes() {
    let cells: Vec<_> = (0..2)
        .flat_map(|y| (0..5).map(move |x| (cell(x, y), terrain(false))))
        .collect();
    let plain = StaticMap::from_cells(cells.clone()).unwrap();
    let classified = StaticMap::from_cells_with_playability(
        cells.into_iter().map(|(p, t)| (p, t, true)).collect(),
    )
    .unwrap();
    let (mut a, id, _) = setup("Unit", plain);
    let (mut b, id2, _) = setup("Unit", classified);
    assert_eq!(id, id2);
    assert_eq!(a.state_hash(), b.state_hash());
    move_to(&mut a, id, cell(4, 0));
    move_to(&mut b, id, cell(4, 0));
    for _ in 0..40 {
        assert_eq!(a.state_hash(), b.state_hash());
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
    }
}

#[test]
fn all_playable_long_obstructed_route_matches_ordinary_map_each_frame() {
    let cells: Vec<_> = (0..5)
        .flat_map(|y| (0..40).map(move |x| (cell(x, y), terrain(x == 20 && y <= 2))))
        .collect();
    let plain = StaticMap::from_cells(cells.clone()).unwrap();
    let classified = StaticMap::from_cells_with_playability(
        cells.into_iter().map(|(p, t)| (p, t, true)).collect(),
    )
    .unwrap();
    assert!(!classified.has_outside_playable_cells());
    let (mut a, id, _) = setup("Unit", plain);
    let (mut b, id2, _) = setup("Unit", classified);
    assert_eq!(id, id2);
    move_to(&mut a, id, cell(39, 0));
    move_to(&mut b, id, cell(39, 0));
    let mut detoured = false;
    for _ in 0..400 {
        assert_eq!(a.state_hash(), b.state_hash());
        detoured |= a.position(id).unwrap().cell_floor().y >= 3;
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
    }
    assert!(detoured);
    assert_eq!(a.position(id).unwrap().cell_floor(), cell(39, 0));
}

#[test]
fn weighted_cache_is_shared_across_different_outside_permissions() {
    let map = StaticMap::from_cells_with_playability(
        (0..16)
            .map(|x| (cell(x, 0), terrain(false), x != 10))
            .collect(),
    )
    .unwrap();
    let rules = format!(
        "[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=15,0\nTo=15,0\nHeight=1\nLandType=Clear\n{}",
        RULES
            .replace(
                "[Entity:Unit]\nLocomotor=Drive",
                "[Entity:Unit]\nLocomotor=Drive\nThreatAvoidanceCoefficient=1"
            )
            .replace(
                "[Entity:Scout]\nLocomotor=Drive",
                "[Entity:Scout]\nLocomotor=Drive\nThreatAvoidanceCoefficient=1"
            )
    );
    let (mut sim, unpermitted, _) = setup_with_rules("Unit", map, &rules);
    move_to(&mut sim, unpermitted, cell(1, 0));
    let mut built = sim.movement_work().zone_build_cells;
    for _ in 0..40 {
        sim.step(&[]).unwrap();
        built += sim.movement_work().zone_build_cells;
    }
    assert_eq!(sim.position(unpermitted).unwrap().cell_floor(), cell(1, 0));
    assert!(
        built >= 128,
        "weighted prewarm must build both chunks: {built}"
    );
    let compiled = compile_ini("outside.ini", &rules).unwrap();
    let scout = compiled.symbols.template("Scout").unwrap();
    sim.step(&[Command::Spawn {
        template: scout,
        house: HouseId(0),
        position: position(cell(8, 0)),
    }])
    .unwrap();
    let permitted = sim.entities().find(|&id| id != unpermitted).unwrap();
    move_to(&mut sim, permitted, cell(12, 0));
    assert!(
        run(&mut sim, permitted, 100).contains(&cell(12, 0)),
        "permitted unit must cross prewarmed outside cell"
    );
    move_to(&mut sim, unpermitted, cell(12, 0));
    assert!(
        run(&mut sim, unpermitted, 100).iter().all(|p| p.x < 10),
        "unpermitted unit must not cross outside cell"
    );
}
