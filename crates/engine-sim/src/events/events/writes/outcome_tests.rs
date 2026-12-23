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
        target_surface: None,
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
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n\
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
                            ramp: 0,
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
        target_surface: None,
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
            burst_index: 0,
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
            burst_index: 0,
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

#[test]
fn surface_abilities_charge_and_cool_down_only_for_merged_state_changes() {
    use crate::{Command, HouseSetup, Position, ScopeTarget};
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use std::sync::Arc;

    for reverse in [false, true] {
        let effects = if reverse {
            "Eff_SetSurfaceSpan(Deck,false,Destroy),Eff_SetSurfaceSpan(Deck,true,Reject)"
        } else {
            "Eff_SetSurfaceSpan(Deck,true,Reject),Eff_SetSurfaceSpan(Deck,false,Destroy)"
        };
        let ini = format!(
            "\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=1,0\nTo=1,0\nHeight=1\nLandType=Clear\n\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Caster]\nAbilities=Open,Close,Mixed\n\
[Ability:Open]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Money(10)\nCooldown=4\nEffects=Eff_SetSurfaceSpan(Deck,true,Reject)\n\
[Ability:Close]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Money(10)\nCooldown=4\nEffects=Eff_SetSurfaceSpan(Deck,false,Reject)\n\
[Ability:Mixed]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Money(10)\nCooldown=4\nEffects={effects}\n"
        );
        let compiled = engine_schema::compile_ini("surface-ability.ini", &ini).unwrap();
        let template = compiled.symbols.template("Caster").unwrap();
        let open = compiled.symbols.ability("Open").unwrap();
        let close = compiled.symbols.ability("Close").unwrap();
        let mixed = compiled.symbols.ability("Mixed").unwrap();
        let money = compiled.symbols.counter("Money").unwrap();
        let span = engine_schema::SurfaceSpanId(0);
        let map = Arc::new(
            StaticMap::from_cells(
                (0..3)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                land_type: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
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
        sim.step(&[Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
        }])
        .unwrap();
        let caster = sim.entities().next().unwrap();
        let request = |ability| Command::RequestAbility {
            house: HouseId(0),
            caster: caster.into(),
            ability,
        };
        let balance = |sim: &Sim| sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap();
        assert!(sim.surface_passability.span_enabled(span));
        // An initially enabled span: a repeated repair cannot consume resources or cooldown.
        sim.step(&[request(open)]).unwrap();
        assert_eq!(balance(&sim), 100);
        assert_eq!(sim.ability_cooldown_until(caster, open), None);
        assert!(sim.surface_passability.span_enabled(span));
        // The merged true/false writes close once, independent of effect order.
        sim.step(&[request(mixed)]).unwrap();
        assert_eq!(balance(&sim), 90);
        assert!(sim.ability_cooldown_until(caster, mixed).is_some());
        assert!(!sim.surface_passability.span_enabled(span));
        // The close ability has no prior cooldown; a repeated close must not start one.
        sim.step(&[request(close)]).unwrap();
        assert_eq!(balance(&sim), 90);
        assert_eq!(sim.ability_cooldown_until(caster, close), None);
        assert!(!sim.surface_passability.span_enabled(span));
        // Real repair still works immediately, proving the earlier no-op did not cool it down.
        sim.step(&[request(open)]).unwrap();
        assert_eq!(balance(&sim), 80);
        assert!(sim.ability_cooldown_until(caster, open).is_some());
        assert!(sim.surface_passability.span_enabled(span));
        // A real close still works immediately after its no-op.
        sim.step(&[request(close)]).unwrap();
        assert_eq!(balance(&sim), 70);
        assert!(sim.ability_cooldown_until(caster, close).is_some());
        assert!(!sim.surface_passability.span_enabled(span));
        // After cooldown, the combined write remains a no-op because disable wins.
        for _ in 0..5 {
            sim.step(&[]).unwrap();
        }
        let before = sim.ability_cooldown_until(caster, mixed);
        sim.step(&[request(mixed)]).unwrap();
        assert_eq!(balance(&sim), 70);
        assert_eq!(sim.ability_cooldown_until(caster, mixed), before);
        assert!(!sim.surface_passability.span_enabled(span));
    }
}
