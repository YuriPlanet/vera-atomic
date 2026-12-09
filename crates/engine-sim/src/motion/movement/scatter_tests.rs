// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn scene(depth: u8, all: bool, wide: bool) -> (Sim, Vec<SlotHandle>) {
    scene_with_rules(depth, all, wide, "")
}

fn scene_with_rules(depth: u8, all: bool, wide: bool, extra: &str) -> (Sim, Vec<SlotHandle>) {
    let ini = format!(
        "[Pathfinding]\nScatterChainDepth={depth}\nScatterAllSubCells={all}\n\
         {extra}\n\
         [Locomotor:Whole]\nMode=Ground\nSpeed=64\n\
         [Locomotor:Shared]\nMode=Ground\nSpeed=64\nSubCellSlots=3\n\
         [Entity:Mover]\nLocomotor=Whole\n[Entity:Ally]\nLocomotor=Shared\n\
         [Entity:WholeAlly]\nLocomotor=Whole\n"
    );
    let compiled = engine_schema::compile_ini("scatter.ini", &ini).unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let mut cells = Vec::new();
    for x in 0..4 {
        cells.push((cell(x, 1), terrain));
        if wide {
            cells.push((cell(x, 0), terrain));
            cells.push((cell(x, 2), terrain));
        }
    }
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let mover = compiled.symbols.template("Mover").unwrap();
    let ally = compiled
        .symbols
        .template(if wide { "Ally" } else { "WholeAlly" })
        .unwrap();
    let positions = if wide {
        vec![cell(0, 1), cell(1, 1), cell(1, 1), cell(1, 1)]
    } else {
        vec![cell(0, 1), cell(1, 1), cell(2, 1)]
    };
    let commands: Vec<_> = positions
        .into_iter()
        .enumerate()
        .map(|(index, at)| Command::Spawn {
            template: if index == 0 { mover } else { ally },
            house: HouseId(0),
            position: Position::at_cell_center(at),
        })
        .collect();
    sim.step(&commands).unwrap();
    let handles = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    (sim, handles)
}

#[test]
fn scatter_rejects_an_authored_blocked_destination() {
    for all in [false, true] {
        let (mut sim, entities) =
            scene_with_rules(0, all, true, "PassageRules=Rule(Ally,Ally,Self,Any,Block)");
        let template = sim.entities.templates[entities[1].slot as usize];
        sim.step(&[Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(cell(2, 1)),
        }])
        .unwrap();
        let mut forbidden = Vec::new();
        for x in 0..=2 {
            for y in 0..=2 {
                if (x, y) != (2, 1) {
                    forbidden.push(cell(x, y));
                }
            }
        }
        forbidden.sort_unstable();
        assert!(!sim.request_local_yield(entities[0], cell(1, 1), &forbidden));
        assert!(
            entities[1..]
                .iter()
                .all(|actor| !sim.movement.active.contains(actor.slot as usize))
        );
    }
}

#[test]
fn chain_pushes_the_leaf_first_without_releasing_occupied_sources() {
    for depth in [0, 2] {
        let (mut sim, entities) = scene(depth, true, false);
        let blocked = cell(1, 1);
        let forbidden = [cell(0, 1), blocked];
        let awarded = sim.request_local_yield(entities[0], blocked, &forbidden);
        assert_eq!(awarded, depth > 0);
        assert!(!sim.movement.active.contains(entities[1].slot as usize));
        assert_eq!(
            sim.movement.active.contains(entities[2].slot as usize),
            depth > 0
        );
        assert!(
            sim.actual_ground_occupants(blocked)
                .contains(&Some(entities[1]))
        );
        assert!(
            sim.actual_ground_occupants(cell(2, 1))
                .contains(&Some(entities[2]))
        );
        if depth > 0 {
            assert_eq!(
                sim.movement
                    .units
                    .get(entities[2].slot)
                    .unwrap()
                    .reserved_cell(),
                Some(cell(3, 1))
            );
        }
    }
}

#[test]
fn repeated_chain_dispatch_clears_a_two_row_corridor_without_overlap() {
    let (mut sim, entities) = scene(2, true, false);
    let root = cell(1, 1);
    let forbidden = [cell(0, 1), root];
    let mut cleared = false;
    for _ in 0..24 {
        sim.request_local_yield(entities[0], root, &forbidden);
        sim.step(&[]).unwrap();
        for &entity in &entities {
            for lease in sim.movement.entity_leases(entity).into_iter().flatten() {
                assert!(
                    sim.movement
                        .occupants_node(lease.node())
                        .contains(&Some(entity))
                );
            }
        }
        if sim
            .actual_ground_occupants(root)
            .iter()
            .all(Option::is_none)
        {
            cleared = true;
            break;
        }
    }
    assert!(cleared);
}

#[test]
fn dead_end_chain_keeps_its_leases_unchanged() {
    let (mut sim, entities) = scene(2, true, false);
    let before: Vec<_> = entities
        .iter()
        .map(|&entity| sim.movement.entity_leases(entity))
        .collect();
    let blocked = cell(1, 1);
    let forbidden = [cell(0, 1), blocked, cell(3, 1)];
    assert!(!sim.request_local_yield(entities[0], blocked, &forbidden));
    for (&entity, leases) in entities.iter().zip(before) {
        assert_eq!(sim.movement.entity_leases(entity), leases);
    }
}

#[test]
fn all_shared_occupants_receive_independent_reserved_exits() {
    for all in [false, true] {
        let (mut sim, entities) = scene(2, all, true);
        let blocked = cell(1, 1);
        assert!(sim.request_local_yield(entities[0], blocked, &[cell(0, 1), blocked]));
        let moving = entities[1..]
            .iter()
            .filter(|unit| sim.movement.active.contains(unit.slot as usize))
            .count();
        assert_eq!(moving, if all { 3 } else { 1 });
        let mut exits = Vec::new();
        for unit in entities[1..]
            .iter()
            .filter_map(|actor| sim.movement.units.get(actor.slot))
        {
            let lease = unit.reserved().unwrap();
            assert!(!exits.contains(&lease));
            exits.push(lease);
        }
    }
}

fn contact_scene(effect: &str, enabled: bool) -> (Sim, Vec<SlotHandle>) {
    let ini = format!(
        "[Pathfinding]\nPreScatterOnContact={enabled}\n\
         PassageRules=Rule(Mover,Victim,Enemy,Any,Prospective(1))\n\
         [Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
         [Locomotor:Drive]\nMode=Ground\nSpeed=16\n\
         [Entity:Mover]\nLocomotor=Drive\nEvents=Touch\nCounters=Hits\n\
         [Entity:Victim]\nLocomotor=Drive\nVitality.MaxHP=100\n\
         [Event:Touch]\nEvent=OnContact\nEffect={effect}\n"
    );
    let compiled = engine_schema::compile_ini("pre-scatter.ini", &ini).unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .flat_map(|x| (0..3).map(move |y| (cell(x, y), terrain)))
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
                side: 0,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: compiled.symbols.template("Mover").unwrap(),
            house: HouseId(0),
            position: Position::at_cell_center(cell(0, 1)),
        },
        Command::Spawn {
            template: compiled.symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: Position::at_cell_center(cell(1, 1)),
        },
    ])
    .unwrap();
    let entities: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    sim.install_movement_order(entities[0], vec![cell(3, 1)], false, OrderKind::Move);
    let unit = sim.movement.units.get_mut(entities[0].slot).unwrap();
    let request = unit.request.take().unwrap();
    unit.path.set_single_node(SurfaceNode {
        surface: engine_map::SurfaceId(0),
        cell: cell(3, 1),
    });
    unit.set_straight(true);
    sim.movement.requests.remove(&request);
    (sim, entities)
}

#[test]
fn only_authored_displacing_contact_causes_early_evasion() {
    for (effect, enabled, expected) in [
        ("Eff_DestroyEntity(Target)", true, true),
        ("Eff_DestroyEntity(Target)", false, false),
        ("Eff_AddCounter(Self,Hits,1)", true, false),
        ("Eff_DealDamage(Target,99)", true, false),
        ("Eff_DealDamage(Target,100)", true, true),
        (
            "Hit\n[Effect:Hit]\nOp=Eff_DestroyEntity(Target)",
            true,
            true,
        ),
    ] {
        let (mut sim, entities) = contact_scene(effect, enabled);
        let mut budget = 65_536;
        sim.pre_scatter_contacts(&mut budget);
        assert_eq!(
            sim.movement.active.contains(entities[1].slot as usize),
            expected
        );
        let node = SurfaceNode {
            surface: engine_map::SurfaceId(0),
            cell: cell(1, 1),
        };
        assert_eq!(
            sim.pre_scatter_contact_pending(entities[0], node, &mut budget),
            expected
        );
        assert!(
            sim.actual_ground_occupants(cell(1, 1))
                .contains(&Some(entities[1]))
        );
    }
}

#[test]
fn moving_target_leaves_before_contact_dispatch() {
    let (mut sim, entities) = contact_scene("Eff_DestroyEntity(Target)", true);
    let victim = sim.registry.id(entities[1]).unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        assert!(
            sim.position(victim).is_some(),
            "contact fired before the yield completed"
        );
        if sim.position(victim).unwrap().cell_floor() != cell(1, 1) {
            return;
        }
    }
    panic!("pre-scattered target did not leave its source cell");
}

#[test]
fn exhausted_prediction_does_not_block_the_contact_dispatcher() {
    let (mut sim, entities) = contact_scene("Eff_DestroyEntity(Target)", true);
    sim.pre_scatter_contacts(&mut 65_536);
    let node = SurfaceNode {
        surface: engine_map::SurfaceId(0),
        cell: cell(1, 1),
    };
    assert!(sim.movement.active.contains(entities[1].slot as usize));
    let mut exhausted = 0;
    assert!(!sim.pre_scatter_contact_pending(entities[0], node, &mut exhausted));
}

#[test]
fn pre_scatter_does_not_move_toward_the_approaching_actor() {
    let (mut sim, entities) = contact_scene("Eff_DestroyEntity(Target)", true);
    let node = SurfaceNode {
        surface: engine_map::SurfaceId(0),
        cell: cell(1, 1),
    };
    let mut forbidden = Vec::new();
    for x in 0..=2 {
        for y in 0..=2 {
            if (x, y) != (0, 0) {
                forbidden.push(cell(x, y));
            }
        }
    }
    forbidden.sort_unstable();
    assert!(!sim.try_yield_actor(
        entities[0],
        entities[1],
        node,
        &forbidden,
        Some((1, 0)),
        None,
        true,
    ));
    assert!(!sim.movement.active.contains(entities[1].slot as usize));
}

#[test]
fn pre_scatter_checks_the_full_contact_preflight() {
    for (strict_side_blocked, mixed_cell) in [(true, false), (false, true)] {
        let ini = "[Pathfinding]\nCornerMode=Strict\nPassageRules=Rule(Mover,Victim,Enemy,Any,Prospective(1))\n\
            [Locomotor:Drive]\nMode=Ground\nSpeed=16\n\
            [Locomotor:Shared]\nMode=Ground\nSpeed=16\nSubCellSlots=3\n\
            [Entity:Mover]\nLocomotor=Drive\nEvents=Touch\n\
            [Entity:Victim]\nLocomotor=Shared\n\
            [Entity:Immune]\nLocomotor=Shared\n\
            [Entity:Wall]\n\
            [Event:Touch]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n";
        let compiled = engine_schema::compile_ini("preflight.ini", ini).unwrap();
        let terrain = engine_map::TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map = Arc::new(
            StaticMap::from_cells(
                (0..3)
                    .flat_map(|x| (0..3).map(move |y| (cell(x, y), terrain)))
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
                    side: 0,
                    alliance: 1,
                },
            ],
            map,
        )
        .unwrap();
        let mover_start = if strict_side_blocked {
            cell(0, 0)
        } else {
            cell(0, 1)
        };
        let mut commands = vec![
            Command::Spawn {
                template: compiled.symbols.template("Mover").unwrap(),
                house: HouseId(0),
                position: Position::at_cell_center(mover_start),
            },
            Command::Spawn {
                template: compiled.symbols.template("Victim").unwrap(),
                house: HouseId(1),
                position: Position::at_cell_center(cell(1, 1)),
            },
        ];
        if strict_side_blocked {
            commands.push(Command::Spawn {
                template: compiled.symbols.template("Wall").unwrap(),
                house: HouseId(0),
                position: Position::at_cell_center(cell(1, 0)),
            });
        }
        if mixed_cell {
            commands.push(Command::Spawn {
                template: compiled.symbols.template("Immune").unwrap(),
                house: HouseId(1),
                position: Position::at_cell_center(cell(1, 1)),
            });
        }
        sim.step(&commands).unwrap();
        let entities: Vec<_> = sim
            .entities()
            .map(|id| sim.registry.get(id).unwrap())
            .collect();
        let mover = entities[0];
        sim.install_movement_order(mover, vec![cell(2, 1)], false, OrderKind::Move);
        sim.movement
            .units
            .get_mut(mover.slot)
            .unwrap()
            .path
            .set_single_node(SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell: cell(1, 1),
            });
        let before: Vec<_> = entities[1..]
            .iter()
            .map(|&id| sim.movement.entity_leases(id))
            .collect();
        sim.pre_scatter_contacts(&mut 65_536);
        for (&entity, leases) in entities[1..].iter().zip(before) {
            assert_eq!(sim.movement.entity_leases(entity), leases);
            assert!(!sim.movement.active.contains(entity.slot as usize));
        }
    }
}
