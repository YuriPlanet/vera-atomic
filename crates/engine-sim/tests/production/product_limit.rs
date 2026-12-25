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
            stage: 0,
            attempt: 0,
            house: HouseId(1),
            caster: ids[1].into(),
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

fn limited(n: impl std::fmt::Display) -> String {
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
                operation: engine_sim::OperationId::Cast {
                    caster: a.into(),
                    cast,
                },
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
    for n in [0, 20001, -20001, 65535, -32768] {
        assert!(compile_ini("limit.ini", &limited(n)).is_err());
    }
    for n in [1, 20000, -1, -20000] {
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
fn cumulative_limit_only_spends_on_committed_production() {
    let mut s = scenario_from(&limited(-1));
    s.sim
        .step(&[
            spawn(s.factory, 0, 1, 1),
            spawn(s.factory, 0, 4, 4),
            spawn(s.factory, 1, 7, 7),
            spawn(s.unit_a, 0, 3, 3),
        ])
        .unwrap();
    let ids = s.sim.entities().collect::<Vec<_>>();
    let (a, b, other, gift) = (ids[0], ids[1], ids[2], ids[3]);
    let train = s.abilities[0];
    s.sim
        .step(&[request(0, a, train), request(0, b, train)])
        .unwrap();
    assert!(s.sim.production_queue(b).is_empty());
    let order = s.sim.production_queue(a)[0].id;
    s.sim
        .step(&[
            Command::CancelOperation {
                house: HouseId(0),
                operation: engine_sim::OperationId::EntityProduction { entity: a, order },
            },
            request(0, b, train),
        ])
        .unwrap();
    assert_eq!(s.sim.production_queue(b).len(), 1);
    for _ in 0..4 {
        s.sim.step(&[]).unwrap();
    }
    let child = s
        .sim
        .entities()
        .find(|&u| u != gift && s.sim.template(u) == Some(s.unit_a))
        .unwrap();
    let balance_before = balance(&s, 0);
    s.sim
        .step(&[
            Command::Despawn { entity: child },
            Command::Despawn { entity: gift },
            request(0, a, train),
            request(1, other, train),
        ])
        .unwrap();
    assert_eq!(balance(&s, 0), balance_before);
    assert!(s.sim.production_queue(a).is_empty());
    assert_eq!(s.sim.production_queue(other).len(), 1);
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

const IN_PLACE_FIELDS: &str = "\
[FogOfWar]
Enabled=yes
ShareAllianceVision=no
[Counter:Money]
Scope=House
Min=0
Max=300
Initial=250
[Counter:Activations]
Scope=Entity
Min=0
Max=100
Initial=0
[Tag:Picked]
[Tag:Seen]
[QueueManager:FactoryQueue]
Capacity=2
ExitOffsets=Offset(1,0),Offset(0,1)
[Entity:Factory]
Vision.Radius=1
Abilities=BuildA,BuildB,Transfer
[Ability:Transfer]
TriggerMode=Active
CastSteps=Take
[CastStep:Take]
Input=Entity
Effects=Eff_TransferOwner(Target,CasterHouse)
[Entity:A]
Tags=Picked
ProductionLimit=2
Vision.Radius=2
Footprint=Rect(1,1)
Abilities=Change,Pulse
Counters=Activations
[Entity:B]
Tags=Picked
Vision.Radius=2
Footprint=Rect(2,1)
Abilities=ChangeBack,Pulse
Counters=Activations
[Entity:Block]
[Entity:Observer]
OccupiesCell=no
Vision.Radius=0
Events=Scan
[Event:Scan]
Event=OnSpawn
Effect=Eff_SearchArea(Self,Survey,Mark)
[SearchArea:Survey]
Radius=1
IndexTag=Picked
MaxTargets=8
[Effect:Mark]
Op=Eff_SetTag(Target,Seen,true)
[Ability:BuildA]
TriggerMode=Active
QueueManager=FactoryQueue
ChargeTime=2
ProduceEntity=A
CostMode=Prepay
Cost=Money(100)
[Ability:BuildB]
TriggerMode=Active
QueueManager=FactoryQueue
ChargeTime=2
ProduceEntity=B
CostMode=Prepay
Cost=Money(100)
[Ability:Pulse]
TriggerMode=Active
Cooldown=50
Effects=Eff_AddCounter(Self,Activations,1)
[Ability:Change]
TriggerMode=Active
Effects=Eff_TransformEntity(Self,B,Inherit=InPlace,Offset=2,0)
[Ability:ChangeBack]
TriggerMode=Active
Effects=Eff_TransformEntity(Self,A,Inherit=InPlace,Offset=-2,0)
";

fn in_place_map() -> StaticMap {
    StaticMap::from_cells(
        (0..16)
            .flat_map(|y| {
                (0..16).map(move |x| {
                    (
                        CellCoord { x, y },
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
    .unwrap()
}

#[test]
fn in_place_offset_transform_moves_pose_fog_index_quota_and_cooldown_once() {
    use engine_sim::FogCell;
    let compiled = compile_ini("in-place-fields.ini", IN_PLACE_FIELDS).unwrap();
    let symbols = compiled.symbols.clone();
    let template = |name: &str| symbols.template(name).unwrap();
    let ability = |name: &str| symbols.ability(name).unwrap();
    let (a, b) = (template("A"), template("B"));
    let (factory, observer, block) = (template("Factory"), template("Observer"), template("Block"));
    let activations = symbols.counter("Activations").unwrap();
    let seen = symbols.tag("Seen").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules.clone(),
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
        Arc::new(in_place_map()),
    )
    .unwrap();
    sim.step(&[
        spawn(factory, 0, 1, 1),
        spawn(factory, 1, 6, 4),
        spawn(a, 0, 6, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let factory_id = ids[0];
    let enemy_factory = ids[1];
    let a_id = ids[2];
    let house = HouseId(0);
    let house1 = HouseId(1);
    let cell = |x: i32, y: i32| CellCoord { x, y };
    let capacity = |sim: &Sim, name: &str| {
        sim.observe_production_batch_capacity(house, factory_id, ability(name))
            .unwrap()
    };
    let capacity_at = |sim: &Sim, observer: HouseId, owner: EntityId, name: &str| {
        sim.observe_production_batch_capacity(observer, owner, ability(name))
            .unwrap()
    };
    assert_eq!(capacity(&sim, "BuildA"), 1);
    assert_eq!(capacity(&sim, "BuildB"), 2);
    sim.step(&[request(0, a_id, ability("Pulse"))]).unwrap();
    let due = sim
        .observe_ability(house, a_id, ability("Pulse"))
        .unwrap()
        .cooldown_until;
    assert!(due.is_some());
    assert_eq!(sim.counter(ScopeTarget::Entity(a_id), activations), Some(1));
    assert_eq!(sim.fog_at(house, cell(4, 3)), Some(FogCell::Visible));
    assert_eq!(sim.fog_at(house, cell(10, 3)), Some(FogCell::Unexplored));

    // A -> B at +2 crosses the 8x8 index chunk boundary and widens the footprint.
    sim.step(&[request(0, a_id, ability("Change"))]).unwrap();
    assert!(sim.is_alive(a_id));
    assert_eq!(sim.template(a_id), Some(b));
    assert_eq!(sim.position(a_id), Some(position(8, 3)));
    assert_eq!(sim.owner(a_id), Some(house));
    assert_eq!(
        sim.observe_ability(house, a_id, ability("Pulse"))
            .unwrap()
            .cooldown_until,
        due
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(a_id), activations), Some(1));
    assert_eq!(capacity(&sim, "BuildA"), 2);
    assert_eq!(capacity(&sim, "BuildB"), 2);
    assert_eq!(sim.fog_at(house, cell(4, 3)), Some(FogCell::Fog));
    assert_eq!(sim.fog_at(house, cell(10, 3)), Some(FogCell::Visible));
    // The old chunk must not serve the entity through the indexed tag lane.
    sim.step(&[spawn(observer, 0, 5, 3)]).unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(a_id), seen));
    sim.step(&[spawn(observer, 0, 7, 3)]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(a_id), seen));

    // B -> A at -2 crosses back, narrows the footprint and restores capacity.
    sim.step(&[request(0, a_id, ability("ChangeBack"))])
        .unwrap();
    assert_eq!(sim.template(a_id), Some(a));
    assert_eq!(sim.position(a_id), Some(position(6, 3)));
    assert_eq!(capacity(&sim, "BuildA"), 1);
    assert_eq!(sim.fog_at(house, cell(4, 3)), Some(FogCell::Visible));
    assert_eq!(sim.fog_at(house, cell(10, 3)), Some(FogCell::Fog));
    sim.step(&[spawn(block, 0, 8, 3)]).unwrap();
    assert_eq!(capacity(&sim, "BuildA"), 1);

    // Ownership moves the live quota between houses; destroying it frees the
    // slot and a reused slot never inherits the old handle's cooldown.
    sim.step(&[request(1, enemy_factory, ability("Transfer"))])
        .unwrap();
    let cast = sim.cast_sessions(enemy_factory)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: house1,
        caster: enemy_factory.into(),
        cast,
        target: engine_sim::AbilityTarget::Entity(a_id),
    }])
    .unwrap();
    assert_eq!(sim.owner(a_id), Some(house1));
    assert_eq!(capacity(&sim, "BuildA"), 2);
    assert_eq!(capacity_at(&sim, house1, enemy_factory, "BuildA"), 1);
    assert_eq!(sim.fog_at(house1, cell(4, 3)), Some(FogCell::Visible));
    sim.step(&[Command::Despawn { entity: a_id }]).unwrap();
    assert!(!sim.is_alive(a_id));
    assert_eq!(capacity_at(&sim, house1, enemy_factory, "BuildA"), 2);
    sim.step(&[spawn(a, 1, 6, 3)]).unwrap();
    let replacement = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(house1) && sim.template(id) == Some(a))
        .unwrap();
    assert_ne!(replacement, a_id);
    assert_eq!(sim.position(replacement), Some(position(6, 3)));
    assert_eq!(
        sim.ability_cooldown_until(replacement, ability("Pulse")),
        None
    );
    assert_eq!(capacity_at(&sim, house1, enemy_factory, "BuildA"), 1);
    assert_eq!(sim.fog_at(house1, cell(4, 3)), Some(FogCell::Visible));
}

#[test]
fn in_place_offset_transform_rejects_busy_target_without_partial_writes() {
    use engine_sim::DiagnosticKind;
    let rejected = |sim: &Sim| {
        sim.ability_diagnostics().iter().any(|d| {
            d.kind
                == engine_sim::AbilityDiagnosticKind::EffectFailure(DiagnosticKind::InvalidTopology)
        })
    };
    let compiled = compile_ini("in-place-fields.ini", IN_PLACE_FIELDS).unwrap();
    let symbols = compiled.symbols.clone();
    let template = |name: &str| symbols.template(name).unwrap();
    let ability = |name: &str| symbols.ability(name).unwrap();
    let (a, factory, block) = (template("A"), template("Factory"), template("Block"));
    let activations = symbols.counter("Activations").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(in_place_map()),
    )
    .unwrap();
    sim.step(&[
        spawn(factory, 0, 1, 1),
        spawn(a, 0, 6, 3),
        spawn(block, 0, 9, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (factory_id, a_id) = (ids[0], ids[1]);
    let house = HouseId(0);
    sim.step(&[request(0, a_id, ability("Pulse"))]).unwrap();
    let due = sim
        .observe_ability(house, a_id, ability("Pulse"))
        .unwrap()
        .cooldown_until;
    let before = sim.fog_at(house, CellCoord { x: 4, y: 3 });
    sim.step(&[request(0, a_id, ability("Change"))]).unwrap();
    assert!(sim.is_alive(a_id));
    assert_eq!(sim.template(a_id), Some(a));
    assert_eq!(sim.position(a_id), Some(position(6, 3)));
    assert_eq!(
        sim.observe_production_batch_capacity(house, factory_id, ability("BuildA"))
            .unwrap(),
        1
    );
    assert_eq!(
        sim.observe_ability(house, a_id, ability("Pulse"))
            .unwrap()
            .cooldown_until,
        due
    );
    assert_eq!(sim.fog_at(house, CellCoord { x: 4, y: 3 }), before);
    assert_eq!(sim.counter(ScopeTarget::Entity(a_id), activations), Some(1));
    assert!(rejected(&sim));
    // The failed preflight kept the old cell and never claimed the new footprint.
    sim.step(&[spawn(block, 0, 8, 3)]).unwrap();
    assert!(matches!(
        sim.step(&[spawn(block, 0, 6, 3)]),
        Err(engine_sim::StepError::InvalidPosition)
    ));
}

#[test]
fn in_place_offset_transform_rejects_exhausted_product_limit() {
    use engine_sim::DiagnosticKind;
    let compiled = compile_ini("in-place-fields.ini", IN_PLACE_FIELDS).unwrap();
    let symbols = compiled.symbols.clone();
    let template = |name: &str| symbols.template(name).unwrap();
    let ability = |name: &str| symbols.ability(name).unwrap();
    let (a, b, factory) = (template("A"), template("B"), template("Factory"));
    let mut sim = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(in_place_map()),
    )
    .unwrap();
    sim.step(&[spawn(factory, 0, 1, 1), spawn(a, 0, 6, 3)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (factory_id, a_id) = (ids[0], ids[1]);
    let house = HouseId(0);
    sim.step(&[request(0, a_id, ability("Change"))]).unwrap();
    assert_eq!(sim.template(a_id), Some(b));
    // Refill template A's positive limit with two more live units.
    sim.step(&[spawn(a, 0, 2, 5), spawn(a, 0, 4, 5)]).unwrap();
    assert_eq!(
        sim.observe_production_batch_capacity(house, factory_id, ability("BuildA"))
            .unwrap(),
        0
    );
    sim.step(&[request(0, a_id, ability("ChangeBack"))])
        .unwrap();
    assert_eq!(sim.template(a_id), Some(b));
    assert_eq!(sim.position(a_id), Some(position(8, 3)));
    assert_eq!(
        sim.observe_production_batch_capacity(house, factory_id, ability("BuildA"))
            .unwrap(),
        0
    );
    assert!(sim.ability_diagnostics().iter().any(|d| {
        d.kind == engine_sim::AbilityDiagnosticKind::EffectFailure(DiagnosticKind::InvalidTopology)
    }));
}
