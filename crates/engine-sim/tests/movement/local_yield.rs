// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, TemplateId, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};

// Isolate the yield lifecycle from low-cost diagonal bypasses.
const INI: &str = "[Pathfinding]\nCloseEnoughRadius=0\nCornerMode=Strict\nDiagonalStepCost=2000\nIdleAllyCost=1\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.5\n\
    [Status:Locked]\nModifiers=MoveSpeed(0)\n\
    [Entity:Unit]\nLocomotor=Track\n\
    [Entity:LockedUnit]\nLocomotor=Track\nStatuses=Locked\n\
    [Entity:Factory]\nAbilities=Build\n\
    [Entity:Product]\n[Entity:Wall]\n\
    [Entity:Blueprint]\nLocomotor=Track\nBlueprint=yes\nFootprint=Offset(0,0)\n\
    [QueueManager:Queue]\nExitOffsets=Offset(1,0),Offset(0,1)\n\
    [Ability:Build]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=1\nProduceEntity=Product\n";

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn scenario() -> (Sim, [TemplateId; 6], AbilityId) {
    let map = StaticMap::from_cells(
        (0..3)
            .flat_map(|y| {
                (0..5).map(move |x| {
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
    scenario_on(map)
}

fn scenario_on(map: StaticMap) -> (Sim, [TemplateId; 6], AbilityId) {
    scenario_with_rules(map, INI)
}

fn scenario_with_rules(map: StaticMap, ini: &str) -> (Sim, [TemplateId; 6], AbilityId) {
    let compiled = compile_ini("local-yield.ini", ini).unwrap();
    let ids = [
        "Unit",
        "LockedUnit",
        "Factory",
        "Product",
        "Wall",
        "Blueprint",
    ]
    .map(|name| compiled.symbols.template(name).unwrap());
    let ability = compiled.symbols.ability("Build").unwrap();
    let houses = [0, 0, 1]
        .map(|alliance| HouseSetup { side: 0, alliance })
        .to_vec();
    (
        Sim::try_new_on_map(compiled.rules, houses, Arc::new(map)).unwrap(),
        ids,
        ability,
    )
}

fn spawn(template: TemplateId, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: position(x, y),
    }
}

fn move_to(entity: EntityId, x: i32, y: i32) -> Command {
    Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: CellCoord { x, y },
        append: false,
    }
}

#[test]
fn ally_steps_aside_at_normal_speed_and_replay_is_deterministic() {
    let (mut a, ids, _) = scenario_on(yield_map(true));
    let (mut b, _, _) = scenario_on(yield_map(true));
    for sim in [&mut a, &mut b] {
        sim.step(&[spawn(ids[0], 0, 1, 1), spawn(ids[0], 1, 2, 1)])
            .unwrap();
    }
    let entities: Vec<_> = a.entities().collect();
    let order = move_to(entities[0], 4, 1);
    for sim in [&mut a, &mut b] {
        sim.step(std::slice::from_ref(&order)).unwrap();
        assert_eq!(sim.movement_work().yields_awarded, 1);
        assert!(sim.movement_work().yield_candidate_checks <= 8);
        assert_eq!(sim.position(entities[1]), Some(position(2, 1)));
    }
    for _ in 0..12 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
    assert_eq!(a.position(entities[0]), Some(position(4, 1)));
    assert_eq!(a.position(entities[1]), Some(position(2, 0)));
    assert_eq!(a.movement_status(entities[1]).unwrap().arrivals, 0);
}

#[test]
fn idle_ally_near_a_free_goal_does_not_end_the_order() {
    let ini = INI.replace("CloseEnoughRadius=0", "CloseEnoughRadius=3");
    let (mut sim, ids, _) = scenario_with_rules(yield_map(true), &ini);
    sim.step(&[spawn(ids[0], 0, 1, 1), spawn(ids[0], 1, 2, 1)])
        .unwrap();
    let actors: Vec<_> = sim.entities().collect();
    sim.step(&[move_to(actors[0], 4, 1)]).unwrap();
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(actors[0]), Some(position(4, 1)));
    assert!(sim.movement_status(actors[0]).unwrap().ready);
}

#[test]
fn repeated_idle_ally_blockage_near_a_free_goal_settles() {
    let ini = INI.replace("CloseEnoughRadius=0", "CloseEnoughRadius=3");
    let map = StaticMap::from_cells(
        (0..5)
            .map(|x| {
                (
                    CellCoord { x, y: 1 },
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
    let (mut sim, ids, _) = scenario_with_rules(map, &ini);
    sim.step(&[spawn(ids[0], 0, 1, 1), spawn(ids[0], 1, 2, 1)])
        .unwrap();
    let actors: Vec<_> = sim.entities().collect();
    sim.step(&[move_to(actors[0], 4, 1)]).unwrap();
    assert!(!sim.movement_status(actors[0]).unwrap().ready);
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(actors[0]).unwrap().cell_floor(),
        CellCoord { x: 2, y: 1 }
    );
    assert!(sim.movement_status(actors[0]).unwrap().ready);
    assert_eq!(sim.position(actors[1]), Some(position(3, 1)));
}

// Keep a side pocket for a real yield while preventing A* from bypassing the
// blocker before the pending-yield lifecycle can be exercised.
fn yield_map(block_south_edge: bool) -> StaticMap {
    StaticMap::from_cells(
        (0..3)
            .flat_map(|y| {
                (0..5).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: y != 1 && x != 2,
                            edges: if block_south_edge && (x, y) == (2, 2) {
                                0
                            } else {
                                15
                            },
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn locking_before_first_yield_step_releases_reservation() {
    let ini = INI.replace(
        "[Entity:Unit]\nLocomotor=Track\n",
        "[Entity:Unit]\nLocomotor=Track\nEvents=Freeze\n",
    ) + "[Counter:Lock]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
        [Event:Freeze]\nEvent=OnCounterChanged(Lock)\nEffect=Eff_SetModifier(Self,Self,MoveSpeed,0)\n";
    let lock = compile_ini("lock.ini", &ini)
        .unwrap()
        .symbols
        .counter("Lock")
        .unwrap();
    let (mut sim, ids, _) = scenario_with_rules(yield_map(false), &ini);
    sim.step(&[spawn(ids[0], 0, 1, 1), spawn(ids[0], 0, 2, 1)])
        .unwrap();
    let units: Vec<_> = sim.entities().collect();
    sim.step(&[move_to(units[0], 4, 1)]).unwrap();
    assert_eq!(sim.movement_work().yields_awarded, 1);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(units[1]),
        counter: lock,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.position(units[1]), Some(position(2, 1)));
    assert!(sim.movement_status(units[1]).unwrap().ready);
    sim.step(&[spawn(ids[4], 0, 2, 2)]).unwrap();
    assert_eq!(sim.entities().count(), 3);
}

#[test]
fn explicit_orders_replace_an_unstarted_yield_even_when_appended() {
    for (patrol, append) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut sim, ids, _) = scenario_on(yield_map(false));
        sim.step(&[spawn(ids[0], 0, 1, 1), spawn(ids[0], 0, 2, 1)])
            .unwrap();
        let units: Vec<_> = sim.entities().collect();
        sim.step(&[move_to(units[0], 4, 1)]).unwrap();
        assert_eq!(sim.movement_work().yields_awarded, 1);
        let command = if patrol {
            Command::Patrol {
                house: HouseId(0),
                entities: vec![units[1]],
                points: vec![CellCoord { x: 2, y: 0 }],
                append,
            }
        } else {
            Command::Move {
                house: HouseId(0),
                entities: vec![units[1]],
                target: CellCoord { x: 2, y: 0 },
                append,
            }
        };
        sim.step(&[command]).unwrap();
        assert_eq!(sim.position(units[1]).unwrap().y.to_bits(), 1_i64 << 32);
        sim.step(&[]).unwrap();
        assert_eq!(sim.position(units[1]), Some(position(2, 0)));
        assert_eq!(sim.movement_status(units[1]).unwrap().arrivals, 1);
        sim.step(&[spawn(ids[4], 0, 2, 2)]).unwrap();
    }
}

#[test]
fn enemies_and_immobile_allies_keep_their_cells() {
    for (blocker_type, house) in [(0, 2), (1, 1), (4, 1), (5, 1)] {
        let (mut sim, ids, _) = scenario();
        sim.step(&[
            spawn(ids[0], 0, 1, 1),
            spawn(ids[blocker_type], house, 2, 1),
        ])
        .unwrap();
        let entities: Vec<_> = sim.entities().collect();
        sim.step(&[move_to(entities[0], 4, 1)]).unwrap();
        assert_eq!(sim.movement_work().yields_awarded, 0);
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(entities[1]), Some(position(2, 1)));
    }
}

#[test]
fn pending_motion_and_competing_requests_do_not_move_a_blocker_twice() {
    let (mut sim, ids, _) = scenario_on(yield_map(false));
    sim.step(&[
        spawn(ids[0], 0, 1, 1),
        spawn(ids[0], 0, 3, 1),
        spawn(ids[0], 1, 2, 1),
    ])
    .unwrap();
    let units: Vec<_> = sim.entities().collect();
    sim.step(&[move_to(units[1], 0, 1), move_to(units[0], 4, 1)])
        .unwrap();
    assert_eq!(sim.movement_work().yields_awarded, 1);
    assert_eq!(sim.position(units[2]), Some(position(2, 1)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(units[2]).unwrap().y.to_bits(), 2_i64 << 32);
    assert_eq!(sim.movement_work().yields_awarded, 0);

    let (mut sim, ids, _) = scenario_on(yield_map(false));
    sim.step(&[spawn(ids[0], 0, 1, 1), spawn(ids[0], 0, 2, 1)])
        .unwrap();
    let units: Vec<_> = sim.entities().collect();
    sim.step(&[move_to(units[1], 2, 2), move_to(units[0], 4, 1)])
        .unwrap();
    assert_eq!(sim.movement_work().yields_awarded, 0);
    assert_eq!(sim.position(units[1]).unwrap().y.to_bits(), 2_i64 << 32);
}

#[test]
fn factory_waits_for_ally_and_keeps_all_exits_clear() {
    for house in [1, 2] {
        let (mut sim, ids, ability) = scenario();
        sim.step(&[
            spawn(ids[2], 0, 1, 1),
            spawn(ids[0], house, 2, 1),
            spawn(ids[4], 0, 1, 2),
        ])
        .unwrap();
        let entities: Vec<_> = sim.entities().collect();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: entities[0].into(),
            ability,
        }])
        .unwrap();
        for _ in 0..8 {
            sim.step(&[]).unwrap();
        }
        let product = sim.entities().find(|&id| sim.template(id) == Some(ids[3]));
        if house == 1 {
            assert_eq!(sim.position(entities[1]), Some(position(3, 1)));
            assert_eq!(
                product.and_then(|id| sim.position(id)),
                Some(position(2, 1))
            );
        } else {
            assert!(product.is_none());
            assert_eq!(sim.position(entities[1]), Some(position(2, 1)));
        }
    }
}

#[test]
fn factory_uses_free_exit_without_disturbing_ally() {
    let (mut sim, ids, ability) = scenario();
    sim.step(&[spawn(ids[2], 0, 1, 1), spawn(ids[0], 1, 2, 1)])
        .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: entities[0].into(),
        ability,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    let product = sim
        .entities()
        .find(|&id| sim.template(id) == Some(ids[3]))
        .unwrap();
    assert_eq!(sim.position(product), Some(position(1, 2)));
    assert_eq!(sim.position(entities[1]), Some(position(2, 1)));
}

#[test]
fn a_single_row_factory_exit_can_clear_into_the_cell_beyond_it() {
    let map = StaticMap::from_cells(
        (0..3)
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
    let (mut sim, ids, ability) = scenario_on(map);
    sim.step(&[spawn(ids[2], 0, 0, 0), spawn(ids[0], 1, 1, 0)])
        .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: entities[0].into(),
        ability,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(entities[1]), Some(position(2, 0)));
    let product = sim
        .entities()
        .find(|&id| sim.template(id) == Some(ids[3]))
        .unwrap();
    assert_eq!(sim.position(product), Some(position(1, 0)));
}

#[test]
fn a_mobile_factory_cannot_yield_to_its_own_order() {
    let map = StaticMap::from_cells(
        (0..3)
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
    let ini = INI
        .replace("[Entity:Factory]\n", "[Entity:Factory]\nLocomotor=Track\n")
        .replace("Offset(1,0),Offset(0,1)", "Offset(0,0)");
    let (mut sim, ids, ability) = scenario_with_rules(map, &ini);
    sim.step(&[spawn(ids[2], 0, 1, 0)]).unwrap();
    let factory = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: factory.into(),
        ability,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
        assert_eq!(sim.movement_work().yields_awarded, 0);
    }
    assert_eq!(sim.position(factory), Some(position(1, 0)));
    assert_eq!(sim.production_queue(factory).len(), 1);
}
