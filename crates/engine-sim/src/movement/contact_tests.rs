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

#[test]
fn contact_charges_attachment_validation_after_cheap_rejections() {
    let ini = "[Tag:Target]\n[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nCrushTags=Target\n\
[Entity:Mover]\nLocomotor=Track\nEvents=Touch\n\
[Entity:Victim]\nTags=Target\n[Entity:Other]\n\
[Entity:Child]\nAttachment.Offset=Offset3(0,0,0)\nEvents=Attach\n\
[SearchArea:FindHost]\nRadius=2\nIndexTag=Mover\n\
[Event:Attach]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,FindHost,Mount)\n\
[Effect:Mount]\nOp=Eff_AttachEntity(Self,Target)\n\
[Event:Touch]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n";
    let compiled = engine_schema::compile_ini("attachment-contact.ini", ini).unwrap();
    let terrain = engine_map::TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = std::sync::Arc::new(
        StaticMap::from_cells(
            (0..2)
                .flat_map(|y| (0..3).map(move |x| (CellCoord { x, y }, terrain)))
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
    let command = |name, house, x, y| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position::at_cell_center(CellCoord { x, y }),
    };
    sim.step(&[
        command("Mover", 0, 0, 0),
        command("Victim", 1, 1, 0),
        command("Other", 1, 2, 0),
        command("Child", 0, 0, 1),
    ])
    .unwrap();
    let mover = sim
        .registry
        .get(
            sim.entities()
                .find(|&id| sim.template(id) == compiled.symbols.template("Mover"))
                .unwrap(),
        )
        .unwrap();
    assert_eq!(sim.attachment_children(mover).len(), 1);
    let mut cheap = 1;
    assert_eq!(
        sim.contact_candidate_fresh(mover, CellCoord { x: 2, y: 0 }, &mut cheap),
        Ok(None)
    );
    assert_eq!(cheap, 0, "a tag rejection must not scan attachments");
    let mut insufficient = 2;
    assert_eq!(
        sim.contact_candidate_fresh(mover, CellCoord { x: 1, y: 0 }, &mut insufficient),
        Err(())
    );
    let mut sufficient = 3;
    assert!(
        sim.contact_candidate_fresh(mover, CellCoord { x: 1, y: 0 }, &mut sufficient)
            .unwrap()
            .is_some()
    );
    assert_eq!(sufficient, 0);
    sim.install_movement_order(
        mover,
        vec![CellCoord { x: 2, y: 0 }],
        false,
        OrderKind::Move,
    );
    let unit = sim.movement.units.get_mut(mover.slot).unwrap();
    let request = unit.request.take().unwrap();
    unit.path.push_back(CellCoord { x: 1, y: 0 });
    sim.movement.requests.remove(&request);
    for _ in 0..RETRY_LIMIT {
        sim.plan_motion_with_contact_limit(2);
        let deltas = std::mem::take(&mut sim.movement.deltas);
        for delta in deltas {
            sim.commit_motion(delta);
        }
    }
    assert_eq!(sim.movement.units.get(mover.slot).unwrap().replans, 1);
    assert!(
        sim.movement
            .units
            .get(mover.slot)
            .unwrap()
            .request
            .is_some()
    );
}

#[test]
fn discovery_exhaustion_does_not_consume_the_dispatch_allowance() {
    let ini = "[Tag:Target]\n[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nCrushTags=Target\n\
[Entity:Mover]\nLocomotor=Track\nEvents=Touch\n\
[Entity:Victim]\nTags=Target\n[Event:Touch]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n";
    let compiled = engine_schema::compile_ini("contact-discovery.ini", ini).unwrap();
    let terrain = engine_map::TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = std::sync::Arc::new(
        StaticMap::from_cells(
            (0..2)
                .flat_map(|y| (0..3).map(move |x| (CellCoord { x, y }, terrain)))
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
    let spawn = |name, house, x, y| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position::at_cell_center(CellCoord { x, y }),
    };
    sim.step(&[
        spawn("Mover", 0, 0, 0),
        spawn("Victim", 1, 1, 0),
        spawn("Mover", 0, 0, 1),
        spawn("Victim", 1, 1, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for (mover, y) in [(ids[0], 0), (ids[2], 1)] {
        let handle = sim.registry.get(mover).unwrap();
        sim.install_movement_order(handle, vec![CellCoord { x: 2, y }], false, OrderKind::Move);
        let unit = sim.movement.units.get_mut(handle.slot).unwrap();
        let request = unit.request.take().unwrap();
        unit.path.push_back(CellCoord { x: 1, y });
        sim.movement.requests.remove(&request);
    }
    assert_eq!(sim.plan_motion_with_contact_limit(1), 1);
    let deltas = std::mem::take(&mut sim.movement.deltas);
    for &delta in &deltas {
        sim.commit_motion(delta);
    }
    let mut budget = CONTACT_WORK_PER_FRAME;
    for delta in deltas {
        if let MotionAction::Contact { target, cell } = delta.action {
            sim.dispatch_contact::<false>(
                delta.entity,
                target,
                cell,
                &mut budget,
                &mut 0,
                &mut false,
            );
        }
    }
    assert!(
        !sim.is_alive(ids[1]),
        "the accepted first contact must commit"
    );
    assert!(
        sim.is_alive(ids[3]),
        "the deferred contact must not commit early"
    );
    sim.step(&[]).unwrap();
    assert!(
        !sim.is_alive(ids[3]),
        "the deferred contact must progress next frame"
    );
}

#[test]
fn repeated_partial_discovery_exhaustion_replans_instead_of_stalling_forever() {
    let ini = "[Tag:Target]\n[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nCrushTags=Target\n\
[Entity:Mover]\nLocomotor=Track\nCounters=Hits\nEvents=Touch\n\
[Entity:Victim]\nTags=Target\n[Entity:Child]\nAttachment.Offset=Offset3(0,0,0)\nEvents=Attach\n\
[SearchArea:FindHost]\nRadius=2\nIndexTag=Mover\n\
[Event:Attach]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,FindHost,Mount)\n\
[Effect:Mount]\nOp=Eff_AttachEntity(Self,Target)\n\
[Event:Touch]\nEvent=OnContact\nEffect=Eff_AddCounter(Self,Hits,1)\n";
    let compiled = engine_schema::compile_ini("partial-contact.ini", ini).unwrap();
    let terrain = engine_map::TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = std::sync::Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| (0..3).map(move |x| (CellCoord { x, y }, terrain)))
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
    let spawn = |name, house, x, y| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position::at_cell_center(CellCoord { x, y }),
    };
    sim.step(&[
        spawn("Mover", 0, 0, 0),
        spawn("Victim", 1, 1, 0),
        spawn("Mover", 0, 0, 2),
        spawn("Victim", 1, 1, 2),
        spawn("Child", 0, 0, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let first = sim.registry.get(ids[0]).unwrap();
    let first_target = sim.registry.get(ids[1]).unwrap();
    let later = sim.registry.get(ids[2]).unwrap();
    assert_eq!(sim.attachment_children(first).len(), 1);
    for (mover, y) in [(first, 0), (later, 2)] {
        sim.install_movement_order(mover, vec![CellCoord { x: 2, y }], false, OrderKind::Move);
        let unit = sim.movement.units.get_mut(mover.slot).unwrap();
        let request = unit.request.take().unwrap();
        unit.path.push_back(CellCoord { x: 1, y });
        sim.movement.requests.remove(&request);
    }
    let mut full_budget = CONTACT_WORK_PER_FRAME;
    sim.dispatch_contact::<false>(
        first,
        first_target,
        CellCoord { x: 1, y: 0 },
        &mut full_budget,
        &mut 0,
        &mut false,
    );
    for _ in 0..RETRY_LIMIT {
        assert_eq!(sim.plan_motion_with_contact_limit(2), 2);
        let deltas = std::mem::take(&mut sim.movement.deltas);
        assert!(
            deltas.iter().any(|delta| delta.entity == later
                && matches!(delta.action, MotionAction::ContactDeferred))
        );
        for delta in deltas {
            sim.commit_motion(delta);
        }
    }
    assert_eq!(sim.movement.units.get(later.slot).unwrap().replans, 1);
    assert!(
        sim.movement
            .units
            .get(later.slot)
            .unwrap()
            .request
            .is_some()
    );
}
