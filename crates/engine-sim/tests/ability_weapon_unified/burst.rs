// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn manual_forced_and_automatic_uses_share_cooldown_and_cost_per_ability() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Shots]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n\
[Counter:OtherUses]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n\
[Entity:Caster]\nAbilities=Shared,Other\nCounters=Shots,OtherUses\n\
[Entity:Enemy]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=6\n\
[Ability:Shared]\nTriggerMode=Active,Auto\nSearchArea=Aim\nCooldown=20\nCostMode=PayOnCast\nCost=Wallet(10)\nEffects=Eff_AddCounter(Self,Shots,1)\n\
[Ability:Other]\nTriggerMode=Active\nCooldown=100\nCostMode=PayOnCast\nCost=Wallet(7)\nEffects=Eff_AddCounter(Self,OtherUses,1)\n";
    let compiled = compile_ini("shared-ability-cooldown.ini", ini).unwrap();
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
    let spawn = |name, house, x| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    let shared = compiled.symbols.ability("Shared").unwrap();
    let other = compiled.symbols.ability("Other").unwrap();
    let wallet = compiled.symbols.counter("Wallet").unwrap();
    let shots = compiled.symbols.counter("Shots").unwrap();
    let other_uses = compiled.symbols.counter("OtherUses").unwrap();
    sim.step(&[spawn("Caster", 0, 0)]).unwrap();
    let caster = sim.entities().next().unwrap();
    let request = |ability| Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    };
    sim.step(&[request(shared)]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(caster), shots), Some(1));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(90)
    );
    sim.step(&[request(other), spawn("Enemy", 1, 3)]).unwrap();
    let enemy = sim.entities().find(|&id| id != caster).unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::Entity(caster), other_uses),
        Some(1)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(83)
    );
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![caster],
        target: AbilityTarget::Entity(enemy),
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(caster), shots), Some(1));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(83)
    );
    for _ in 0..30 {
        if sim.counter(ScopeTarget::Entity(caster), shots) == Some(2) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(caster), shots), Some(2));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(73)
    );
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![caster],
    }])
    .unwrap();
    sim.step(&[request(shared)]).unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(caster), shots), Some(2));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(73)
    );
    for _ in 0..30 {
        if sim.counter(ScopeTarget::Entity(caster), shots) == Some(3) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(caster), shots), Some(3));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(63)
    );
}

fn burst_case(mode: &str, payment: &str, charge: u32) -> (Sim, engine_schema::Symbols) {
    let ini = format!(
        "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Caster]\nAbilities=Shared,Other\n\
[Entity:Enemy]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=6\n\
[Ability:Shared]\nTriggerMode={mode}\nSearchArea=Aim\nBurst=2\nBurstDelay=4\nChargeTime={charge}\nCooldown=20\nCostMode={payment}\nCost=Wallet(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_DealDamage(Target,10)\n\
[Ability:Other]\nTriggerMode=Active\nCooldown=100\nCostMode=PayOnCast\nCost=Wallet(7)\nEffects=Eff_AddCounter(OwnerHouse,Wallet,1)\n"
    );
    let compiled = compile_ini("burst-entrances.ini", &ini).unwrap();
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
fn two_shot_burst_charges_each_commit_and_blocks_reentry_for_all_three_triggers() {
    for entry in ["manual", "auto", "force"] {
        let (mut sim, symbols) = burst_case(
            if entry == "auto" {
                "Active,Auto"
            } else {
                "Active"
            },
            "PayOnCast",
            0,
        );
        let shared = symbols.ability("Shared").unwrap();
        let other = symbols.ability("Other").unwrap();
        let wallet = symbols.counter("Wallet").unwrap();
        sim.step(&[
            spawn_at(&symbols, "Caster", 0, 0),
            spawn_at(&symbols, "Enemy", 1, 3),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        if entry == "manual" {
            sim.step(&[Command::RequestAbility {
                house: HouseId(0),
                caster: ids[0].into(),
                ability: shared,
            }])
            .unwrap();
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
        } else if entry == "force" {
            sim.step(&[Command::ForceAttack {
                house: HouseId(0),
                entities: vec![ids[0]],
                target: AbilityTarget::Entity(ids[1]),
            }])
            .unwrap();
        }
        for _ in 0..12 {
            if sim.health(ids[1]) == Some((90, 100)) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(ids[1]), Some((90, 100)), "{entry}: first shot");
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), wallet),
            Some(90),
            "{entry}: first payment"
        );
        let first_frame = sim.frame();
        assert!(
            sim.observe_ability(HouseId(0), ids[0], shared)
                .unwrap()
                .busy,
            "{entry}: burst remains busy"
        );
        assert!(
            sim.step_with_ability_receipts(&[Command::RequestAbility {
                house: HouseId(0),
                caster: ids[0].into(),
                ability: shared
            }])
            .unwrap()
            .1
            .single(0)
            .is_none(),
            "{entry}: reentry"
        );
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: ids[0].into(),
            ability: other,
        }])
        .unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), wallet),
            Some(84),
            "{entry}: independent ability"
        );
        while sim.frame() < first_frame + 4 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.health(ids[1]),
            Some((80, 100)),
            "{entry}: second shot at delay"
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), wallet),
            Some(74),
            "{entry}: second payment"
        );
        assert!(
            sim.ability_cooldown_until(ids[0], shared).is_some(),
            "{entry}: cooldown follows final shot"
        );
    }
}

#[test]
fn burst_target_reuse_does_not_hit_replacement_and_refunds_uncommitted_prepay() {
    let (mut sim, symbols) = burst_case("Active", "Prepay", 3);
    let ability = symbols.ability("Shared").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    sim.step(&[
        spawn_at(&symbols, "Caster", 0, 0),
        spawn_at(&symbols, "Enemy", 1, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[0])[0].id;
    for _ in 0..10 {
        if sim
            .cast_session(ids[0], cast)
            .is_some_and(|s| s.phase == engine_sim::CastPhase::WaitingForTarget)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.cast_session(ids[0], cast).unwrap().phase,
        engine_sim::CastPhase::WaitingForTarget
    );
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: ids[0].into(),
        cast,
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    for _ in 0..20 {
        if sim.health(ids[1]) == Some((90, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((90, 100)));
    for _ in 0..10 {
        if sim.counter(ScopeTarget::House(HouseId(0)), wallet) == Some(80) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(80)
    );
    assert_eq!(
        sim.health(ids[1]),
        Some((90, 100)),
        "second shot must still be uncommitted"
    );
    sim.step(&[
        Command::Despawn { entity: ids[1] },
        spawn_at(&symbols, "Enemy", 1, 3),
    ])
    .unwrap();
    let replacement = sim.entities().find(|&id| id != ids[0]).unwrap();
    assert_ne!(replacement, ids[1]);
    assert_eq!(replacement.to_wire() as u32, ids[1].to_wire() as u32);
    sim.step(&[Command::CancelOperation {
        house: HouseId(0),
        operation: engine_sim::OperationId::Cast {
            caster: ids[0].into(),
            cast,
        },
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(replacement), Some((100, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(90)
    );
}

#[test]
fn empty_prepay_burst_does_not_notify_and_next_ability_fires_in_same_frame() {
    let ini = "\
[Tag:Already]\n[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Fired]\nScope=Global\nMin=0\nMax=10\nInitial=0\n\
[Counter:Notices]\nScope=Global\nMin=0\nMax=10\nInitial=0\n\
[Entity:Caster]\nAbilities=Empty,Strike\nTags=Already\nEvents=Fired\n\
[Entity:Enemy]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=6\n\
[Filter:Foes]\nAllowRelation=Enemy\n[SearchArea:Blast]\nRadius=1\nMaxTargets=8\nTargetFilter=Foes\n\
[Effect:StrikeHit]\nOp=Eff_DealDamage(Target,10)\n\
[Ability:Empty]\nTriggerMode=Active\nSearchArea=Aim\nBurst=2\nBurstDelay=4\nCooldown=20\nCostMode=Prepay\nCost=Wallet(10)\nEffects=Eff_SetTag(Self,Already,true)\n\
[Ability:Strike]\nTriggerMode=Active\nSearchArea=Aim\nCooldown=20\nCostMode=PayOnCast\nCost=Wallet(10)\nEffects=Eff_SearchArea(TargetCell,Blast,StrikeHit)\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(Global,Fired,1)\n\
[Event:Notice]\nEvent=OnCounterChanged(Wallet)\nGlobal=yes\nEffect=Eff_AddCounter(Global,Notices,1)\n";
    let (mut sim, symbols) = setup_sample(ini);
    sim.step(&[
        spawn_at(&symbols, "Caster", 0, 0),
        spawn_at(&symbols, "Enemy", 1, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: AbilityTarget::Cell(CellCoord { x: 3, y: 0 }),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[1]), Some((90, 100)));
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Wallet").unwrap()
        ),
        Some(90)
    );
    assert_eq!(
        sim.counter(ScopeTarget::Global, symbols.counter("Fired").unwrap()),
        Some(1)
    );
    assert_eq!(
        sim.counter(ScopeTarget::Global, symbols.counter("Notices").unwrap()),
        Some(1)
    );
}

#[test]
fn automatic_empty_prepay_burst_never_charges_or_emits_fire_and_money_events() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Fired]\nScope=Global\nMin=0\nMax=100\nInitial=0\n\
[Counter:Notices]\nScope=Global\nMin=0\nMax=100\nInitial=0\n\
[Entity:Caster]\nAbilities=Empty\nEvents=Fired\n\
[Entity:Enemy]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=6\n\
[Ability:Empty]\nTriggerMode=Auto\nSearchArea=Aim\nBurst=2\nBurstDelay=4\nCooldown=20\nCostMode=Prepay\nCost=Wallet(10)\nEffects=Eff_DealDamage(Target,0)\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(Global,Fired,1)\n\
[Event:Notice]\nEvent=OnCounterChanged(Wallet)\nGlobal=yes\nEffect=Eff_AddCounter(Global,Notices,1)\n";
    let (mut sim, symbols) = setup_sample(ini);
    sim.step(&[
        spawn_at(&symbols, "Caster", 0, 0),
        spawn_at(&symbols, "Enemy", 1, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Wallet").unwrap()
        ),
        Some(100)
    );
    assert_eq!(
        sim.counter(ScopeTarget::Global, symbols.counter("Fired").unwrap()),
        Some(0)
    );
    assert_eq!(
        sim.counter(ScopeTarget::Global, symbols.counter("Notices").unwrap()),
        Some(0)
    );
}
