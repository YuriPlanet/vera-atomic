// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn bill(mode: &str, amount: i64, ammo: i64, queued: bool) -> String {
    let queue = if queued { "QueueManager=Lane" } else { "" };
    format!(
        r#"[Counter:Wallet]
Scope=House
Min=0
Max=200
Initial={amount}
[Counter:Ammo]
Scope=Entity
Min=0
Max=10
Initial={ammo}
[Counter:Done]
Scope=House
Min=0
Max=20
Initial=0
[QueueManager:Lane]
Capacity=2
[Entity:Shooter]
Abilities=Shot
Counters=Ammo
[Ability:Shot]
TriggerMode=Active
{queue}
ChargeTime=4
CostMode={mode}
Cost=Wallet(30),Ammo(2),Wallet(30)
Effects=Eff_AddCounter(OwnerHouse,Done,1)
"#
    )
}
fn run(mode: &str, initial: i64, rounds: i64, queued: bool, cancel: bool) {
    let (mut sim, ids) = setup_raw(&bill(mode, initial, rounds, queued));
    sim.step(&[spawn(&ids, "Shooter", 0, 1)]).unwrap();
    let who = sim.entities().next().unwrap();
    let shot = ids.ability("Shot").unwrap();
    let ammo = ids.counter("Ammo").unwrap();
    let wallet = ids.counter("Wallet").unwrap();
    let bal = |s: &Sim| {
        (
            house_wallet(s, wallet),
            s.counter(ScopeTarget::Entity(who), ammo).unwrap(),
            house_wallet(s, ids.counter("Done").unwrap()),
        )
    };
    let id = sim
        .step_with_ability_receipts(&[request(who, shot)])
        .unwrap()
        .1
        .single(0);
    if mode == "Prepay" && (initial < 60 || rounds < 2) {
        assert!(id.is_none());
        assert_eq!(bal(&sim), (initial, rounds, 0));
        return;
    }
    let id = id.expect("admitted");
    run_frames(&mut sim, if cancel { 2 } else { 7 });
    if cancel {
        assert_eq!(
            bal(&sim),
            match mode {
                "Prepay" => (initial - 60, rounds - 2, 0),
                "DuringCharge" => (initial - 30, rounds - 1, 0),
                _ => (initial, rounds, 0),
            }
        );
        sim.step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: id,
        }])
        .unwrap();
        assert_eq!(bal(&sim), (initial, rounds, 0));
        return;
    }
    if initial < 60 || rounds < 2 {
        let expected = if mode == "DuringCharge" {
            if rounds == 0 {
                (initial - 15, 0, 0)
            } else {
                (initial - 30, rounds - 1, 0)
            }
        } else {
            (initial, rounds, 0)
        };
        assert_eq!(bal(&sim), expected, "{mode} queue={queued}");
        let topup = if rounds == 0 {
            Command::AddCounter {
                target: ScopeTarget::Entity(who),
                counter: ammo,
                delta: 2,
            }
        } else {
            Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: wallet,
                delta: 60 - initial,
            }
        };
        sim.step(&[topup]).unwrap();
        run_frames(&mut sim, 8);
    }
    assert_eq!(bal(&sim), (0, 0, 1), "{mode} queue={queued}");
}
#[test]
fn bundled_payment_is_atomic_at_each_due_point() {
    for queued in [false, true] {
        for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
            for (house, local) in [(60, 2), (30, 2), (60, 0)] {
                run(mode, house, local, queued, false);
            }
            run(mode, 60, 2, queued, true);
        }
    }
}
#[test]
fn duplicate_costs_cannot_overflow_or_hide_an_invalid_amount() {
    for bad in [
        "Wallet(9223372036854775807),Wallet(1)",
        "Wallet(1),Ammo(0)",
        "Ammo(1),Unknown(3)",
    ] {
        assert!(
            compile_ini(
                "bill.ini",
                &bill("Prepay", 60, 2, false).replace("Wallet(30),Ammo(2),Wallet(30)", bad)
            )
            .is_err()
        );
    }
}

#[test]
fn bundle_order_and_partition_do_not_change_rules_or_runtime_package() {
    use engine_schema::vrules::{StripMode, export_runtime_rules, read_runtime_rules};
    let ini = bill("Prepay", 60, 2, false);
    let a = compile_ini("a", &ini).unwrap();
    let b = compile_ini(
        "b",
        &ini.replace("Wallet(30),Ammo(2),Wallet(30)", "Ammo(2),Wallet(60)"),
    )
    .unwrap();
    assert_eq!(a.rules.fingerprint(), b.rules.fingerprint());
    let data = export_runtime_rules(&a, StripMode::Bindings).unwrap();
    let read = read_runtime_rules(&data).unwrap();
    assert_eq!(read.rules.fingerprint(), a.rules.fingerprint());
    let bad = ini.replace("Wallet(30),Ammo(2),Wallet(30)", &["Ammo(1)"; 17].join(","));
    assert!(compile_ini("bad", &bad).is_err());
}

#[test]
fn multi_step_commit_is_once_and_sequence_cannot_bypass_empty_balance() {
    for queued in [true, false] {
        for sequence in [true, false] {
            let effect = if sequence {
                "Effects=Chain
[Effect:Chain]
Sequence=Write
[Effect:Write]
Op=Eff_AddCounter(OwnerHouse,Done,1)"
            } else {
                "Effects=Eff_AddCounter(OwnerHouse,Done,1)"
            };
            let ini = bill("PayOnCast", 30, 2, queued).replace(
                "Effects=Eff_AddCounter(OwnerHouse,Done,1)",
                &format!(
                    "CastSteps=Payment,Wait
[CastStep:Payment]
{effect}
[CastStep:Wait]
Input=Cell
Effects=Eff_AddCounter(OwnerHouse,Done,1)"
                ),
            );
            let (mut sim, ids) = setup_raw(&ini);
            sim.step(&[spawn(&ids, "Shooter", 0, 1)]).unwrap();
            let who = sim.entities().next().unwrap();
            let shot = ids.ability("Shot").unwrap();
            let wallet = ids.counter("Wallet").unwrap();
            let balance = |s: &Sim| {
                (
                    house_wallet(s, wallet),
                    s.counter(ScopeTarget::Entity(who), ids.counter("Ammo").unwrap())
                        .unwrap(),
                    house_wallet(s, ids.counter("Done").unwrap()),
                )
            };
            let id = sim
                .step_with_ability_receipts(&[request(who, shot)])
                .unwrap()
                .1
                .single(0);
            run_frames(&mut sim, 8);
            assert_eq!(balance(&sim), (30, 2, 0));
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: wallet,
                delta: 30,
            }])
            .unwrap();
            run_frames(&mut sim, 3);
            assert_eq!(balance(&sim), (0, 0, 1));
            sim.step(&[Command::CancelOperation {
                house: HouseId(0),
                operation: id.unwrap(),
            }])
            .unwrap();
            assert_eq!(balance(&sim), (0, 0, 1));
        }
    }
}

#[test]
fn waking_one_account_cannot_partially_pay_or_miss_the_other_wakeup() {
    for queued in [true, false] {
        let (mut sim, ids) = setup_raw(&bill("PayOnCast", 0, 0, queued));
        sim.step(&[spawn(&ids, "Shooter", 0, 1)]).unwrap();
        let who = sim.entities().next().unwrap();
        let ammo = ids.counter("Ammo").unwrap();
        let wallet = ids.counter("Wallet").unwrap();
        sim.step(&[request(who, ids.ability("Shot").unwrap())])
            .unwrap();
        run_frames(&mut sim, 6);
        let fund = Command::AddCounter {
            target: ScopeTarget::Entity(who),
            counter: ammo,
            delta: 2,
        };
        sim.step(&[fund]).unwrap();
        run_frames(&mut sim, 3);
        assert_eq!(sim.counter(ScopeTarget::Entity(who), ammo), Some(2));
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: wallet,
            delta: 60,
        }])
        .unwrap();
        run_frames(&mut sim, 4);
        assert_eq!(sim.counter(ScopeTarget::Entity(who), ammo), Some(0));
        assert_eq!(house_wallet(&sim, wallet), 0);
        assert_eq!(house_wallet(&sim, ids.counter("Done").unwrap()), 1);
    }
}

#[test]
fn sparse_installments_credit_only_actual_whole_units() {
    for queued in [false, true] {
        let ini = bill("DuringCharge", 60, 2, queued)
            .replace("ChargeTime=4", "ChargeTime=1000")
            .replace("Wallet(30),Ammo(2),Wallet(30)", "Wallet(3),Ammo(2)");
        let (mut sim, ids) = setup_raw(&ini);
        sim.step(&[spawn(&ids, "Shooter", 0, 1)]).unwrap();
        let who = sim.entities().next().unwrap();
        let id = sim
            .step_with_ability_receipts(&[request(who, ids.ability("Shot").unwrap())])
            .unwrap()
            .1
            .single(0);
        let wallet = ids.counter("Wallet").unwrap();
        let ammo = ids.counter("Ammo").unwrap();
        run_frames(&mut sim, 333);
        assert_eq!(house_wallet(&sim, wallet), 60);
        run_frames(&mut sim, 1);
        assert_eq!(house_wallet(&sim, wallet), 59);
        assert_eq!(sim.counter(ScopeTarget::Entity(who), ammo), Some(2));
        run_frames(&mut sim, 166);
        assert_eq!(sim.counter(ScopeTarget::Entity(who), ammo), Some(1));
        sim.step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: id.unwrap(),
        }])
        .unwrap();
        assert_eq!(house_wallet(&sim, wallet), 60);
        assert_eq!(sim.counter(ScopeTarget::Entity(who), ammo), Some(2));
    }
}

#[test]
fn stock_recovery_is_one_bounded_order_and_full_stock_stops_the_clock() {
    let ini = "[Counter:Stock]
Scope=Entity
Min=0
Max=2
Initial=0
[Counter:Delivered]
Scope=House
Min=0
Max=8
Initial=0
[Counter:Power]
Scope=Entity
Min=0
Max=2
Initial=0
[Entity:Station]
Abilities=Refill,Spend
Counters=Stock,Power
Events=Freeze,Boost
[Event:Freeze]
Event=OnCounterChanged(Power)
Condition=Cond_ValueLT(Counter(Self,Power),2)
Effect=Eff_SetModifier(Self,Self,RechargeSpeed,0)
[Event:Boost]
Event=OnCounterChanged(Power)
Condition=Cond_ValueGTE(Counter(Self,Power),2)
Effect=Eff_SetModifier(Self,Self,RechargeSpeed,200%)
[QueueManager:Supply]
Scope=Entity
Capacity=1
[Ability:Refill]
TriggerMode=Auto
QueueManager=Supply
ChargeTime=10
StartCondition=Cond_ValueLT(Counter(Self,Stock),2)
Effects=Eff_AddCounter(Self,Stock,1)
[Ability:Spend]
TriggerMode=Active
Cooldown=3
Cost=Stock(1)
CostMode=Prepay
Effects=Eff_AddCounter(OwnerHouse,Delivered,1)";
    let (mut sim, ids) = setup_raw(ini);
    sim.step(&[spawn(&ids, "Station", 0, 2)]).unwrap();
    let station = sim.entities().next().unwrap();
    let spend = request(station, ids.ability("Spend").unwrap());
    let power = Command::AddCounter {
        target: ScopeTarget::Entity(station),
        counter: ids.counter("Power").unwrap(),
        delta: 1,
    };
    let stock = |sim: &Sim| {
        sim.counter(ScopeTarget::Entity(station), ids.counter("Stock").unwrap())
            .unwrap()
    };
    let delivered = |sim: &Sim| house_wallet(sim, ids.counter("Delivered").unwrap());
    sim.step(std::slice::from_ref(&spend)).unwrap();
    assert_eq!(delivered(&sim), 0);
    run_frames(&mut sim, 2);
    sim.step(std::slice::from_ref(&power)).unwrap();
    let before = sim.production_queue(station);
    assert_eq!(before.len(), 1);
    run_frames(&mut sim, 20);
    assert_eq!(stock(&sim), 0);
    assert_eq!(sim.production_queue(station)[0].id, before[0].id);
    sim.step(&[power]).unwrap();
    run_frames(&mut sim, 4);
    assert_eq!(stock(&sim), 1);
    run_frames(&mut sim, 8);
    assert_eq!(stock(&sim), 2);
    assert!(sim.production_queue(station).is_empty());
    run_frames(&mut sim, 80);
    assert!(sim.production_queue(station).is_empty());
    sim.step(std::slice::from_ref(&spend)).unwrap();
    assert_eq!((stock(&sim), delivered(&sim)), (1, 1));
    sim.step(std::slice::from_ref(&spend)).unwrap();
    assert_eq!((stock(&sim), delivered(&sim)), (1, 1));
    run_frames(&mut sim, 1);
    sim.step(&[spend]).unwrap();
    assert_eq!((stock(&sim), delivered(&sim)), (0, 2));
    run_frames(&mut sim, 13);
    assert_eq!((stock(&sim), delivered(&sim)), (2, 2));
    assert!(sim.production_queue(station).is_empty());
}

const AIM_SEQUENCE: &str = r#"
[Counter:Wallet]
Scope=House
Min=0
Max=100
Initial=100
[Counter:Ammo]
Scope=Entity
Min=0
Max=1
Initial=1
[Counter:Done]
Scope=House
Min=0
Max=8
Initial=0
[Entity:Shooter]
Counters=Ammo
Abilities=Shot,After
Events=OnShot
[Entity:Dummy]
Vitality.MaxHP=100
[Filter:Foes]
AllowRelation=Enemy
[SearchArea:Range]
Radius=6
TargetFilter=Foes
[Ability:Shot]
TriggerMode=Active,Auto
SearchArea=Range
ChargeTime=4
CostMode=PayOnCast
Cost=Wallet(10),Ammo(1)
Cooldown=100
CastSteps=Pick
[CastStep:Pick]
Input=Entity
Effects=Eff_DealDamage(Target,10)
[Event:OnShot]
Event=OnFire
Effect=Eff_EnqueueAbility(Self,After)
[QueueManager:Work]
Capacity=1
[Ability:After]
QueueManager=Work
ChargeTime=2
CostMode=PayOnCast
Cost=Wallet(5)
Effects=Eff_AddCounter(OwnerHouse,Done,1)
"#;

#[test]
fn one_skill_can_acquire_before_or_after_charging_and_chain_only_on_release() {
    use engine_sim::{AbilityTarget, CastPhase};
    for aim_first in [true, false] {
        for lose_target in [false, true] {
            let (mut sim, ids) = setup_raw(AIM_SEQUENCE);
            let ability = ids.ability("Shot").unwrap();
            sim.step(&[spawn(&ids, "Shooter", 0, 0)]).unwrap();
            let caster = sim.entities().next().unwrap();
            let balance = |s: &Sim| {
                (
                    house_wallet(s, ids.counter("Wallet").unwrap()),
                    s.counter(ScopeTarget::Entity(caster), ids.counter("Ammo").unwrap())
                        .unwrap(),
                    house_wallet(s, ids.counter("Done").unwrap()),
                )
            };
            if !aim_first {
                sim.step(&[request(caster, ability)]).unwrap();
                run_frames(&mut sim, 5);
                assert_eq!(
                    sim.cast_sessions(caster)[0].phase,
                    CastPhase::WaitingForTarget
                );
            }
            sim.step(&[spawn(&ids, "Dummy", 1, 3)]).unwrap();
            let victim = sim.entities().nth(1).unwrap();
            run_frames(&mut sim, 1);
            assert_eq!(balance(&sim), (100, 1, 0));
            let pending = &sim.cast_sessions(caster)[0];
            if aim_first {
                assert_eq!(pending.phase, CastPhase::Charging);
                assert!(pending.charged_frames < pending.charge_frames);
            } else {
                assert_eq!(pending.phase, CastPhase::WaitingForTarget);
                assert_eq!(pending.charged_frames, 4);
            }
            let input = Command::SelectAbilityTarget {
                stage: pending.stage,
                attempt: pending.attempt,
                house: HouseId(0),
                caster: caster.into(),
                cast: pending.id,
                target: AbilityTarget::Entity(victim),
            };
            if lose_target {
                sim.step(&[Command::Despawn { entity: victim }]).unwrap();
            }
            if !aim_first {
                sim.step(&[input]).unwrap();
            }
            for _ in 0..6 {
                if balance(&sim).0 != 100 {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            if !lose_target {
                assert_eq!(balance(&sim), (90, 0, 0));
                assert_eq!(sim.health(victim), Some((90, 100)));
            }
            run_frames(&mut sim, 8);
            assert_eq!(
                balance(&sim),
                if lose_target { (100, 1, 0) } else { (85, 0, 1) }
            );
        }
    }
}

#[test]
fn lifecycle_tracks_only_real_effects_and_closes_the_original_admission() {
    use engine_sim::OperationPhase::{Cancelled, Completed, FirstEffect, Waiting};
    for queued in [false, true] {
        let input = bill("Prepay", 120, 4, queued);
        let (mut sim, ids) = setup_raw(&input);
        let (mut plain, _) = setup_raw(&input);
        sim.set_presentation_enabled(true);
        let setup = [spawn(&ids, "Shooter", 0, 1)];
        sim.step(&setup).unwrap();
        plain.step(&setup).unwrap();
        let who = sim.entities().next().unwrap();
        let command = request(who, ids.ability("Shot").unwrap());
        let wrong = Command::RequestAbility {
            caster: who.into(),
            house: HouseId(1),
            ability: ids.ability("Shot").unwrap(),
        };
        let origin = HouseId(0);
        let phases = |sim: &Sim, frame, operation| {
            assert!(sim.operation_feedback(HouseId(1)).next().is_none());
            sim.operation_feedback(origin)
                .map(|u| {
                    assert_eq!(
                        (u.issued_frame, u.command, u.operation),
                        (frame, 1, operation)
                    );
                    u.phase
                })
                .collect::<Vec<_>>()
        };
        let mut step = |sim: &mut Sim, commands: &[Command]| {
            plain.step(commands).unwrap();
            let (_, r) = sim.step_with_ability_receipts(commands).unwrap();
            assert_eq!(plain.state_hash(), sim.state_hash());
            assert!(plain.operation_feedback(origin).next().is_none());
            r
        };
        for cancel in [true, false] {
            let result = step(&mut sim, &[wrong.clone(), command.clone()]);
            let frame = sim.frame();
            let id = result.single(1).unwrap();
            assert_eq!(phases(&sim, frame, id), [Waiting]);
            if cancel {
                step(
                    &mut sim,
                    &[Command::CancelOperation {
                        house: origin,
                        operation: id,
                    }],
                );
                assert_eq!(phases(&sim, frame, id), [Cancelled]);
            } else {
                let mut updates = Vec::new();
                for _ in 0..10 {
                    step(&mut sim, &[]);
                    updates.extend(phases(&sim, frame, id));
                }
                assert_eq!(updates, [FirstEffect, Completed]);
            }
        }
    }
}
