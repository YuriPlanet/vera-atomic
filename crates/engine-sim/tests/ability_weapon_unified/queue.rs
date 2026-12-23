// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn queue_case(steps: bool, enqueue: bool, disabled: bool) -> (Sim, engine_schema::Symbols) {
    let event = match (enqueue, disabled) {
        (true, true) => "Events=Enqueue,Disable\n",
        (true, false) => "Events=Enqueue\n",
        (false, true) => "Events=Disable\n",
        (false, false) => "",
    };
    let effect = if steps {
        "CastSteps=Pick\n"
    } else {
        "Effects=Eff_AddCounter(Self,Uses,1)\n"
    };
    let autoselect = if steps && enqueue {
        "AutoSearchArea=Find\n"
    } else {
        ""
    };
    let ini = format!(
        "\
[Tag:Eligible]\n[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Uses]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Entity:Caster]\nAbilities=Shared\nCounters=Uses\n{event}\
[Entity:Allowed]\nVitality.MaxHP=100\nTags=Eligible\n\
[Entity:Friendly]\nVitality.MaxHP=100\nTags=Eligible\n\
[Entity:Denied]\nVitality.MaxHP=100\n\
[Filter:Foes]\nAllowRelation=Enemy\n\
[SearchArea:Aim]\nRadius=6\n[SearchArea:Find]\nRadius=6\nIndexTag=Eligible\n\
[QueueManager:Q]\nScope=Entity\nCapacity=2\n\
[Ability:Shared]\nTriggerMode=Active\nQueueManager=Q\nSearchArea=Aim\nTargetFilter=Foes\nSelectCondition=Cond_HasTag(Target,Eligible)\nBurst=2\nBurstDelay=4\nCooldown=20\nCostMode=PayOnCast\nCost=Wallet(10)\n{effect}\
[CastStep:Pick]\nInput=Entity\n{autoselect}Effects=Eff_DealDamage(Target,10)\n\
[Event:Enqueue]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,Shared)\n\
[Event:Disable]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,AttackSpeed,0)\n"
    );
    let compiled = compile_ini("queued-selection.ini", &ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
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
    let sim = Sim::try_new_on_map(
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
    (sim, compiled.symbols)
}

#[test]
fn queued_search_ability_without_a_target_never_commits_or_charges() {
    for enqueue in [false, true] {
        for disabled in [false, true] {
            let (mut sim, symbols) = queue_case(false, enqueue, disabled);
            let ability = symbols.ability("Shared").unwrap();
            let wallet = symbols.counter("Wallet").unwrap();
            let uses = symbols.counter("Uses").unwrap();
            sim.step(&[spawn_at(&symbols, "Caster", 0, 0)]).unwrap();
            let caster = sim.entities().next().unwrap();
            if !enqueue {
                sim.step(&[Command::RequestAbility {
                    house: HouseId(0),
                    caster: caster.into(),
                    ability,
                }])
                .unwrap();
                assert!(
                    sim.production_diagnostics()
                        .iter()
                        .any(|d| d.kind == engine_sim::ProductionDiagnosticKind::Unsupported)
                );
            } else {
                assert!(sim.diagnostics().iter().any(|d| {
                    d.kind == engine_sim::DiagnosticKind::InvalidAbilityTarget
                        && symbols.event_location(d.rule).is_some_and(|location| {
                            location.source == "queued-selection.ini"
                                && location.section == "Event:Enqueue"
                        })
                }));
            }
            for _ in 0..12 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(
                sim.counter(ScopeTarget::Entity(caster), uses),
                Some(0),
                "enqueue={enqueue}"
            );
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), wallet),
                Some(100),
                "enqueue={enqueue}"
            );
        }
    }
}

#[test]
fn queued_search_ability_checks_selected_target_and_executes_paid_burst() {
    let (mut sim, symbols) = queue_case(true, false, false);
    let ability = symbols.ability("Shared").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    sim.step(&[
        spawn_at(&symbols, "Caster", 0, 0),
        spawn_at(&symbols, "Denied", 1, 2),
        spawn_at(&symbols, "Allowed", 1, 3),
        spawn_at(&symbols, "Friendly", 0, 4),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability,
    }])
    .unwrap();
    for _ in 0..5 {
        if !sim.cast_sessions(ids[0]).is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let cast = sim.cast_sessions(ids[0])[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: ids[0].into(),
        cast,
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(100)
    );
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: sim.cast_session(ids[0], cast).unwrap().attempt,
        house: HouseId(0),
        caster: ids[0].into(),
        cast,
        target: AbilityTarget::Entity(ids[3]),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[3]), Some((100, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(100)
    );
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: sim.cast_session(ids[0], cast).unwrap().attempt,
        house: HouseId(0),
        caster: ids[0].into(),
        cast,
        target: AbilityTarget::Entity(ids[2]),
    }])
    .unwrap();
    for _ in 0..20 {
        if sim.health(ids[2]) == Some((80, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[2]), Some((80, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(80)
    );
}

#[test]
fn queued_event_can_automatically_select_a_valid_target_and_pay_each_shot() {
    let (mut sim, symbols) = queue_case(true, true, false);
    let wallet = symbols.counter("Wallet").unwrap();
    sim.step(&[
        spawn_at(&symbols, "Caster", 0, 0),
        spawn_at(&symbols, "Denied", 1, 2),
        spawn_at(&symbols, "Allowed", 1, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..20 {
        if sim.health(ids[2]) == Some((80, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(sim.health(ids[2]), Some((80, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(80)
    );
}

#[test]
fn queued_weapon_trigger_obeys_target_filter_and_disabled_attack_speed() {
    for disabled in [false, true] {
        let event = if disabled { "Events=Disable\n" } else { "" };
        let ini = format!(
            "\
[Tag:Eligible]\n[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Caster]\nAbilities=Shared\n{event}\
[Entity:Allowed]\nVitality.MaxHP=100\nTags=Eligible\n\
[Entity:Denied]\nVitality.MaxHP=100\n\
[Event:Disable]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,AttackSpeed,0)\n\
[SearchArea:Aim]\nRadius=6\n\
[QueueManager:Q]\nScope=Entity\nCapacity=2\n\
[Ability:Shared]\nTriggerMode=Auto\nQueueManager=Q\nSearchArea=Aim\nSelectCondition=Cond_HasTag(Target,Eligible)\nBurst=2\nBurstDelay=4\nCooldown=20\nCostMode=PayOnCast\nCost=Wallet(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_DealDamage(Target,10)\n"
        );
        let compiled = compile_ini("queued-weapon.ini", &ini).unwrap();
        let map = Arc::new(
            StaticMap::from_cells(
                (0..8)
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
        let wallet = compiled.symbols.counter("Wallet").unwrap();
        sim.step(&[
            spawn_at(&compiled.symbols, "Caster", 0, 0),
            spawn_at(&compiled.symbols, "Denied", 1, 2),
            spawn_at(&compiled.symbols, "Allowed", 1, 3),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        for _ in 0..12 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(ids[1]), Some((100, 100)), "disabled={disabled}");
        assert_eq!(
            sim.health(ids[2]),
            Some((if disabled { 100 } else { 80 }, 100)),
            "disabled={disabled}"
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), wallet),
            Some(if disabled { 100 } else { 80 }),
            "disabled={disabled}"
        );
    }
}

#[test]
fn parallel_queued_same_ability_shares_cooldown_without_blocking_another_ability() {
    let ini = "\
[Tag:FirstTarget]\n[Tag:SecondTarget]\n\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Caster]\nAbilities=Shared,Other\nEvents=Start\n\
[Entity:First]\nVitality.MaxHP=100\nTags=FirstTarget\n\
[Entity:Second]\nVitality.MaxHP=100\nTags=SecondTarget\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,Shared),Eff_EnqueueAbility(Self,Shared),Eff_EnqueueAbility(Self,Other)\n\
[SearchArea:Aim]\nRadius=6\n\
[SearchArea:FindFirst]\nRadius=6\nIndexTag=FirstTarget\n\
[SearchArea:FindSecond]\nRadius=6\nIndexTag=SecondTarget\n\
[QueueManager:Q]\nScope=Entity\nConcurrency=3\nCapacity=3\n\
[Ability:Shared]\nQueueManager=Q\nSearchArea=Aim\nChargeTime=3\nCooldown=10\nCostMode=PayOnCast\nCost=Wallet(10)\nCastSteps=PickFirst\n\
[Ability:Other]\nQueueManager=Q\nSearchArea=Aim\nChargeTime=3\nCooldown=10\nCostMode=PayOnCast\nCost=Wallet(10)\nCastSteps=PickSecond\n\
[CastStep:PickFirst]\nInput=Entity\nAutoSearchArea=FindFirst\nEffects=Eff_DealDamage(Target,10)\n\
[CastStep:PickSecond]\nInput=Entity\nAutoSearchArea=FindSecond\nEffects=Eff_DealDamage(Target,10)\n";
    let mut reference = None;
    for workers in [1, 4, 8] {
        let (mut sim, symbols) = setup_sample(ini);
        assert!(sim.set_simulation_workers(workers));
        let wallet = symbols.counter("Wallet").unwrap();
        sim.step(&[
            spawn_at(&symbols, "Caster", 0, 0),
            spawn_at(&symbols, "First", 1, 2),
            spawn_at(&symbols, "Second", 1, 4),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let mut hashes = vec![sim.state_hash()];
        let (mut first, mut second, mut other) = (None, None, None);
        for _ in 0..50 {
            sim.step(&[]).unwrap();
            hashes.push(sim.state_hash());
            match sim.health(ids[1]).unwrap().0 {
                90 if first.is_none() => first = Some(sim.frame()),
                80 if first.is_some() && second.is_none() => second = Some(sim.frame()),
                80 if first.is_none() => panic!("same ability fired twice in one frame"),
                _ => {}
            }
            if sim.health(ids[2]) == Some((90, 100)) && other.is_none() {
                other = Some(sim.frame());
            }
        }
        let (first, second, other) = (first.unwrap(), second.unwrap(), other.unwrap());
        assert!(
            second >= first + 10,
            "shared cooldown: first={first}, second={second}"
        );
        assert_eq!(other, first, "other ability must not share cooldown");
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), wallet),
            Some(70)
        );
        if let Some(expected) = &reference {
            assert_eq!(&hashes, expected);
        } else {
            reference = Some(hashes);
        }
    }
}
