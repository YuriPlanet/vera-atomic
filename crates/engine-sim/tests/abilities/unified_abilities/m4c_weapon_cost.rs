// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, MAX_DERIVED_EVENTS, Position,
    ScopeTarget, Sim,
};
use std::sync::Arc;

const RULES: &str = "\
[Counter:Ammo]\nScope=House\nMin=0\nMax=100\nInitial=3\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Score]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n\
[Tag:Allowed]\n\
[Entity:Shooter]\nAbilities=Shot\n\
[Entity:Near]\nVitality.MaxHP=100\n\
[Entity:Far]\nVitality.MaxHP=100\nTags=Allowed\n\
[SearchArea:Aim]\nRadius=6\n\
[Ability:Shot]\nSearchArea=Aim\nTriggerMode=Auto\nCooldown=10\nCostMode=PayOnCast\nCost=Ammo(3)\nEffects=Eff_DealDamage(Target,10)\n";

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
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
        .unwrap(),
    )
}

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn setup(input: &str, placements: &[(&str, u8, i32, i32)]) -> (Sim, Vec<EntityId>) {
    let compiled = compile_ini("weapon-cost.ini", input).unwrap();
    let houses = (0..2)
        .map(|i| HouseSetup {
            side: i,
            alliance: i,
        })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map()).unwrap();
    let commands: Vec<_> = placements
        .iter()
        .map(|&(name, house, x, y)| Command::Spawn {
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(house.into()),
            position: pos(x, y),
        })
        .collect();
    sim.step(&commands).unwrap();
    let ids = sim.entities().collect();
    (sim, ids)
}

#[test]
fn target_start_condition_selects_next_candidate() {
    let input = RULES.replace(
        "Cooldown=10\nCostMode",
        "Cooldown=10\nStartCondition=Cond_HasTag(Target,Allowed)\nCostMode",
    );
    let compiled = compile_ini("weapon-cost.ini", &input).unwrap();
    let ammo = compiled.symbols.counter("Ammo").unwrap();
    let (sim, ids) = setup(
        &input,
        &[("Shooter", 0, 1, 1), ("Near", 1, 2, 1), ("Far", 1, 3, 1)],
    );
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(sim.health(ids[2]), Some((90, 100)));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), ammo), Some(3));
}

#[test]
fn shared_house_ammo_is_rechecked_after_each_shot() {
    let compiled = compile_ini("weapon-cost.ini", RULES).unwrap();
    let ammo = compiled.symbols.counter("Ammo").unwrap();
    let (sim, ids) = setup(
        RULES,
        &[("Shooter", 0, 1, 1), ("Shooter", 0, 1, 2), ("Far", 1, 3, 1)],
    );
    assert_eq!(sim.health(ids[2]), Some((90, 100)));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
}

#[test]
fn paid_burst_charges_and_notifies_each_shot_then_cools_down_from_last_shot() {
    let input = RULES
        .replace("Initial=3", "Initial=12")
        .replace("Abilities=Shot", "Abilities=Shot\nEvents=Fired")
        .replace(
            "[Ability:Shot]\nSearchArea=Aim",
            "[Ability:Shot]\nSearchArea=Aim\nBurst=3\nBurstDelay=2",
        )
        .replace("Cooldown=10", "Cooldown=5")
        + "\n[Counter:Shots]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Shots,1)\n";
    let compiled = compile_ini("paid-burst.ini", &input).unwrap();
    let ammo = compiled.symbols.counter("Ammo").unwrap();
    let shots = compiled.symbols.counter("Shots").unwrap();
    let (mut sim, ids) = setup(&input, &[("Shooter", 0, 1, 1), ("Far", 1, 3, 1)]);
    let house = ScopeTarget::House(HouseId(0));
    let expected = [
        (90, 9, 1),
        (90, 9, 1),
        (80, 6, 2),
        (80, 6, 2),
        (70, 3, 3),
        (70, 3, 3),
        (70, 3, 3),
        (70, 3, 3),
        (70, 3, 3),
        (60, 0, 4),
    ];
    for (frame, (health, balance, fired)) in expected.into_iter().enumerate() {
        if frame > 0 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(ids[1]), Some((health, 100)), "frame {frame}");
        assert_eq!(sim.counter(house, ammo), Some(balance), "frame {frame}");
        assert_eq!(sim.counter(house, shots), Some(fired), "frame {frame}");
    }
}

#[test]
fn selection_frame_saturation_does_not_starve_earlier_paid_shot() {
    use engine_sim::WeaponDiagnosticKind;

    let input = "\
[Counter:Ammo]\nScope=House\nMin=0\nMax=3\nInitial=3\n\
[Tag:Close]\n\
[Entity:Fast]\nAbilities=PaidShot\n\
[Entity:Slow]\nAbilities=SlowShot\n\
[Entity:CloseVictim]\nVitality.MaxHP=100\nTags=Close\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[SearchArea:Near]\nRadius=2\nIndexTag=Close\n\
[SearchArea:Wide]\nRadius=64\n\
[Ability:PaidShot]\nSearchArea=Near\nTriggerMode=Auto\nCooldown=10\nStartCondition=Cond_HasTag(Target,Close)\nCostMode=PayOnCast\nCost=Ammo(3)\nEffects=Eff_DealDamage(Target,10)\n\
[Ability:SlowShot]\nSearchArea=Wide\nTriggerMode=Auto\nCooldown=10\nEffects=Eff_DealDamage(Target,10)\n";
    let compiled = compile_ini("weapon-saturation.ini", input).unwrap();
    let fast = compiled.symbols.template("Fast").unwrap();
    let slow = compiled.symbols.template("Slow").unwrap();
    let close = compiled.symbols.template("CloseVictim").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let ammo = compiled.symbols.counter("Ammo").unwrap();
    let large = Arc::new(
        StaticMap::from_cells(
            (0..80)
                .flat_map(|y| {
                    (0..80).map(move |x| {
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
        .unwrap(),
    );
    let houses = (0..2)
        .map(|i| HouseSetup {
            side: i,
            alliance: i,
        })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, large).unwrap();
    let mut commands = vec![
        Command::Spawn {
            template: fast,
            house: HouseId(0),
            position: pos(1, 70),
        },
        Command::Spawn {
            template: close,
            house: HouseId(1),
            position: pos(2, 70),
        },
    ];
    commands.extend((0..40).map(|x| Command::Spawn {
        template: slow,
        house: HouseId(0),
        position: pos(x, 40),
    }));
    commands.extend((0..40).flat_map(|y| {
        (0..60).map(move |x| Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: pos(x, y),
        })
    }));
    sim.step(&commands).unwrap();
    let close_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(close))
        .unwrap();
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|d| d.kind == WeaponDiagnosticKind::FrameBudget)
    );
    assert_eq!(sim.health(close_id), Some((90, 100)));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
}

#[test]
fn entity_ammo_is_per_mount_and_refill_retries_without_cooldown() {
    let input = RULES
        .replace(
            "Scope=House\nMin=0\nMax=100\nInitial=3",
            "Scope=Entity\nMin=0\nMax=100\nInitial=3",
        )
        .replace("Abilities=Shot", "Abilities=Shot\nCounters=Ammo");
    let compiled = compile_ini("weapon-cost.ini", &input).unwrap();
    let ammo = compiled.symbols.counter("Ammo").unwrap();
    let (mut sim, ids) = setup(
        &input,
        &[("Shooter", 0, 1, 1), ("Shooter", 0, 1, 2), ("Far", 1, 3, 1)],
    );
    assert_eq!(sim.health(ids[2]), Some((80, 100)));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), ammo), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), ammo), Some(0));
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[2]), Some((80, 100)));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(ids[0]),
        counter: ammo,
        delta: 3,
    }])
    .unwrap();
    assert_eq!(sim.health(ids[2]), Some((70, 100)));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), ammo), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), ammo), Some(0));
}

#[test]
fn empty_effect_does_not_pay_or_start_cooldown_in_direct_and_sequence_paths() {
    for sequence in [false, true] {
        let effect = if sequence {
            "Chain\n[Effect:Chain]\nSequence=Leaf\n[Effect:Leaf]\nOp=Eff_AddCounter(Target,Score,Counter(Target,Switch))"
        } else {
            "Eff_AddCounter(Target,Score,Counter(Target,Switch))"
        };
        let input = RULES.replace("Eff_DealDamage(Target,10)", effect);
        let compiled = compile_ini("weapon-cost.ini", &input).unwrap();
        let ammo = compiled.symbols.counter("Ammo").unwrap();
        let switch = compiled.symbols.counter("Switch").unwrap();
        let score = compiled.symbols.counter("Score").unwrap();
        let (mut sim, ids) = setup(&input, &[("Shooter", 0, 1, 1), ("Far", 1, 3, 1)]);
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(3));
        assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), score), Some(0));
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(ids[1]),
            counter: switch,
            delta: 1,
        }])
        .unwrap();
        assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), score), Some(1));
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
    }
}

#[test]
fn setting_an_existing_tag_does_not_pay_or_start_cooldown() {
    for effect in [
        "Eff_SetTag(Target,Allowed,true)",
        "Chain\n[Effect:Chain]\nSequence=Leaf\n[Effect:Leaf]\nOp=Eff_SetTag(Target,Allowed,true)",
    ] {
        for fee in ["CostMode=PayOnCast\nCost=Ammo(3)\n", ""] {
            let input = RULES
                .replace("Eff_DealDamage(Target,10)", effect)
                .replace("CostMode=PayOnCast\nCost=Ammo(3)\n", fee);
            let compiled = compile_ini("weapon-cost.ini", &input).unwrap();
            let ammo = compiled.symbols.counter("Ammo").unwrap();
            let allowed = compiled.symbols.tag("Allowed").unwrap();
            let near = compiled.symbols.template("Near").unwrap();
            let (mut sim, ids) = setup(&input, &[("Shooter", 0, 1, 1), ("Far", 1, 3, 1)]);
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(3));
            sim.step(&[
                Command::Despawn { entity: ids[1] },
                Command::Spawn {
                    template: near,
                    house: HouseId(1),
                    position: pos(3, 1),
                },
            ])
            .unwrap();
            let target = sim
                .entities()
                .find(|&id| sim.template(id) == Some(near))
                .unwrap();
            assert!(
                sim.has_tag(ScopeTarget::Entity(target), allowed),
                "{effect} {fee:?}"
            );
            let remaining = if fee.is_empty() { 3 } else { 0 };
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), ammo),
                Some(remaining)
            );
        }
    }
}

#[test]
fn unsupported_weapon_accounts_are_rejected_at_initialization() {
    let input = RULES.replace(
        "Scope=House\nMin=0\nMax=100\nInitial=3",
        "Scope=Entity\nMin=0\nMax=100\nInitial=3",
    );
    let compiled = compile_ini("weapon-cost.ini", &input).unwrap();
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    assert!(Sim::try_new_on_map(compiled.rules, houses, map()).is_err());
    assert!(
        compile_ini(
            "weapon-cost.ini",
            &RULES.replace(
                "Scope=House\nMin=0\nMax=100\nInitial=3",
                "Scope=Global\nMin=0\nMax=100\nInitial=3"
            ),
        )
        .is_err()
    );
    assert!(
        compile_ini(
            "weapon-cost.ini",
            &RULES.replace("CostMode=PayOnCast\n", "")
        )
        .is_err()
    );
}

#[test]
fn exhausted_event_budget_rejects_effect_and_debit_together() {
    let counters: String = (0..MAX_DERIVED_EVENTS)
        .map(|i| format!("[Counter:C{i}]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n"))
        .collect();
    let effects = (0..MAX_DERIVED_EVENTS)
        .map(|i| format!("Eff_AddCounter(Self,C{i},1)"))
        .collect::<Vec<_>>()
        .join(",");
    let input = format!(
        "{}\n{counters}",
        RULES.replace("Eff_DealDamage(Target,10)", &effects)
    );
    let compiled = compile_ini("weapon-cost.ini", &input).unwrap();
    let ammo = compiled.symbols.counter("Ammo").unwrap();
    let first = compiled.symbols.counter("C0").unwrap();
    let (sim, ids) = setup(&input, &[("Shooter", 0, 1, 1), ("Far", 1, 3, 1)]);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(3));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), first), Some(0));
    assert!(!sim.weapon_diagnostics().is_empty() || !sim.diagnostics().is_empty());
}

#[test]
fn empty_ground_slot_falls_through_to_paid_splash_including_sequence() {
    for sequence in [false, true] {
        let effect = if sequence {
            "Chain\n[Effect:Chain]\nSequence=BlastLeaf\n[Effect:BlastLeaf]\nOp=Eff_SearchArea(TargetCell,BlastArea,BlastDamage)"
        } else {
            "Eff_SearchArea(TargetCell,BlastArea,BlastDamage)"
        };
        let input = RULES
            .replace("Abilities=Shot", "Abilities=EmptyShot,Shot")
            .replace("Eff_DealDamage(Target,10)\n", &format!("{effect}\n"))
            .replace("[Ability:Shot]", "[Ability:EmptyShot]\nSearchArea=Aim\nTriggerMode=Auto\nCooldown=10\nCostMode=PayOnCast\nCost=Ammo(3)\nEffects=Eff_DealDamage(Target,10)\n[Ability:Shot]")
            + "\n[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=1\nShape=Cylinder\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\nSampleFootprints=yes\n[Effect:BlastDamage]\nOp=Eff_DealDamage(Target,10,Warhead=Blast)\n";
        let compiled = compile_ini("weapon-cost.ini", &input).unwrap();
        let ammo = compiled.symbols.counter("Ammo").unwrap();
        let (mut sim, ids) = setup(&input, &[("Shooter", 0, 1, 1)]);
        sim.step(&[Command::ForceAttack {
            house: HouseId(0),
            entities: vec![ids[0]],
            target: AbilityTarget::Cell(CellCoord { x: 3, y: 1 }),
        }])
        .unwrap();
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
    }
}

#[test]
fn weapon_projectile_still_notifies_spawn_once_on_first_flight() {
    let input = RULES.replace("Eff_DealDamage(Target,10)", "Eff_SpawnEntity(Bolt)")
        + "\n[Counter:Births]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Arc]\nMode=Ballistic\nArc.Frames=10\nArc.Height=1\n\
[Entity:Bolt]\nLocomotor=Arc\nEvents=Born,Arrived,Timeout\n\
[Event:Born]\nEvent=OnSpawn\nEffect=Eff_AddCounter(OwnerHouse,Births,1)\n\
[Event:Arrived]\nEvent=OnReachTarget\nEffect=Eff_DestroyEntity(Self)\n\
[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n";
    let compiled = compile_ini("weapon-projectile.ini", &input).unwrap();
    let births = compiled.symbols.counter("Births").unwrap();
    let (mut sim, _) = setup(&input, &[("Shooter", 0, 1, 1), ("Far", 1, 3, 1)]);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), births), Some(0));
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), births), Some(1));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), births), Some(1));
    }
}

#[test]
fn capped_effect_does_not_consume_a_shot_with_or_without_payment() {
    for effect in [
        "Eff_AddCounter(Target,Score,1)",
        "Chain\n[Effect:Chain]\nSequence=Leaf\n[Effect:Leaf]\nOp=Eff_AddCounter(Target,Score,1)",
    ] {
        for fee in ["CostMode=PayOnCast\nCost=Ammo(3)\n", ""] {
            let input = RULES
                .replace("Eff_DealDamage(Target,10)", effect)
                .replace("CostMode=PayOnCast\nCost=Ammo(3)\n", fee)
                .replace("Max=100\nInitial=0", "Max=100\nInitial=100");
            let compiled = compile_ini("capped.ini", &input).unwrap();
            let score = compiled.symbols.counter("Score").unwrap();
            let (mut sim, ids) = setup(&input, &[("Shooter", 0, 1, 1), ("Far", 1, 3, 1)]);
            let target = ScopeTarget::Entity(ids[1]);
            assert_eq!(sim.counter(target, score), Some(100));
            // An empty first shot must not prevent the next frame's real write.
            sim.step(&[Command::AddCounter {
                target,
                counter: score,
                delta: -1,
            }])
            .unwrap();
            assert_eq!(sim.counter(target, score), Some(100), "{effect} {fee}");
        }
    }
}
