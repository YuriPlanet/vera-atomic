// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn owner_and_transform_move_live_capacity_to_current_identity() {
    let ini = limited(1)
        .replace(
            "Abilities=BuildA,BuildB,BuildDead",
            "Abilities=BuildA,BuildB,BuildDead,Transfer",
        )
        .replace("[Entity:UnitA]", "[Entity:UnitA]\nAbilities=Change")
        + "\n[Ability:Transfer]\nTriggerMode=Active\nCastSteps=Take\n[CastStep:Take]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse)\n[Ability:Change]\nTriggerMode=Active\nEffects=Eff_TransformEntity(Self,UnitB)\n";
    let c = compile_ini("limit.ini", &ini).unwrap();
    let mut s = scenario_from(&ini);
    s.sim
        .step(&[
            spawn(s.factory, 0, 1, 1),
            spawn(s.factory, 1, 5, 5),
            spawn(s.unit_a, 0, 3, 3),
        ])
        .unwrap();
    let ids: Vec<_> = s.sim.entities().collect();
    let slots = |sim: &Sim| {
        [0usize, 1].map(|i| {
            sim.observe_production_batch_capacity(HouseId(i as u32), ids[i], s.abilities[0])
                .unwrap()
        })
    };
    assert_eq!(slots(&s.sim), [0, 1]);
    s.sim
        .step(&[request(1, ids[1], c.symbols.ability("Transfer").unwrap())])
        .unwrap();
    let cast = s.sim.cast_sessions(ids[1])[0].id;
    s.sim
        .step(&[Command::SelectAbilityTarget {
            house: HouseId(1),
            caster: ids[1],
            cast,
            target: engine_sim::AbilityTarget::Entity(ids[2]),
        }])
        .unwrap();
    assert_eq!(slots(&s.sim), [1, 0]);
    s.sim
        .step(&[request(1, ids[2], c.symbols.ability("Change").unwrap())])
        .unwrap();
    assert!(unit(&s, s.unit_b).is_some());
    assert_eq!(slots(&s.sim), [1, 1]);
}

#[test]
fn burst_reserves_remaining_products_and_releases_unfinished_shots() {
    let ini = limited(3).replace(
        "ProduceEntity=UnitA",
        "ProduceEntity=UnitA\nBurst=2\nBurstDelay=5",
    );
    let mut s = scenario_from(&ini);
    s.sim.step(&[spawn(s.factory, 0, 1, 1)]).unwrap();
    let factory = unit(&s, s.factory).unwrap();
    let train = s.abilities[0];
    let slots = |sim: &Sim| {
        sim.observe_production_batch_capacity(HouseId(0), factory, train)
            .unwrap()
    };
    assert_eq!(slots(&s.sim), 1);
    s.sim.step(&[request(0, factory, train)]).unwrap();
    let order = s.sim.production_queue(factory)[0].id;
    for _ in 0..3 {
        s.sim.step(&[]).unwrap();
    }
    assert!(unit(&s, s.unit_a).is_some());
    assert_eq!(slots(&s.sim), 0);
    s.sim
        .step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: engine_sim::OperationId::EntityProduction {
                entity: factory,
                order,
            },
        }])
        .unwrap();
    assert_eq!(slots(&s.sim), 1);
}

use engine_schema::vrules::{StripMode, export_runtime_rules, read_runtime_rules};

fn limited(n: u16) -> String {
    include_str!("../fixtures/production.ini").replace(
        "[Entity:UnitA]",
        &format!("[Entity:UnitA]\nProductionLimit={n}"),
    )
}

#[test]
fn placement_requirement_is_explicit_and_survives_stripping() {
    let ini = limited(1).replace(
        "[Entity:Factory]",
        "[Entity:Factory]\nProductionRequiresPlacement=yes",
    );
    assert!(compile_ini("factory.ini", &ini).is_err());
    let ini = ini.replace(
        "[Entity:Factory]",
        "[Entity:Factory]\nBlueprint=yes\nFootprint=Rect(1,1)",
    );
    let compiled = compile_ini("factory.ini", &ini).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let bytes = export_runtime_rules(&compiled, StripMode::All).unwrap();
    let loaded = read_runtime_rules(&bytes).unwrap();
    assert!(loaded.rules.entities[factory.0 as usize].production_requires_placement);
}

#[test]
fn direct_cast_and_queue_share_one_reservation_until_cancelled() {
    let ini = limited(1).replace(
        "Abilities=BuildA,BuildB,BuildDead",
        "Abilities=BuildA,BuildB,BuildDead,Summon",
    ) + "\n[Ability:Summon]\nTriggerMode=Active\nCastSteps=Site\nProduceEntity=UnitA\nCostMode=Prepay\nCost=Money(100)\n[CastStep:Site]\nInput=Cell\n";
    let mut s = scenario_from(&ini);
    s.sim
        .step(&[spawn(s.factory, 0, 1, 1), spawn(s.factory, 0, 5, 5)])
        .unwrap();
    let ids: Vec<_> = s.sim.entities().collect();
    let (a, b) = (ids[0], ids[1]);
    let (train, summon) = (s.abilities[0], s.abilities[3]);
    let house = HouseId(0);
    s.sim
        .step(&[request(0, a, summon), request(0, b, train)])
        .unwrap();
    assert_eq!(balance(&s, 0), 150);
    assert!(s.sim.production_queue(b).is_empty());
    let cast = s.sim.cast_sessions(a)[0].id;
    s.sim
        .step(&[
            Command::CancelOperation {
                house,
                operation: engine_sim::OperationId::EntityCast { entity: a, cast },
            },
            request(0, b, train),
        ])
        .unwrap();
    assert_eq!(s.sim.production_queue(b).len(), 1);
    assert!(s.sim.observe_ability(house, a, summon).unwrap().busy);
    let before = balance(&s, 0);
    s.sim.step(&[request(0, a, summon)]).unwrap();
    assert!(s.sim.cast_sessions(a).is_empty());
    assert_eq!(balance(&s, 0), before);
}

#[test]
fn validates_and_roundtrips_product_limits() {
    for n in [0, 20001, u16::MAX] {
        assert!(compile_ini("limit.ini", &limited(n)).is_err());
    }
    for n in [1, 20000] {
        let c = compile_ini("limit.ini", &limited(n)).unwrap();
        let bytes = export_runtime_rules(&c, StripMode::All).unwrap();
        let loaded = read_runtime_rules(&bytes).unwrap();
        let id = c.symbols.template("UnitA").unwrap();
        assert_eq!(
            loaded.rules.entities[id.0 as usize].production_limit,
            Some(n)
        );
    }
}

#[test]
fn concurrent_factories_share_capacity_and_release_it_exactly_once() {
    let mut s = scenario_from(&limited(1));
    s.sim
        .step(&[
            spawn(s.factory, 0, 1, 1),
            spawn(s.factory, 0, 3, 3),
            spawn(s.factory, 1, 5, 5),
        ])
        .unwrap();
    let ids: Vec<_> = s.sim.entities().collect();
    let (a, b, enemy) = (ids[0], ids[1], ids[2]);
    let train = s.abilities[0];
    let house = HouseId(0);
    assert_eq!(
        s.sim.observe_production_batch_capacity(house, a, train),
        Ok(1)
    );
    s.sim
        .step(&[
            request(0, a, train),
            request(0, b, train),
            request(1, enemy, train),
        ])
        .unwrap();
    assert_eq!((balance(&s, 0), balance(&s, 1)), (150, 150));
    assert!(s.sim.production_queue(b).is_empty());
    assert_eq!(
        s.sim.observe_production_denial(house, b, train, &mut 100),
        Ok(Some(ProductionDiagnosticKind::ProductLimit))
    );
    assert!(
        !s.sim
            .observe_production_admission(house, b, train, &mut 100)
            .unwrap()
    );
    assert!(
        s.sim
            .production_diagnostics()
            .iter()
            .any(|d| d.kind == ProductionDiagnosticKind::ProductLimit)
    );
    let order = s.sim.production_queue(a)[0].id;
    s.sim
        .step(&[
            Command::CancelOperation {
                house,
                operation: engine_sim::OperationId::EntityProduction { entity: a, order },
            },
            request(0, b, train),
        ])
        .unwrap();
    assert_eq!(balance(&s, 0), 150);
    assert_eq!(s.sim.production_queue(b).len(), 1);
    for _ in 0..4 {
        s.sim.step(&[]).unwrap();
    }
    let child = s
        .sim
        .entities()
        .find(|&id| s.sim.template(id) == Some(s.unit_a) && s.sim.owner(id) == Some(house))
        .unwrap();
    assert_eq!(
        s.sim.observe_production_batch_capacity(house, a, train),
        Ok(0)
    );
    s.sim
        .step(&[Command::Despawn { entity: child }, request(0, a, train)])
        .unwrap();
    assert_eq!(balance(&s, 0), 50);
    assert_eq!(s.sim.production_queue(a).len(), 1);
}

#[test]
fn bucket_reserves_shared_product_before_debit_across_abilities() {
    let ini = limited(1)
        .replace("ProduceEntity=UnitB", "ProduceEntity=UnitA")
        .replace("[Entity:Factory]", "[Entity:Factory]\nEvents=Submit")
        + "\n[Event:Submit]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,BuildA),Eff_EnqueueAbility(Self,BuildB)\n";
    let mut s = scenario_from(&ini);
    s.sim.step(&[spawn(s.factory, 0, 2, 2)]).unwrap();
    let factory = unit(&s, s.factory).unwrap();
    assert_eq!(s.sim.production_queue(factory).len(), 1);
    assert_eq!(balance(&s, 0), 150);
    s.sim
        .step(&[
            Command::Despawn { entity: factory },
            spawn(s.factory, 0, 2, 2),
        ])
        .unwrap();
    let replacement = unit(&s, s.factory).unwrap();
    assert_ne!(replacement, factory);
    assert_eq!(s.sim.production_queue(replacement).len(), 1);
}
