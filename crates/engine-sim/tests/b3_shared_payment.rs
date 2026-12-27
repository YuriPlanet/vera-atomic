// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-B3 shared-payment regression suite.
//!
//! Pure-INI black-box coverage for the payment-point guarantees called out in
//! `docs/milestones/m10-ability-design.md` B3:
//!
//! * one payment point merges debits by account + counter and checks the total
//!   against the counter minimum before any write is committed;
//! * an over-budget or floor-violating payment is rejected with zero debit and
//!   no partial deduction;
//! * house funds and an entity-scoped ammo account never cross-debit when one
//!   side is short;
//! * prepay / installment / commit payment each exercise wait, resume, cancel
//!   and refund;
//! * a single-cost operation stays compact and debits exactly once; an instant
//!   single shot leaves no resident cast session;
//! * refunds from several operations cancelled in one frame are coalesced by
//!   account + counter and credited exactly once.

#[path = "b3_shared_payment/bundles.rs"]
mod bundles;
#[path = "b3_shared_payment/dispatch.rs"]
mod dispatch;
#[path = "b3_shared_payment/routing.rs"]
mod routing;

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, OperationId, Position, ScopeTarget, Sim};

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|x| {
                    (0..16).map(move |y| {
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

fn setup_raw(ini: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("b3-shared-payment.ini", ini).unwrap();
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
        map(),
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i64) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn request(caster: engine_sim::EntityId, ability: engine_schema::AbilityId) -> Command {
    Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }
}

fn house_wallet(sim: &Sim, wallet: engine_schema::CounterId) -> i64 {
    sim.counter(ScopeTarget::House(HouseId(0)), wallet)
        .expect("house wallet")
}

fn run_frames(sim: &mut Sim, frames: u32) {
    for _ in 0..frames {
        sim.step(&[]).unwrap();
    }
}

/// An over-budget prepay is rejected at admission: the whole payment point is
/// refused, the balance is untouched and no effect or session is created. The
/// same holds when the projected balance would cross the counter minimum.
#[test]
fn over_budget_payment_rejects_without_any_debit_or_partial() {
    for (minimum, initial, cost) in [(0_i64, 100_i64, 120_i64), (20, 25, 30), (0, 10, 11)] {
        let ini = format!(
            "\
[Counter:Wallet]\nScope=House\nMin={minimum}\nMax=200\nInitial={initial}\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:Caster]\nAbilities=Big\n\
[Ability:Big]\nTriggerMode=Active\nChargeTime=1\nCostMode=Prepay\nCost=Wallet({cost})\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n"
        );
        let (mut sim, symbols) = setup_raw(&ini);
        sim.step(&[spawn(&symbols, "Caster", 0, 1)]).unwrap();
        let caster = sim.entities().next().unwrap();
        let wallet = symbols.counter("Wallet").unwrap();
        let done = symbols.counter("Done").unwrap();
        let ability = symbols.ability("Big").unwrap();

        let receipt = sim
            .step_with_ability_receipts(&[request(caster, ability)])
            .unwrap()
            .1
            .single(0);
        assert!(
            receipt.is_none(),
            "cost {cost} against {initial} (min {minimum}) must not be admitted"
        );
        assert_eq!(house_wallet(&sim, wallet), initial, "no partial debit");
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(0));
        assert!(sim.cast_sessions(caster).is_empty());
    }
}

/// At one commit point the cast fee and an enqueued order's prepay are merged
/// into a single total check. With 100 against 120 total neither fee is
/// deducted and nothing is enqueued; with 120 both are paid in one commit and
/// exactly one order exists. This is the engine's current expression of
/// "same payment point, merge by account/counter, check the total".
#[test]
fn same_payment_point_merges_cast_fee_and_enqueued_prepay_total() {
    // The cast commit carries a 60 fee and the enqueued order prepays another
    // 60. The payment point merges them into a 120 total check: 100 rejects
    // both (no partial debit, no enqueue, no cooldown); 120 pays both in one
    // commit and leaves exactly one order.
    for sequence in [false, true] {
        for (initial, expect_wallet, expect_queue) in
            [(100_i64, 100_i64, 0_usize), (120_i64, 0_i64, 1_usize)]
        {
            let effect = if sequence {
                "Chain"
            } else {
                "Eff_EnqueueAbility(Self,Build)"
            };
            let ini = format!(
                "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=200\nInitial={initial}\n\
[Entity:Factory]\nAbilities=Cast,Build\n\
[Entity:Unit]\n\
[QueueManager:Q]\nScope=Entity\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=10\n\
CostMode=Prepay\nCost=Wallet(60)\nProduceEntity=Unit\n\
[Ability:Cast]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Wallet(60)\n\
Cooldown=20\nEffects={effect}\n\
[Effect:Chain]\nSequence=Queue\n\
[Effect:Queue]\nOp=Eff_EnqueueAbility(Self,Build)\n"
            );
            let (mut sim, symbols) = setup_raw(&ini);
            sim.step(&[spawn(&symbols, "Factory", 0, 1)]).unwrap();
            let factory = sim.entities().next().unwrap();
            let wallet = symbols.counter("Wallet").unwrap();
            let cast = symbols.ability("Cast").unwrap();

            sim.step(&[request(factory, cast)]).unwrap();
            run_frames(&mut sim, 8);
            assert_eq!(
                house_wallet(&sim, wallet),
                expect_wallet,
                "sequence={sequence} initial={initial}: merged total check"
            );
            assert_eq!(
                sim.production_queue(factory).len(),
                expect_queue,
                "sequence={sequence} initial={initial}: enqueue only on full total"
            );
            if initial == 100 {
                assert!(
                    sim.ability_cooldown_until(factory, cast).is_none(),
                    "rejected merged payment must not start the cooldown"
                );
            }
        }
    }
}

/// House funds and an entity-scoped ammo account are independent. A payment
/// resolved to one account must never debit the other when that account is
/// short: an entity ammo shortage leaves the house wallet untouched, and a
/// house shortage leaves entity ammo untouched.
#[test]
fn house_and_entity_accounts_are_never_cross_debited() {
    // Entity-scoped ammo cost, house wallet is funded but must not be touched.
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=200\nInitial=100\n\
[Counter:Ammo]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:Shooter]\nAbilities=Shot\nCounters=Ammo\n\
[Ability:Shot]\nTriggerMode=Active\nChargeTime=1\nCostMode=Prepay\nCost=Ammo(1)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim, symbols) = setup_raw(ini);
    sim.step(&[spawn(&symbols, "Shooter", 0, 1)]).unwrap();
    let shooter = sim.entities().next().unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let ammo = symbols.counter("Ammo").unwrap();
    let done = symbols.counter("Done").unwrap();
    let shot = symbols.ability("Shot").unwrap();

    let receipt = sim
        .step_with_ability_receipts(&[request(shooter, shot)])
        .unwrap()
        .1
        .single(0);
    assert!(receipt.is_none(), "zero entity ammo rejects the prepay");
    assert_eq!(house_wallet(&sim, wallet), 100, "house wallet untouched");
    assert_eq!(sim.counter(ScopeTarget::Entity(shooter), ammo), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(0));

    // Fund the entity account: the same operation now admits and debits ammo
    // only; the house wallet still does not move.
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(shooter),
        counter: ammo,
        delta: 1,
    }])
    .unwrap();
    let receipt = sim
        .step_with_ability_receipts(&[request(shooter, shot)])
        .unwrap()
        .1
        .single(0);
    assert!(receipt.is_some(), "funded entity ammo admits the operation");
    run_frames(&mut sim, 4);
    assert_eq!(
        sim.counter(ScopeTarget::Entity(shooter), ammo),
        Some(0),
        "exactly one entity ammo consumed"
    );
    assert_eq!(
        house_wallet(&sim, wallet),
        100,
        "house wallet never debited"
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(1));

    // Symmetric: a house-scoped cost with an empty house wallet must not touch
    // a funded entity ammo account.
    let ini2 = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=200\nInitial=0\n\
[Counter:Ammo]\nScope=Entity\nMin=0\nMax=10\nInitial=5\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:Shooter]\nAbilities=Shot\nCounters=Ammo\n\
[Ability:Shot]\nTriggerMode=Active\nChargeTime=1\nCostMode=Prepay\nCost=Wallet(1)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim2, symbols2) = setup_raw(ini2);
    sim2.step(&[spawn(&symbols2, "Shooter", 0, 1)]).unwrap();
    let shooter2 = sim2.entities().next().unwrap();
    let wallet2 = symbols2.counter("Wallet").unwrap();
    let ammo2 = symbols2.counter("Ammo").unwrap();
    let shot2 = symbols2.ability("Shot").unwrap();
    let receipt = sim2
        .step_with_ability_receipts(&[request(shooter2, shot2)])
        .unwrap()
        .1
        .single(0);
    assert!(receipt.is_none(), "empty house wallet rejects the prepay");
    assert_eq!(house_wallet(&sim2, wallet2), 0);
    assert_eq!(
        sim2.counter(ScopeTarget::Entity(shooter2), ammo2),
        Some(5),
        "entity ammo must not be cross-debited"
    );
}

/// Two operations sharing one house wallet contend for funds. The waiting
/// operation never deducts a partial amount; crediting the exact remainder
/// wakes it and it pays once.
#[test]
fn shared_wallet_waiting_operation_never_partially_debits() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=200\nInitial=100\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:A]\nAbilities=Pay\n\
[Entity:B]\nAbilities=Pay\n\
[Ability:Pay]\nTriggerMode=Active\nChargeTime=1\nCostMode=PayOnCast\nCost=Wallet(60)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim, symbols) = setup_raw(ini);
    sim.step(&[spawn(&symbols, "A", 0, 1), spawn(&symbols, "B", 0, 3)])
        .unwrap();
    let a = sim
        .entities()
        .find(|&id| sim.template(id) == Some(symbols.template("A").unwrap()))
        .unwrap();
    let b = sim
        .entities()
        .find(|&id| sim.template(id) == Some(symbols.template("B").unwrap()))
        .unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let done = symbols.counter("Done").unwrap();
    let pay = symbols.ability("Pay").unwrap();

    sim.step(&[request(a, pay)]).unwrap();
    sim.step(&[request(b, pay)]).unwrap();
    // A pays 60, leaving 40; B's 60 cannot be covered and must not partially pay.
    for _ in 0..10 {
        if sim.counter(ScopeTarget::House(HouseId(0)), done) == Some(1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(house_wallet(&sim, wallet), 40);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(1));
    // Let B reach its commit point and enter the funds wait.
    let mut b_waiting = false;
    for _ in 0..10 {
        if sim
            .observe_ability(HouseId(0), b, pay)
            .is_ok_and(|v| v.waiting_for_funds)
        {
            b_waiting = true;
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(b_waiting, "B waits for the shared wallet");
    assert_eq!(house_wallet(&sim, wallet), 40, "no partial debit from B");

    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: wallet,
        delta: 20,
    }])
    .unwrap();
    for _ in 0..10 {
        if sim.counter(ScopeTarget::House(HouseId(0)), done) == Some(2) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(house_wallet(&sim, wallet), 0);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(2));
}

/// Prepay / installment / commit payment each cover wait, resume, cancel and
/// refund through the public command and view surface.
#[test]
fn prepay_installment_commit_wait_resume_cancel_refund() {
    // --- Prepay: upfront debit, cancel before completion refunds in full. ---
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=200\nInitial=100\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:Caster]\nAbilities=Act\n\
[Ability:Act]\nTriggerMode=Active\nChargeTime=6\nCostMode=Prepay\nCost=Wallet(20)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim, symbols) = setup_raw(ini);
    sim.step(&[spawn(&symbols, "Caster", 0, 1)]).unwrap();
    let caster = sim.entities().next().unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let done = symbols.counter("Done").unwrap();
    let act = symbols.ability("Act").unwrap();
    let op = sim
        .step_with_ability_receipts(&[request(caster, act)])
        .unwrap()
        .1
        .single(0);
    let op = op.expect("prepay admitted");
    assert_eq!(house_wallet(&sim, wallet), 80, "prepay debits upfront");
    sim.step(&[Command::CancelOperation {
        house: HouseId(0),
        operation: op,
    }])
    .unwrap();
    assert_eq!(house_wallet(&sim, wallet), 100, "prepay refunded on cancel");
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(0));

    // --- Installment: short funds pause the clock; credit resumes; cancel
    // refunds every installment already paid. ---
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=200\nInitial=0\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:Caster]\nAbilities=Act\n\
[Ability:Act]\nTriggerMode=Active\nChargeTime=6\nCostMode=DuringCharge\nCost=Wallet(40)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim, symbols) = setup_raw(ini);
    sim.step(&[spawn(&symbols, "Caster", 0, 1)]).unwrap();
    let caster = sim.entities().next().unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let done = symbols.counter("Done").unwrap();
    let act = symbols.ability("Act").unwrap();
    let op = sim
        .step_with_ability_receipts(&[request(caster, act)])
        .unwrap()
        .1
        .single(0);
    let op = op.expect("installment admitted");
    run_frames(&mut sim, 4);
    let view = sim.observe_ability(HouseId(0), caster, act).unwrap();
    assert!(view.waiting_for_funds, "zero wallet pauses installments");
    assert_eq!(house_wallet(&sim, wallet), 0);

    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: wallet,
        delta: 40,
    }])
    .unwrap();
    // Let at least one installment settle, but cancel before the 6-frame
    // charge completes so the operation is still cancellable.
    for _ in 0..3 {
        if house_wallet(&sim, wallet) < 40 {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let paid_before_cancel = 40 - house_wallet(&sim, wallet);
    assert!(paid_before_cancel > 0, "installments resumed after credit");
    sim.step(&[Command::CancelOperation {
        house: HouseId(0),
        operation: op,
    }])
    .unwrap();
    assert_eq!(
        house_wallet(&sim, wallet),
        40,
        "paid installments refunded on cancel"
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(0));

    // --- Commit (PayOnCast): nothing is debited before the cast commits;
    // shortage waits; funding pays exactly once; cancel before commit refunds
    // nothing because nothing was paid. ---
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=200\nInitial=0\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:Caster]\nAbilities=Act\n\
[Ability:Act]\nTriggerMode=Active\nChargeTime=2\nCostMode=PayOnCast\nCost=Wallet(30)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim, symbols) = setup_raw(ini);
    sim.step(&[spawn(&symbols, "Caster", 0, 1)]).unwrap();
    let caster = sim.entities().next().unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let done = symbols.counter("Done").unwrap();
    let act = symbols.ability("Act").unwrap();
    let op = sim
        .step_with_ability_receipts(&[request(caster, act)])
        .unwrap()
        .1
        .single(0);
    let op = op.expect("commit payment admitted");
    for _ in 0..10 {
        if sim
            .observe_ability(HouseId(0), caster, act)
            .is_ok_and(|v| v.waiting_for_funds)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(house_wallet(&sim, wallet), 0, "no debit before commit");
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(0));
    sim.step(&[Command::CancelOperation {
        house: HouseId(0),
        operation: op,
    }])
    .unwrap();
    assert_eq!(
        house_wallet(&sim, wallet),
        0,
        "cancel before commit refunds zero"
    );
    assert!(sim.cast_sessions(caster).is_empty());

    // A fresh commit-payment operation waits for funds, then pays exactly
    // once when credited and completes; a late cancel cannot refund it.
    let op = sim
        .step_with_ability_receipts(&[request(caster, act)])
        .unwrap()
        .1
        .single(0);
    let op = op.expect("second commit admitted");
    for _ in 0..10 {
        if sim
            .observe_ability(HouseId(0), caster, act)
            .is_ok_and(|v| v.waiting_for_funds)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        house_wallet(&sim, wallet),
        0,
        "still no debit before funding"
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: wallet,
        delta: 30,
    }])
    .unwrap();
    for _ in 0..10 {
        if sim.counter(ScopeTarget::House(HouseId(0)), done) == Some(1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(house_wallet(&sim, wallet), 0, "commit fee paid once");
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(1));
    // Completion locks the fee: a late cancel cannot refund it.
    sim.step(&[Command::CancelOperation {
        house: HouseId(0),
        operation: op,
    }])
    .unwrap();
    assert_eq!(
        house_wallet(&sim, wallet),
        0,
        "completed commit is not refunded"
    );
}

/// A free ability stays compact (no payment, no resident session) and a
/// single-cost instant ability debits exactly once; extra frames do not
/// duplicate the charge.
#[test]
fn single_cost_operation_is_compact_and_debits_once() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=200\nInitial=100\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:Caster]\nAbilities=Free,Paid\n\
[Ability:Free]\nTriggerMode=Active\nChargeTime=0\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n\
[Ability:Paid]\nTriggerMode=Active\nChargeTime=0\nCostMode=Prepay\nCost=Wallet(20)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim, symbols) = setup_raw(ini);
    sim.step(&[spawn(&symbols, "Caster", 0, 1)]).unwrap();
    let caster = sim.entities().next().unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let done = symbols.counter("Done").unwrap();
    let free = symbols.ability("Free").unwrap();
    let paid = symbols.ability("Paid").unwrap();

    sim.step(&[request(caster, free)]).unwrap();
    run_frames(&mut sim, 4);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(1));
    assert_eq!(
        house_wallet(&sim, wallet),
        100,
        "free ability debits nothing"
    );
    assert!(
        sim.cast_sessions(caster).is_empty(),
        "instant free shot leaves no session"
    );

    sim.step(&[request(caster, paid)]).unwrap();
    run_frames(&mut sim, 4);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(2));
    assert_eq!(house_wallet(&sim, wallet), 80, "single cost debited once");
    assert!(
        sim.cast_sessions(caster).is_empty(),
        "instant paid shot leaves no session"
    );
    run_frames(&mut sim, 6);
    assert_eq!(
        house_wallet(&sim, wallet),
        80,
        "no duplicate debit on later frames"
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(2));
}

/// Two prepaid operations cancelled in the same frame have their refunds
/// coalesced by account + counter and credited exactly once: the wallet returns
/// to its original balance rather than double-crediting or staying partial.
#[test]
fn same_frame_prepay_cancels_coalesce_refund_once() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=200\nInitial=100\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:A]\nAbilities=Pay\n\
[Entity:B]\nAbilities=Pay\n\
[Ability:Pay]\nTriggerMode=Active\nChargeTime=20\nCostMode=Prepay\nCost=Wallet(20)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim, symbols) = setup_raw(ini);
    sim.step(&[spawn(&symbols, "A", 0, 1), spawn(&symbols, "B", 0, 3)])
        .unwrap();
    let a = sim
        .entities()
        .find(|&id| sim.template(id) == Some(symbols.template("A").unwrap()))
        .unwrap();
    let b = sim
        .entities()
        .find(|&id| sim.template(id) == Some(symbols.template("B").unwrap()))
        .unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let pay = symbols.ability("Pay").unwrap();

    let op_a = sim
        .step_with_ability_receipts(&[request(a, pay)])
        .unwrap()
        .1
        .single(0);
    let op_a = op_a.expect("A prepaid");
    let op_b = sim
        .step_with_ability_receipts(&[request(b, pay)])
        .unwrap()
        .1
        .single(0);
    let op_b = op_b.expect("B prepaid");
    assert_eq!(house_wallet(&sim, wallet), 60, "two prepays total 40");

    sim.step(&[
        Command::CancelOperation {
            house: HouseId(0),
            operation: op_a,
        },
        Command::CancelOperation {
            house: HouseId(0),
            operation: op_b,
        },
    ])
    .unwrap();
    run_frames(&mut sim, 3);
    assert_eq!(
        house_wallet(&sim, wallet),
        100,
        "coalesced refunds restore the full balance exactly once"
    );
    assert!(sim.cast_sessions(a).is_empty());
    assert!(sim.cast_sessions(b).is_empty());
}

/// The same merge rule applies to entity-scoped refunds: two entity prepays
/// cancelled together credit the entity counter once for the merged total.
#[test]
fn same_frame_entity_prepay_refunds_coalesce_by_entity_counter() {
    let ini = "\
[Counter:Ammo]\nScope=Entity\nMin=0\nMax=20\nInitial=5\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:A]\nAbilities=Pay\nCounters=Ammo\n\
[Entity:B]\nAbilities=Pay\nCounters=Ammo\n\
[Ability:Pay]\nTriggerMode=Active\nChargeTime=20\nCostMode=Prepay\nCost=Ammo(2)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim, symbols) = setup_raw(ini);
    sim.step(&[spawn(&symbols, "A", 0, 1), spawn(&symbols, "B", 0, 3)])
        .unwrap();
    let a = sim
        .entities()
        .find(|&id| sim.template(id) == Some(symbols.template("A").unwrap()))
        .unwrap();
    let b = sim
        .entities()
        .find(|&id| sim.template(id) == Some(symbols.template("B").unwrap()))
        .unwrap();
    let ammo = symbols.counter("Ammo").unwrap();
    let pay = symbols.ability("Pay").unwrap();

    let op_a = sim
        .step_with_ability_receipts(&[request(a, pay)])
        .unwrap()
        .1
        .single(0);
    let op_a = op_a.expect("A prepaid");
    let op_b = sim
        .step_with_ability_receipts(&[request(b, pay)])
        .unwrap()
        .1
        .single(0);
    let op_b = op_b.expect("B prepaid");
    assert_eq!(sim.counter(ScopeTarget::Entity(a), ammo), Some(3));
    assert_eq!(sim.counter(ScopeTarget::Entity(b), ammo), Some(3));

    sim.step(&[
        Command::CancelOperation {
            house: HouseId(0),
            operation: op_a,
        },
        Command::CancelOperation {
            house: HouseId(0),
            operation: op_b,
        },
    ])
    .unwrap();
    run_frames(&mut sim, 3);
    assert_eq!(sim.counter(ScopeTarget::Entity(a), ammo), Some(5));
    assert_eq!(sim.counter(ScopeTarget::Entity(b), ammo), Some(5));
}

/// A payment that would push a counter below its minimum is refused even when
/// the raw balance looks positive; the minimum floor is part of the total
/// check and the balance is unchanged.
#[test]
fn minimum_floor_is_part_of_the_total_payment_check() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=20\nMax=200\nInitial=25\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:Caster]\nAbilities=Pay\n\
[Ability:Pay]\nTriggerMode=Active\nChargeTime=1\nCostMode=Prepay\nCost=Wallet(6)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let (mut sim, symbols) = setup_raw(ini);
    sim.step(&[spawn(&symbols, "Caster", 0, 1)]).unwrap();
    let caster = sim.entities().next().unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let done = symbols.counter("Done").unwrap();
    let pay = symbols.ability("Pay").unwrap();
    let receipt = sim
        .step_with_ability_receipts(&[request(caster, pay)])
        .unwrap()
        .1
        .single(0);
    assert!(
        receipt.is_none(),
        "25 - 6 = 19 below Min=20 must be refused"
    );
    assert_eq!(house_wallet(&sim, wallet), 25);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(0));
}

/// The operation id returned by a receipt is usable for cancellation and the
/// refund follows the original resolved account (house vs entity).
#[test]
fn cancel_uses_receipt_operation_and_refunds_original_account() {
    for scope in ["House", "Entity"] {
        let mount = if scope == "Entity" {
            "Counters=Wallet\n"
        } else {
            ""
        };
        let ini = format!(
            "\
[Counter:Wallet]\nScope={scope}\nMin=0\nMax=200\nInitial=50\n\
[Counter:Done]\nScope=House\nMin=0\nMax=20\nInitial=0\n\
[Entity:Caster]\nAbilities=Pay\n{mount}\
[Ability:Pay]\nTriggerMode=Active\nChargeTime=20\nCostMode=Prepay\nCost=Wallet(15)\n\
Effects=Eff_AddCounter(OwnerHouse,Done,1)\n"
        );
        let (mut sim, symbols) = setup_raw(&ini);
        sim.step(&[spawn(&symbols, "Caster", 0, 1)]).unwrap();
        let caster = sim.entities().next().unwrap();
        let wallet = symbols.counter("Wallet").unwrap();
        let pay = symbols.ability("Pay").unwrap();
        let account = if scope == "House" {
            ScopeTarget::House(HouseId(0))
        } else {
            ScopeTarget::Entity(caster)
        };
        let op = sim
            .step_with_ability_receipts(&[request(caster, pay)])
            .unwrap()
            .1
            .single(0);
        let op = op.expect("prepay admitted");
        assert_eq!(sim.counter(account, wallet), Some(35));
        sim.step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: op,
        }])
        .unwrap();
        run_frames(&mut sim, 2);
        assert_eq!(
            sim.counter(account, wallet),
            Some(50),
            "{scope}: refund returns to the original resolved account"
        );
        assert!(matches!(op, OperationId::Cast { .. }));
    }
}
