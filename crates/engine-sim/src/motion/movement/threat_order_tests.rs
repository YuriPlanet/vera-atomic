// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::num::NonZeroU32;
use std::sync::Arc;

fn setup() -> (Sim, engine_schema::TemplateId, EntityId, EntityId) {
    setup_rules(0, 2)
}

fn setup_rules(
    strength: u32,
    coefficient: u32,
) -> (Sim, engine_schema::TemplateId, EntityId, EntityId) {
    let ini = format!(
        "[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.25\n[Entity:Unit]\nLocomotor=Ground\nThreatAvoidanceCoefficient={coefficient}\nThreat.Strength={strength}\nThreat.Range={}\n",
        if strength == 0 { 0 } else { 3 }
    );
    let compiled = engine_schema::compile_ini("threat-orders.ini", &ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..2)
                .flat_map(|y| (0..9).map(move |x| (CellCoord { x, y }, terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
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
        map,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
        },
        Command::Spawn {
            template,
            house: HouseId(1),
            position: Position::at_cell_center(CellCoord { x: 0, y: 1 }),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    (sim, template, ids[0], ids[1])
}

#[test]
fn override_hash_binds_dormant_sources_only_for_order_lifetime() {
    let (mut a, _, id, _) = setup_rules(1, 0);
    let (mut b, _, other_id, _) = setup_rules(9, 0);
    assert_eq!(id, other_id);
    assert_eq!(a.state_hash(), b.state_hash());
    let command = order(id, 8, 5, false, false);
    a.step(std::slice::from_ref(&command)).unwrap();
    b.step(&[command]).unwrap();
    assert_ne!(a.state_hash(), b.state_hash());
    let stop = Command::Stop {
        house: HouseId(0),
        entities: vec![id],
    };
    a.step(std::slice::from_ref(&stop)).unwrap();
    b.step(&[stop]).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
}

fn order(id: EntityId, x: i32, value: u32, append: bool, attack_move: bool) -> Command {
    Command::MoveWithThreatAvoidance {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x, y: 0 },
        append,
        attack_move,
        coefficient: NonZeroU32::new(value).unwrap(),
    }
}
fn active(sim: &Sim, id: EntityId) -> u32 {
    sim.movement_threat_avoidance(sim.registry.get(id).unwrap())
}

#[test]
fn order_override_follows_queue_replacement_stop_and_slot_reuse() {
    let (mut sim, template, id, other) = setup();
    assert_eq!(active(&sim, id), 2);
    sim.step(&[order(id, 4, 7, false, false), order(id, 6, 11, true, false)])
        .unwrap();
    assert_eq!(active(&sim, id), 7);
    let unit = sim
        .movement
        .units
        .get(sim.registry.get(id).unwrap().slot)
        .unwrap();
    assert_eq!(unit.orders.len(), 2);
    assert_eq!(unit.orders[1].threat_avoidance.unwrap().get(), 11);
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        if active(&sim, id) == 11 {
            break;
        }
    }
    assert_eq!(active(&sim, id), 11);
    sim.step(&[order(other, 4, 17, false, false)]).unwrap();
    assert_eq!(
        active(&sim, other),
        2,
        "foreign ownership must not be modified"
    );
    sim.step(&[order(id, 6, 13, false, true)]).unwrap();
    assert_eq!(active(&sim, id), 13);
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![id],
    }])
    .unwrap();
    assert_eq!(active(&sim, id), 2);
    sim.step(&[order(id, 6, 19, false, false)]).unwrap();
    sim.step(&[
        Command::Despawn { entity: id },
        Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
        },
    ])
    .unwrap();
    let replacement = sim.entities().find(|&entity| entity != other).unwrap();
    assert_ne!(replacement, id);
    assert_eq!(replacement.to_wire() as u32, id.to_wire() as u32);
    assert_eq!(active(&sim, replacement), 2);
    sim.step(&[order(id, 5, 23, false, false)]).unwrap();
    assert_eq!(
        active(&sim, replacement),
        2,
        "stale handle must not affect reused slot"
    );
}

#[test]
fn override_hash_is_removed_when_replaced_by_default_order() {
    let (mut a, _, id, _) = setup();
    let (mut b, _, id_b, _) = setup();
    assert_eq!(id, id_b);
    a.step(&[order(id, 6, 7, false, false)]).unwrap();
    b.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 6, y: 0 },
        append: false,
    }])
    .unwrap();
    assert_ne!(a.state_hash(), b.state_hash());
    let replacement = Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 8, y: 0 },
        append: false,
    };
    a.step(std::slice::from_ref(&replacement)).unwrap();
    b.step(&[replacement]).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn mixed_owner_or_stale_actor_rejects_whole_group_for_both_order_modes() {
    for attack_move in [false, true] {
        let (mut sim, template, owned, foreign) = setup();
        let mixed = Command::MoveWithThreatAvoidance {
            house: HouseId(0),
            entities: vec![owned, foreign],
            target: CellCoord { x: 5, y: 0 },
            append: false,
            attack_move,
            coefficient: NonZeroU32::new(9).unwrap(),
        };
        sim.step(&[mixed]).unwrap();
        assert_eq!((active(&sim, owned), active(&sim, foreign)), (2, 2));
        sim.step(&[
            Command::Despawn { entity: owned },
            Command::Spawn {
                template,
                house: HouseId(0),
                position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
            },
        ])
        .unwrap();
        let replacement = sim.entities().find(|&id| id != foreign).unwrap();
        let stale = Command::MoveWithThreatAvoidance {
            house: HouseId(0),
            entities: vec![replacement, owned],
            target: CellCoord { x: 5, y: 0 },
            append: false,
            attack_move,
            coefficient: NonZeroU32::new(9).unwrap(),
        };
        sim.step(&[stale]).unwrap();
        assert_eq!(active(&sim, replacement), 2);
    }
}
