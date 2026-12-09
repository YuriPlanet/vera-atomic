// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, OperationId, Position, Sim};

#[test]
fn receipt_is_exact_and_observation_follows_the_live_order() {
    let compiled = compile_ini(
        "research-target.ini",
        include_str!("../fixtures/unified_research_target.ini"),
    )
    .unwrap();
    let lab = compiled.symbols.template("Lab").unwrap();
    let ability = compiled.symbols.ability("Research").unwrap();
    let manager = compiled.rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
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
            side: 0,
            alliance: 1,
        },
    ];
    let mut observed =
        Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    let mut plain = Sim::try_new_on_map(compiled.rules, houses, map).unwrap();
    let spawn = [Command::Spawn {
        template: lab,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }];
    observed.step(&spawn).unwrap();
    plain.step(&spawn).unwrap();
    let caster = observed.entities().next().unwrap();
    let request = |house| Command::RequestAbility {
        house: HouseId(house),
        caster,
        ability,
    };
    let commands = [request(1), request(0)];
    assert_eq!(
        observed.step_with_ability_receipt(&commands).unwrap().1,
        None
    );
    plain.step(&commands).unwrap();
    assert_eq!(observed.state_hash(), plain.state_hash());
    let first = observed.house_production_queue(HouseId(0), manager)[0].id;
    let operation = OperationId::HouseProduction {
        manager,
        order: first,
    };
    let view = observed
        .observe_production_operation(HouseId(0), operation)
        .unwrap();
    assert_eq!(view.ability, ability);
    assert!(
        observed
            .observe_production_operation(HouseId(1), operation)
            .is_none()
    );
    for _ in 0..4 {
        if observed
            .observe_production_operation(HouseId(0), operation)
            .unwrap()
            .cast
            .is_some()
        {
            break;
        }
        observed.step(&[]).unwrap();
        plain.step(&[]).unwrap();
    }
    let cast = observed
        .cast_sessions(caster)
        .into_iter()
        .next()
        .unwrap()
        .id;
    assert_eq!(
        observed
            .observe_production_operation(HouseId(0), operation)
            .unwrap()
            .cast,
        Some((caster, cast))
    );
    assert_eq!(observed.state_hash(), plain.state_hash());
    let cancel = [Command::CancelOperation {
        house: HouseId(0),
        operation,
    }];
    observed.step(&cancel).unwrap();
    plain.step(&cancel).unwrap();
    assert!(
        observed
            .observe_production_operation(HouseId(0), operation)
            .is_none()
    );
    assert_eq!(observed.state_hash(), plain.state_hash());
    let (_, admitted) = observed.step_with_ability_receipt(&[request(0)]).unwrap();
    let order = observed.house_production_queue(HouseId(0), manager)[0].id;
    assert_eq!(
        admitted,
        Some(OperationId::HouseProduction { manager, order })
    );
}

#[test]
fn direct_receipt_survives_cancellation_in_the_same_frame() {
    let compiled = compile_ini(
        "direct.ini",
        "[Entity:Caster]\nAbilities=Pulse\n[Ability:Pulse]\nTriggerMode=Active\nChargeTime=3\n",
    )
    .unwrap();
    let template = compiled.symbols.template("Caster").unwrap();
    let ability = compiled.symbols.ability("Pulse").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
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
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let caster = sim.entities().next().unwrap();
    let operation = OperationId::EntityCast {
        entity: caster,
        cast: engine_sim::CastId(0),
    };
    let commands = [
        Command::RequestAbility {
            house: HouseId(0),
            caster,
            ability,
        },
        Command::CancelOperation {
            house: HouseId(0),
            operation,
        },
    ];
    assert_eq!(
        sim.step_with_ability_receipt(&commands).unwrap().1,
        Some(operation)
    );
    assert!(sim.cast_sessions(caster).into_iter().next().is_none());
}
