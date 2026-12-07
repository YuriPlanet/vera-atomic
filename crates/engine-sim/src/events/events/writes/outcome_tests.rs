// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn exhausted_derived_budget_rejects_outcome_before_any_commit() {
    let compiled = engine_schema::compile_ini("outcome-budget.ini", "[Entity:Unused]\n").unwrap();
    let sim = Sim::new(compiled.rules, 1);
    let house = HouseId(0);
    let event = Event {
        bucket: None,
        subject: SlotTarget::House(house),
        source: None,
        caster_house: None,
        target: None,
        target_cell: None,
        depth: 0,
        sequence_parent: None,
    };
    let rule = EffectOrigin::Event(EventId(0));
    let mut writes = vec![PendingWrite {
        target: SlotTarget::House(house),
        op: Write::HouseOutcome(crate::HouseOutcome::Defeated),
        rule,
        event,
        damage_origin: None,
    }];
    let before = sim.state_hash();
    let mut budget = DerivedBudget::new(0, MAX_DERIVED_EVENTS, 0);
    assert!(matches!(
        sim.prepare_writes(&mut writes, &mut budget, None),
        Err((_, DiagnosticKind::EventLimit))
    ));
    assert_eq!(sim.house_outcome(house), Some(crate::HouseOutcome::Active));
    assert_eq!(sim.state_hash(), before);
}

#[test]
fn prepared_surface_move_ignores_occupants_on_other_surfaces() {
    use crate::{HouseSetup, InitialEntitySpawn, InitialScene};
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use std::sync::Arc;
    let compiled = engine_schema::compile_ini(
        "surface-move.ini",
        "\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=3,0\nHeight=1\nLandType=Clear\n\
[Locomotor:Drive]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Unit]\nLocomotor=Drive\n",
    )
    .unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let scene = InitialScene {
        spawns: vec![
            InitialEntitySpawn {
                cell: CellCoord { x: 0, y: 0 },
                template,
                house: HouseId(0),
                surface_id: 7,
                facing: 0,
                health_override: None,
            },
            InitialEntitySpawn {
                cell: CellCoord { x: 2, y: 0 },
                template,
                house: HouseId(1),
                surface_id: 0,
                facing: 0,
                health_override: None,
            },
        ],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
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
        &scene,
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let actor = sim.registry.get(ids[0]).unwrap();
    let event = Event {
        bucket: None,
        subject: SlotTarget::Entity(actor),
        source: Some(actor),
        target: None,
        caster_house: Some(HouseId(0)),
        target_cell: None,
        depth: 0,
        sequence_parent: None,
    };
    let target = CellCoord { x: 2, y: 0 };
    let mut writes = vec![PendingWrite {
        target: SlotTarget::Entity(actor),
        op: Write::Move(target),
        rule: EffectOrigin::Event(EventId(0)),
        event,
        damage_origin: None,
    }];
    let before = sim.state_hash();
    let prepared = sim
        .prepare_writes(&mut writes, &mut DerivedBudget::new(0, 0, 0), None)
        .unwrap_or_else(|(_, kind)| panic!("preflight failed: {kind:?}"));
    assert_eq!(sim.state_hash(), before);
    assert!(matches!(writes[0].op, Write::Move(cell) if cell == target));
    let mut authorized = sim.authorize_prepared_writes(prepared);
    sim.commit_writes::<false>(
        &writes,
        &mut authorized,
        EventContext {
            event,
            firepower: None,
        },
        &mut Vec::new(),
        &mut ChainProgress::default(),
    );
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    let upper = sim.spatial_pose(ids[0]).unwrap();
    let lower = sim.spatial_pose(ids[1]).unwrap();
    assert_eq!((upper.surface_id, upper.position.cell_floor()), (7, target));
    assert_eq!((lower.surface_id, lower.position.cell_floor()), (0, target));

    // Two same-coordinate destination claims on different planes are independent.
    let other = sim.registry.get(ids[1]).unwrap();
    let other_event = Event {
        subject: SlotTarget::Entity(other),
        source: Some(other),
        caster_house: Some(HouseId(1)),
        ..event
    };
    let target = CellCoord { x: 3, y: 0 };
    let mut simultaneous = vec![
        PendingWrite {
            target: SlotTarget::Entity(actor),
            op: Write::Move(target),
            rule: EffectOrigin::Event(EventId(0)),
            event,
            damage_origin: None,
        },
        PendingWrite {
            target: SlotTarget::Entity(other),
            op: Write::Move(target),
            rule: EffectOrigin::Event(EventId(0)),
            event: other_event,
            damage_origin: None,
        },
    ];
    let before = sim.state_hash();
    let prepared = sim
        .prepare_writes(&mut simultaneous, &mut DerivedBudget::new(0, 0, 0), None)
        .unwrap_or_else(|(_, kind)| panic!("simultaneous preflight failed: {kind:?}"));
    assert_eq!(sim.state_hash(), before);
    assert!(
        simultaneous
            .iter()
            .all(|write| matches!(write.op, Write::Move(cell) if cell == target))
    );
    let mut authorized = sim.authorize_prepared_writes(prepared);
    sim.commit_writes::<false>(
        &simultaneous,
        &mut authorized,
        EventContext {
            event,
            firepower: None,
        },
        &mut Vec::new(),
        &mut ChainProgress::default(),
    );
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    let upper = sim.spatial_pose(ids[0]).unwrap();
    let lower = sim.spatial_pose(ids[1]).unwrap();
    assert_eq!((upper.surface_id, upper.position.cell_floor()), (7, target));
    assert_eq!((lower.surface_id, lower.position.cell_floor()), (0, target));
}
