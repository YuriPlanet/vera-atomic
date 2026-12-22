// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn setup(ini: &str) -> (Sim, engine_schema::Symbols) {
    let compiled = compile_ini("tactical-ground.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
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
        .unwrap(),
    );
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: 1,
        },
    ];
    (
        Sim::try_new_on_map(compiled.rules, houses, map).unwrap(),
        compiled.symbols,
    )
}
const MOVE: &str = "[Locomotor:Foot]\nMode=Ground\nSpeedPerTick=0.5\n[Locomotor:Wheel]\nMode=Ground\nSpeedPerTick=0.75\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.25\n[Entity:A]\nLocomotor=Foot\n[Entity:B]\nLocomotor=Wheel\n[Entity:C]\nLocomotor=Track\n";

#[test]
fn scatter_is_bounded_distinct_and_rejects_foreign_actor() {
    let (mut sim, symbols) = setup(MOVE);
    let spawn = |name, house, x| Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: pos(x, 3),
    };
    sim.step(&[spawn("A", 0, 2), spawn("B", 0, 3), spawn("C", 1, 5)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Scatter {
        house: HouseId(0),
        entities: vec![ids[0], ids[2]],
    }])
    .unwrap();
    assert_eq!(sim.position(ids[0]), Some(pos(2, 3)));
    sim.step(&[Command::Scatter {
        house: HouseId(0),
        entities: vec![ids[1], ids[0]],
    }])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    let a = sim.position(ids[0]).unwrap().cell_floor();
    let b = sim.position(ids[1]).unwrap().cell_floor();
    assert_ne!(a, CellCoord { x: 2, y: 3 });
    assert_ne!(b, CellCoord { x: 3, y: 3 });
    assert_ne!(a, b);
    assert_eq!(sim.position(ids[0]), Some(pos(a.x, a.y)));
    assert_eq!(sim.position(ids[1]), Some(pos(b.x, b.y)));
    assert_eq!(sim.position(ids[2]), Some(pos(5, 3)));
}

#[test]
fn scatter_is_replay_stable_when_selection_order_changes() {
    let (mut a, symbols) = setup(MOVE);
    let (mut b, _) = setup(MOVE);
    let spawn = |name, x| Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(0),
        position: pos(x, 3),
    };
    let commands = [spawn("A", 2), spawn("B", 3)];
    a.step(&commands).unwrap();
    b.step(&commands).unwrap();
    let ids: Vec<_> = a.entities().collect();
    a.step(&[Command::Scatter {
        house: HouseId(0),
        entities: ids.clone(),
    }])
    .unwrap();
    b.step(&[Command::Scatter {
        house: HouseId(0),
        entities: ids.into_iter().rev().collect(),
    }])
    .unwrap();
    for _ in 0..12 {
        assert_eq!(a.state_hash(), b.state_hash());
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
    }
}

#[test]
fn configured_ground_speeds_change_movement_without_randomness() {
    let (mut sim, symbols) = setup(MOVE);
    let spawn = |name, y| Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(0),
        position: pos(1, y),
    };
    sim.step(&[spawn("A", 1), spawn("B", 3), spawn("C", 5)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let orders: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(i, &id)| Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: CellCoord {
                x: 6,
                y: 1 + (i as i32) * 2,
            },
            append: false,
        })
        .collect();
    sim.step(&orders).unwrap();
    let x: Vec<_> = ids
        .iter()
        .map(|&id| sim.position(id).unwrap().x.to_bits())
        .collect();
    assert!(x[1] > x[0] && x[0] > x[2], "{x:?}");
}

#[test]
fn equal_authored_speeds_do_not_apply_mode_specific_uphill_penalties() {
    let ini = MOVE
        .replace("SpeedPerTick=0.75", "SpeedPerTick=0.5")
        .replace("SpeedPerTick=0.25", "SpeedPerTick=0.5");
    let compiled = compile_ini("uphill-ground.ini", &ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: if x >= 2 { 1 } else { 0 },
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let spawn = |name, y| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        position: pos(1, y),
    };
    sim.step(&[spawn("A", 1), spawn("B", 3), spawn("C", 5)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let orders: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(i, &id)| Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: CellCoord {
                x: 3,
                y: 1 + (i as i32) * 2,
            },
            append: false,
        })
        .collect();
    sim.step(&orders).unwrap();
    let x: Vec<_> = ids
        .iter()
        .map(|&id| sim.position(id).unwrap().x.to_bits())
        .collect();
    assert_eq!(x[0], x[1]);
    assert_eq!(x[1], x[2]);
    assert_eq!(x[2] - pos(1, 1).x.to_bits(), 1_i64 << 31);
}

#[test]
fn hostile_damage_does_not_interrupt_an_explicit_move() {
    let ini = "[Locomotor:Foot]\nMode=Ground\nSpeedPerTick=0.5\n[Entity:Victim]\nLocomotor=Foot\nVitality.MaxHP=100\nAbilities=Fire\n[Entity:Attacker]\nVitality.MaxHP=100\nAbilities=Fire\n[SearchArea:Range]\nRadius=6\n[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nCooldown=2\nEffects=Eff_DealDamage(Target,1)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(0),
            position: pos(1, 3),
        },
        Command::Spawn {
            template: symbols.template("Attacker").unwrap(),
            house: HouseId(1),
            position: pos(3, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: CellCoord { x: 6, y: 3 },
        append: false,
    }])
    .unwrap();
    for _ in 0..24 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.health(ids[0]).unwrap().0 < 100);
    assert_eq!(sim.position(ids[0]), Some(pos(6, 3)));
}
