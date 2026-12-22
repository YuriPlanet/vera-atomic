// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn contact_candidates_and_dispatch_isolate_stacked_surfaces() {
    let ini = "[Pathfinding]\nPassageRules=Rule(Any,Target,Enemy,Any,Prospective(1))\n[Tag:Target]\n[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
        [Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n\
        [Entity:Mover]\nLocomotor=Track\nCounters=Hits\nEvents=Touch\n\
        [Entity:Victim]\nTags=Target\n\
        [Event:Touch]\nEvent=OnContact\nEffect=Eff_AddCounter(Self,Hits,1)\n";
    let compiled = engine_schema::compile_ini("surface-contact.ini", ini).unwrap();
    let mover_type = compiled.symbols.template("Mover").unwrap();
    let victim_type = compiled.symbols.template("Victim").unwrap();
    let hits = compiled.symbols.counter("Hits").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cell = CellCoord { x: 1, y: 0 };
    let ground = SurfaceNode {
        surface: SurfaceId(0),
        cell,
    };
    let deck = SurfaceNode {
        surface: SurfaceId(7),
        cell,
    };
    let map = StaticMap::from_cells((0..3).map(|x| (CellCoord { x, y: 0 }, terrain)).collect())
        .unwrap()
        .with_topology(
            vec![engine_map::SurfaceCell {
                node: deck,
                terrain,
            }],
            Vec::new(),
        )
        .unwrap();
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
        std::sync::Arc::new(map),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: mover_type,
            house: HouseId(0),
            position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
        },
        Command::Spawn {
            template: victim_type,
            house: HouseId(1),
            position: Position::at_cell_center(cell),
        },
        Command::SpawnOnSurface {
            template: victim_type,
            house: HouseId(1),
            position: Position::at_cell_center(cell),
            surface_id: 7,
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let mover = sim.registry.get(ids[0]).unwrap();
    let lower = sim.registry.get(ids[1]).unwrap();
    let upper = sim.registry.get(ids[2]).unwrap();
    let lower_targets = sim
        .contact_candidates_node(mover, ground, &mut 100)
        .unwrap()
        .unwrap();
    let upper_targets = sim
        .contact_candidates_node(mover, deck, &mut 100)
        .unwrap()
        .unwrap();
    assert_eq!(lower_targets.iter().copied().collect::<Vec<_>>(), [lower]);
    assert_eq!(upper_targets.iter().copied().collect::<Vec<_>>(), [upper]);
    sim.dispatch_contact_node::<false>(
        mover,
        upper_targets,
        (deck, false),
        &mut 100,
        &mut 0,
        &mut false,
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), hits), Some(0));
    sim.dispatch_contact_node::<false>(
        mover,
        lower_targets,
        (ground, false),
        &mut 100,
        &mut 0,
        &mut false,
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), hits), Some(1));
    assert!(sim.has_attempted_contact_node(mover, ground, lower));
    assert!(!sim.has_attempted_contact_node(mover, deck, lower));
}

#[test]
fn occupied_link_target_rechecks_heading_before_dispatch() {
    let ini = "[Pathfinding]\nPassageRules=Rule(Any,Target,Enemy,Any,Prospective(1))\n[Tag:Target]\n[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
        [Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n\
        [Entity:Mover]\nLocomotor=Track\nCounters=Hits\nEvents=Touch\n\
        [Entity:Victim]\nTags=Target\n\
        [Event:Touch]\nEvent=OnContact\nEffect=Eff_AddCounter(Self,Hits,1)\n";
    let compiled = engine_schema::compile_ini("surface-link-contact.ini", ini).unwrap();
    let mover_type = compiled.symbols.template("Mover").unwrap();
    let victim_type = compiled.symbols.template("Victim").unwrap();
    let hits = compiled.symbols.counter("Hits").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let origin = SurfaceNode {
        surface: SurfaceId(0),
        cell: CellCoord { x: 0, y: 0 },
    };
    let destination = SurfaceNode {
        surface: SurfaceId(7),
        cell: CellCoord { x: 1, y: 0 },
    };
    let map = StaticMap::from_cells((0..2).map(|x| (CellCoord { x, y: 0 }, terrain)).collect())
        .unwrap()
        .with_topology(
            vec![engine_map::SurfaceCell {
                node: destination,
                terrain,
            }],
            vec![engine_map::SurfaceLink {
                from: origin,
                to: destination,
                entry_mask: 1,
                transit_ticks: 0,
            }],
        )
        .unwrap();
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
        std::sync::Arc::new(map),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: mover_type,
            house: HouseId(0),
            position: Position::at_cell_center(origin.cell),
        },
        Command::SpawnOnSurface {
            template: victim_type,
            house: HouseId(1),
            position: Position::at_cell_center(destination.cell),
            surface_id: 7,
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let mover = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    sim.install_movement_order(mover, vec![destination.cell], false, OrderKind::Move);
    let unit = sim.movement.units.get_mut(mover.slot).unwrap();
    unit.path = route::Route::Surface(std::collections::VecDeque::from([
        crate::search::SurfacePathStep {
            node: destination,
            via_link: true,
        },
    ]));
    unit.entry_heading = Some(2);
    let targets = sim
        .contact_candidates_node(mover, destination, &mut 100)
        .unwrap()
        .unwrap();
    sim.dispatch_contact_node::<false>(
        mover,
        targets,
        (destination, true),
        &mut 100,
        &mut 0,
        &mut false,
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), hits), Some(0));
    assert!(!sim.has_attempted_contact_node(mover, destination, target));
    sim.movement
        .units
        .get_mut(mover.slot)
        .unwrap()
        .entry_heading = Some(0);
    sim.movement.units.get_mut(mover.slot).unwrap().path.clear();
    sim.dispatch_contact_node::<false>(
        mover,
        targets,
        (destination, true),
        &mut 100,
        &mut 0,
        &mut false,
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), hits), Some(0));
    sim.movement.units.get_mut(mover.slot).unwrap().path =
        route::Route::Surface(std::collections::VecDeque::from([
            crate::search::SurfacePathStep {
                node: destination,
                via_link: true,
            },
        ]));
    sim.dispatch_contact_node::<false>(
        mover,
        targets,
        (destination, true),
        &mut 100,
        &mut 0,
        &mut false,
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), hits), Some(1));
    assert!(sim.has_attempted_contact_node(mover, destination, target));
}
