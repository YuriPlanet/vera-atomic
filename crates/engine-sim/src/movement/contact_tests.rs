// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn fused_or_exhausted_contact_is_not_consumed_before_dispatch() {
    let ini = "[Tag:Target]\n[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
        [Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nCrushTags=Target\n\
        [Entity:Mover]\nLocomotor=Track\nCounters=Hits\nEvents=Touch\n\
        [Entity:Victim]\nTags=Target\n\
        [Event:Touch]\nEvent=OnContact\nEffect=Eff_AddCounter(Self,Hits,1)\n";
    let compiled = engine_schema::compile_ini("contact-budget.ini", ini).unwrap();
    let mover_type = compiled.symbols.template("Mover").unwrap();
    let victim_type = compiled.symbols.template("Victim").unwrap();
    let hits = compiled.symbols.counter("Hits").unwrap();
    let terrain = engine_map::TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = std::sync::Arc::new(
        StaticMap::from_cells((0..3).map(|x| (CellCoord { x, y: 0 }, terrain)).collect()).unwrap(),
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
            template: mover_type,
            house: HouseId(0),
            position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
        },
        Command::Spawn {
            template: victim_type,
            house: HouseId(1),
            position: Position::at_cell_center(CellCoord { x: 1, y: 0 }),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let mover = sim.registry.get(ids[0]).unwrap();
    let victim = sim.registry.get(ids[1]).unwrap();
    sim.install_movement_order(
        mover,
        vec![CellCoord { x: 2, y: 0 }],
        false,
        OrderKind::Move,
    );
    let cell = CellCoord { x: 1, y: 0 };
    let mut budget = CONTACT_WORK_PER_FRAME;
    sim.dispatch_contact::<false>(mover, victim, cell, &mut budget, &mut 0, &mut true);
    assert_eq!(
        sim.movement.units.get(mover.slot).unwrap().last_contact,
        None
    );
    sim.dispatch_contact::<false>(mover, victim, cell, &mut 0, &mut 0, &mut false);
    assert_eq!(
        sim.movement.units.get(mover.slot).unwrap().last_contact,
        None
    );
    assert!(
        sim.movement_diagnostics()
            .iter()
            .any(|d| d.kind == MovementDiagnosticKind::ContactBudget)
    );
    sim.dispatch_contact::<false>(mover, victim, cell, &mut budget, &mut 0, &mut false);
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), hits), Some(1));
}
