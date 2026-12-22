// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn slow_predecessor_does_not_lose_the_requesting_order() {
    let (mut sim, entities) = scene_with_speed(2, true, false, "", "0.125");
    install_chain_request(&mut sim, entities[0]);
    assert!(sim.request_local_yield(entities[0], cell(1, 1), &[cell(0, 1), cell(1, 1)]));
    for _ in 0..100 {
        sim.step(&[]).unwrap();
        if !sim
            .actual_ground_occupants(cell(1, 1))
            .contains(&Some(entities[1]))
        {
            return;
        }
        assert!(
            !sim.movement
                .units
                .get(entities[0].slot)
                .unwrap()
                .orders
                .is_empty(),
            "requester discarded its order while the chain was progressing"
        );
    }
    panic!("slow chain did not progress");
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

fn install_chain_request(sim: &mut Sim, requester: SlotHandle) {
    sim.install_movement_order(requester, vec![cell(3, 1)], false, OrderKind::Move);
    let unit = sim.movement.units.get_mut(requester.slot).unwrap();
    if let Some(request) = unit.request.take() {
        sim.movement.requests.remove(&request);
    }
    unit.path.set_single_node(engine_map::SurfaceNode {
        surface: engine_map::SurfaceId(0),
        cell: cell(3, 1),
    });
    unit.set_straight(true);
}

#[test]
fn one_dispatch_moves_a_chain_without_overlapping_leases() {
    let (mut sim, entities) = scene(2, true, false);
    install_chain_request(&mut sim, entities[0]);
    assert!(sim.request_local_yield(entities[0], cell(1, 1), &[cell(0, 1), cell(1, 1)]));
    assert_eq!(sim.movement.waiting_yields.len(), 1);
    assert!(
        sim.movement
            .units
            .get(entities[1].slot)
            .unwrap()
            .reserved()
            .is_none()
    );
    for _ in 0..20 {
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
        if !sim
            .actual_ground_occupants(cell(1, 1))
            .contains(&Some(entities[1]))
        {
            return;
        }
    }
    panic!("the root did not receive its deferred yield");
}

#[test]
fn changing_predecessor_order_cancels_the_deferred_chain() {
    let (mut sim, entities) = scene(2, true, false);
    install_chain_request(&mut sim, entities[0]);
    assert!(sim.request_local_yield(entities[0], cell(1, 1), &[cell(0, 1), cell(1, 1)]));
    sim.install_movement_order(entities[2], vec![cell(3, 1)], false, OrderKind::Move);
    sim.advance_waiting_yields();
    assert!(sim.movement.waiting_yields.is_empty());
    assert!(
        sim.movement
            .units
            .get(entities[1].slot)
            .unwrap()
            .orders
            .is_empty()
    );
    assert_eq!(
        sim.movement
            .entity_leases(entities[1])
            .into_iter()
            .flatten()
            .count(),
        1
    );
}

#[test]
fn appending_an_order_keeps_the_front_chain() {
    let (mut sim, entities) = scene(2, true, false);
    install_chain_request(&mut sim, entities[0]);
    assert!(sim.request_local_yield(entities[0], cell(1, 1), &[cell(0, 1), cell(1, 1)]));
    sim.install_movement_order(entities[0], vec![cell(0, 1)], true, OrderKind::Move);
    sim.advance_waiting_yields();
    assert_eq!(sim.movement.waiting_yields.len(), 1);
}

#[test]
fn strict_diagonal_side_chain_keeps_the_actual_next_edge() {
    let compiled = engine_schema::compile_ini("strict-chain.ini", "[Pathfinding]\nScatterChainDepth=2\nCornerMode=Strict\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Ground\n").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..4)
        .map(|x| (cell(x, 1), terrain))
        .chain([(cell(0, 2), terrain), (cell(1, 2), terrain)])
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let commands: Vec<_> = (0..3)
        .map(|x| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(cell(x, 1)),
        })
        .collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    let from = engine_map::SurfaceNode {
        surface: engine_map::SurfaceId(0),
        cell: cell(0, 1),
    };
    let to = engine_map::SurfaceNode {
        surface: engine_map::SurfaceId(0),
        cell: cell(1, 2),
    };
    let blocked = engine_map::SurfaceNode {
        surface: engine_map::SurfaceId(0),
        cell: cell(1, 1),
    };
    sim.install_movement_order(entities[0], vec![to.cell], false, OrderKind::Move);
    let unit = sim.movement.units.get_mut(entities[0].slot).unwrap();
    if let Some(request) = unit.request.take() {
        sim.movement.requests.remove(&request);
    }
    unit.path.set_single_node(to);
    unit.set_straight(true);
    assert!(sim.request_directional_yield(
        entities[0],
        from,
        to,
        blocked,
        &[cell(0, 1), cell(0, 2), cell(1, 1), cell(1, 2)]
    ));
    sim.advance_waiting_yields();
    assert_eq!(sim.movement.waiting_yields.len(), 1);
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        if sim.entities.positions[entities[0].slot as usize].cell_floor() == to.cell {
            return;
        }
    }
    panic!("requester did not reach the legal diagonal destination");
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

#[test]
fn all_subcells_dispatch_independent_blocker_chains() {
    let (mut sim, entities) = scene(2, true, true);
    let template = sim.entities.templates[entities[1].slot as usize];
    let spawns: Vec<_> = (0..3)
        .map(|_| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(cell(2, 1)),
        })
        .collect();
    sim.step(&spawns).unwrap();
    install_chain_request(&mut sim, entities[0]);
    let mut forbidden = Vec::new();
    for x in 0..=2 {
        for y in 0..=2 {
            if (x, y) != (2, 1) {
                forbidden.push(cell(x, y));
            }
        }
    }
    forbidden.sort_unstable();
    assert!(sim.request_local_yield(entities[0], cell(1, 1), &forbidden));
    assert_eq!(sim.movement.waiting_yields.len(), 3);
    let mut destinations = Vec::new();
    for wait in &sim.movement.waiting_yields {
        let lease = sim
            .movement
            .units
            .get(wait.predecessors[0].unwrap().entity.slot)
            .unwrap()
            .reserved()
            .unwrap();
        assert!(!destinations.contains(&lease));
        destinations.push(lease);
    }
}

#[test]
fn whole_blocker_waits_for_every_shared_occupant() {
    let compiled = engine_schema::compile_ini("mixed-chain.ini", "[Pathfinding]\nScatterChainDepth=2\nScatterAllSubCells=true\n[Locomotor:Whole]\nMode=Ground\nSpeedPerTick=1\n[Locomotor:Shared]\nMode=Ground\nSpeedPerTick=1\n[Entity:Whole]\nLocomotor=Whole\n[Entity:Shared]\nLocomotor=Shared\nSubCellSlots=3\n").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..4).map(|x| (cell(x, 1), terrain)).collect()).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let whole = compiled.symbols.template("Whole").unwrap();
    let shared = compiled.symbols.template("Shared").unwrap();
    let commands: Vec<_> = [
        (whole, 0),
        (whole, 1),
        (shared, 2),
        (shared, 2),
        (shared, 2),
    ]
    .into_iter()
    .map(|(template, x)| Command::Spawn {
        template,
        house: HouseId(0),
        position: Position::at_cell_center(cell(x, 1)),
    })
    .collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    install_chain_request(&mut sim, entities[0]);
    assert!(sim.request_local_yield(entities[0], cell(1, 1), &[cell(0, 1), cell(1, 1)]));
    assert_eq!(sim.movement.waiting_yields.len(), 1);
    assert_eq!(
        sim.movement.waiting_yields[0]
            .predecessors
            .iter()
            .flatten()
            .count(),
        3
    );
    let leases: Vec<_> = entities[2..]
        .iter()
        .map(|entity| {
            sim.movement
                .units
                .get(entity.slot)
                .unwrap()
                .reserved()
                .unwrap()
        })
        .collect();
    assert!(leases[0] != leases[1] && leases[0] != leases[2] && leases[1] != leases[2]);
    for _ in 0..24 {
        sim.step(&[]).unwrap();
        if !sim
            .actual_ground_occupants(cell(1, 1))
            .contains(&Some(entities[1]))
        {
            return;
        }
    }
    panic!("whole blocker failed to enter the cleared shared cell");
}

#[test]
fn incomplete_shared_group_rolls_back_leases_and_empty_units() {
    let compiled = engine_schema::compile_ini("rollback-chain.ini", "[Pathfinding]\nScatterChainDepth=2\nScatterAllSubCells=true\n[Locomotor:Whole]\nMode=Ground\nSpeedPerTick=1\n[Locomotor:Shared]\nMode=Ground\nSpeedPerTick=1\n[Entity:Whole]\nLocomotor=Whole\n[Entity:Shared]\nLocomotor=Shared\nSubCellSlots=3\n").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..4).map(|x| (cell(x, 1), terrain)).collect()).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let whole = compiled.symbols.template("Whole").unwrap();
    let shared = compiled.symbols.template("Shared").unwrap();
    let commands: Vec<_> = [
        (whole, 0),
        (whole, 1),
        (shared, 2),
        (shared, 2),
        (shared, 2),
        (shared, 3),
        (shared, 3),
    ]
    .into_iter()
    .map(|(template, x)| Command::Spawn {
        template,
        house: HouseId(0),
        position: Position::at_cell_center(cell(x, 1)),
    })
    .collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    let mut existing = Unit {
        path: route::Route::Surface(VecDeque::new()),
        ..Unit::default()
    };
    existing.set_straight(true);
    sim.movement.units.insert(entities[2].slot, existing);
    let before = sim.state_hash();
    assert!(!sim.request_local_yield(entities[0], cell(1, 1), &[cell(0, 1), cell(1, 1)]));
    assert_eq!(sim.state_hash(), before);
    let existing = sim.movement.units.get(entities[2].slot).unwrap();
    assert!(matches!(existing.path, route::Route::Surface(_)) && existing.straight());
    assert!(
        entities[3..5]
            .iter()
            .all(|entity| sim.movement.units.get(entity.slot).is_none())
    );
    assert!(sim.movement.waiting_yields.is_empty());
}

#[test]
fn shared_blocker_waits_for_only_one_compatible_slot() {
    let (mut sim, entities) = scene(2, false, true);
    let template = sim.entities.templates[entities[1].slot as usize];
    let spawns: Vec<_> = (0..3)
        .map(|_| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(cell(2, 1)),
        })
        .collect();
    sim.step(&spawns).unwrap();
    install_chain_request(&mut sim, entities[0]);
    let mut forbidden = Vec::new();
    for x in 0..=2 {
        for y in 0..=2 {
            if (x, y) != (2, 1) {
                forbidden.push(cell(x, y));
            }
        }
    }
    forbidden.sort_unstable();
    assert!(sim.request_local_yield(entities[0], cell(1, 1), &forbidden));
    assert_eq!(sim.movement.waiting_yields.len(), 1);
    assert_eq!(
        sim.movement.waiting_yields[0]
            .predecessors
            .iter()
            .flatten()
            .count(),
        1
    );
    sim.advance_waiting_yields();
    assert_eq!(sim.movement.waiting_yields.len(), 1);
}

#[test]
fn shared_slot_tries_another_occupant_when_first_has_zero_speed() {
    let ini = "[Pathfinding]\nScatterChainDepth=2\nScatterAllSubCells=false\n[Locomotor:Whole]\nMode=Ground\nSpeedPerTick=1\n[Locomotor:Shared]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Whole\n[Entity:Ally]\nLocomotor=Shared\nSubCellSlots=3\n[Entity:Frozen]\nLocomotor=Shared\nSubCellSlots=3\nEvents=Freeze\n[Event:Freeze]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,MoveSpeed,0)\n";
    let compiled = engine_schema::compile_ini("shared-frozen.ini", ini).unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..4).map(|x| (cell(x, 1), terrain)).collect()).unwrap());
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
    let ally = compiled.symbols.template("Ally").unwrap();
    let frozen = compiled.symbols.template("Frozen").unwrap();
    let commands: Vec<_> = [(mover, 0), (ally, 1), (frozen, 2), (ally, 2), (ally, 2)]
        .into_iter()
        .map(|(template, x)| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(cell(x, 1)),
        })
        .collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    install_chain_request(&mut sim, entities[0]);
    assert!(sim.request_local_yield(entities[0], cell(1, 1), &[cell(0, 1), cell(1, 1)]));
    let wait = sim.movement.waiting_yields.first().unwrap();
    assert_eq!(wait.predecessors[0].unwrap().entity, entities[3]);
    assert!(!sim.movement.active.contains(entities[2].slot as usize));
}

#[test]
fn destroyed_predecessor_releases_the_waiting_destination() {
    let (mut sim, entities) = scene(2, true, false);
    install_chain_request(&mut sim, entities[0]);
    assert!(sim.request_local_yield(entities[0], cell(1, 1), &[cell(0, 1), cell(1, 1)]));
    let predecessor = sim.registry.id(entities[2]).unwrap();
    sim.step(&[Command::Despawn {
        entity: predecessor,
    }])
    .unwrap();
    assert!(sim.movement.waiting_yields.is_empty());
    assert!(
        sim.movement
            .units
            .get(entities[1].slot)
            .unwrap()
            .reserved()
            .is_some()
            || sim.movement.anchors[entities[1].slot as usize]
                .as_ref()
                .unwrap()
                .cell()
                == Some(cell(2, 1))
    );
}
