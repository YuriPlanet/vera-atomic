// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, MAX_ENTITIES, MAX_PLAYERS, Position, Sim};
use std::sync::Arc;

#[path = "movement/arc_runtime.rs"]
mod arc_runtime;

#[path = "movement/contact_v2.rs"]
mod contact_v2;
#[path = "movement/corner_arc.rs"]
mod corner_arc;
#[path = "movement/corner_precision.rs"]
mod corner_precision;
#[path = "movement/drive_feel.rs"]
mod drive_feel;
#[path = "movement/formation_assignment.rs"]
mod formation_assignment;
#[path = "movement/formation_beach.rs"]
mod formation_beach;
#[path = "movement/ground_v2.rs"]
mod ground_v2;
#[path = "movement/handoff.rs"]
mod handoff;
#[path = "movement/orders.rs"]
mod orders;
#[path = "movement/ramp_motion.rs"]
mod ramp_motion;
#[path = "movement/scopes.rs"]
mod scopes;

fn coord(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            coord(x, y),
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
    )
}
fn rules() -> engine_schema::Rules {
    compile_ini(
        "move.ini",
        "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\n[Entity:Tank]\nLocomotor=T\n",
    )
    .unwrap()
    .rules
}
fn spawn(x: i32, y: i32, house: u32) -> Command {
    Command::Spawn {
        template: TemplateId(0),
        house: HouseId(house),
        position: position(x, y),
    }
}
fn sim() -> Sim {
    Sim::try_new_on_map(
        rules(),
        vec![
            HouseSetup {
                side: 1,
                alliance: 2,
            },
            HouseSetup {
                side: 1,
                alliance: 2,
            },
        ],
        map(),
    )
    .unwrap()
}

#[test]
fn runtime_accepts_compiler_default_speed() {
    let setup = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let default = compile_ini(
        "move.ini",
        "[Locomotor:T]\nMode=Ground\n[Entity:Tank]\nLocomotor=T\n",
    )
    .unwrap()
    .rules;
    assert_eq!(default.locomotors[0].speed_per_tick, Some(1i64 << 32));
    assert!(Sim::try_new_on_map(default, setup, map()).is_ok());
}

#[test]
fn fixed_speed_patrol_and_handle_reuse() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(2, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.position(entity).unwrap().x.to_bits(), 1 << 32);
    assert_eq!(sim.facing(entity), Some(0));
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(entity), Some(position(2, 0)));
    assert_eq!(sim.movement_status(entity).unwrap().arrivals, 1);
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![entity],
        points: vec![coord(1, 0), coord(2, 0)],
        append: false,
    }])
    .unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.movement_status(entity).unwrap().cycles >= 2);
    sim.step(&[Command::Despawn { entity }, spawn(0, 0, 0)])
        .unwrap();
    let replacement = sim.entities().next().unwrap();
    assert_ne!(replacement, entity);
    assert!(sim.movement_status(entity).is_none());
    assert_eq!(sim.movement_status(replacement).unwrap().cycles, 0);
}

#[test]
fn competing_motion_commits_the_lower_handle_first() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0), spawn(2, 0, 0)]).unwrap();
    let handles: Vec<_> = sim.entities().collect();
    let [first, second] = handles[..] else {
        panic!("two units")
    };
    let order = |entity| Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(1, 0),
        append: false,
    };
    sim.step(&[order(second), order(first)]).unwrap();
    assert_eq!(sim.movement_work().orders_accepted, 2);
    assert_eq!(sim.position(first).unwrap().x.to_bits(), 1 << 32);
    assert_eq!(sim.position(second).unwrap().x.to_bits(), 2 << 32);
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(first), Some(position(1, 0)));
    assert_eq!(sim.position(second).unwrap().x.to_bits(), 2 << 32);
}

#[test]
fn half_speed_transfers_occupancy_at_boundary_and_despawn_releases_it() {
    fn moving() -> (Sim, engine_sim::EntityId) {
        let mut sim = sim();
        sim.step(&[spawn(0, 0, 0)]).unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(1, 0),
            append: false,
        }])
        .unwrap();
        assert_eq!(sim.position(entity).unwrap().x.to_bits(), 1 << 32);
        (sim, entity)
    }
    let (mut sim, _) = moving();
    sim.step(&[spawn(0, 0, 1)]).unwrap();
    assert_eq!(sim.entities().count(), 2);
    let (mut sim, _) = moving();
    assert_eq!(
        sim.step(&[spawn(1, 0, 1)]),
        Err(engine_sim::StepError::InvalidPosition)
    );
    let (mut sim, entity) = moving();
    sim.step(&[Command::Despawn { entity }, spawn(0, 0, 0), spawn(1, 0, 1)])
        .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    assert_eq!(entities.len(), 2);
    assert_ne!(entities[0], entity);
    assert_eq!(sim.position(entities[0]), Some(position(0, 0)));
    assert_eq!(sim.position(entities[1]), Some(position(1, 0)));
}

#[test]
fn position_floor_and_ground_spawn_center_are_distinct() {
    let offset = Position {
        x: SimFixed::from_bits(-(1 << 30)),
        y: SimFixed::from_bits(0),
    };
    assert_eq!(offset.cell_floor(), coord(-1, 0));
    assert_eq!(position(-1, -1).cell_floor(), coord(-1, -1));
    let mut world = sim();
    assert_eq!(
        world.step(&[Command::Spawn {
            template: TemplateId(0),
            house: HouseId(0),
            position: offset
        }]),
        Err(engine_sim::StepError::InvalidPosition)
    );
    let mut sim = sim();
    let within_open_cell = Position {
        x: SimFixed::from_bits(1 << 30),
        y: position(0, 0).y,
    };
    assert_eq!(within_open_cell.cell_floor(), coord(0, 0));
    assert_eq!(
        sim.step(&[Command::Spawn {
            template: TemplateId(0),
            house: HouseId(0),
            position: within_open_cell,
        }]),
        Err(engine_sim::StepError::InvalidPosition)
    );
}

#[test]
fn player_limit_rejects_before_allocation_and_entity_capacity_reuses_slot() {
    let r = compile_ini("empty.ini", "[Entity:E]\n").unwrap().rules;
    assert!(
        Sim::try_new(r.clone(), MAX_PLAYERS + 1)
            .err()
            .unwrap()
            .player_limit_exceeded
    );
    assert!(
        Sim::try_new_on_map(
            r.clone(),
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0
                };
                MAX_PLAYERS as usize + 1
            ],
            map()
        )
        .err()
        .unwrap()
        .player_limit_exceeded
    );
    let mut sim = Sim::try_new(r, 1).unwrap();
    let commands = vec![spawn(0, 0, 0); MAX_ENTITIES];
    sim.step(&commands).unwrap();
    let first = sim.entities().next().unwrap();
    sim.step(&[Command::Despawn { entity: first }, spawn(0, 0, 0)])
        .unwrap();
    assert_eq!(sim.entities().count(), MAX_ENTITIES);
    assert!(!sim.is_alive(first));
    assert_eq!(
        sim.step(&[spawn(0, 0, 0)]),
        Err(engine_sim::StepError::EntityCapacity)
    );
}

#[test]
fn negative_cell_centers_and_effective_map_change_hash() {
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let mkmap = |height| {
        Arc::new(
            StaticMap::from_cells(vec![
                (coord(-2, -1), TerrainCell { height, ..terrain }),
                (coord(-1, -1), terrain),
            ])
            .unwrap(),
        )
    };
    let setup = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let mut a = Sim::try_new_on_map(rules(), setup.clone(), mkmap(0)).unwrap();
    let mut b = Sim::try_new_on_map(rules(), setup, mkmap(1)).unwrap();
    assert_ne!(a.state_hash(), b.state_hash());
    for sim in [&mut a, &mut b] {
        sim.step(&[spawn(-2, -1, 0)]).unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(-1, -1),
            append: false,
        }])
        .unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(sim.position(entity), Some(position(-1, -1)));
        assert_eq!(sim.movement_status(entity).unwrap().arrivals, 1);
    }
}

#[test]
fn movement_replay_is_deterministic_and_diverges_on_changed_frame() {
    let mut a = sim();
    let mut b = sim();
    let mut changed = sim();
    for sim in [&mut a, &mut b, &mut changed] {
        sim.step(&[spawn(0, 0, 0)]).unwrap();
    }
    let entity = a.entities().next().unwrap();
    let mut first_divergence = None;
    for frame in 0..20 {
        let commands = if frame == 3 {
            vec![Command::Move {
                house: HouseId(0),
                entities: vec![entity],
                target: coord(4, 0),
                append: false,
            }]
        } else {
            Vec::new()
        };
        let alternate = if frame == 3 {
            vec![Command::Move {
                house: HouseId(0),
                entities: vec![entity],
                target: coord(5, 0),
                append: false,
            }]
        } else {
            Vec::new()
        };
        a.step(&commands).unwrap();
        b.step(&commands).unwrap();
        changed.step(&alternate).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
        if first_divergence.is_none() && a.state_hash() != changed.state_hash() {
            first_divergence = Some(frame);
        }
    }
    assert_eq!(first_divergence, Some(3));
}

#[test]
fn legacy_locomotor_component_is_rejected() {
    let errors = compile_ini("bad.ini", "[Entity:Tank]\nComponents=Locomotor_Track\n").unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("unknown key Components"))
    );
    let compiled = compile_ini("ok.ini", "[Entity:Tank]\n").unwrap();
    assert!(
        Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0
            }],
            map()
        )
        .is_ok()
    );
}
