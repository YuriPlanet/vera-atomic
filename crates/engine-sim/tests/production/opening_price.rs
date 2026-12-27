// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn rules(scope: &str, initial: i64) -> String {
    RULES
        .replace("SCOPE", scope)
        .replace("INITIAL", &initial.to_string())
        .replace("Cost=Money(40)", "Cost=Money(900),Ore(40)\nCostScale=Quote")
        + r#"
[Counter:Discount]
Scope=House
Min=0
Max=2
Initial=0
[Counter:Ore]
Scope=House
Min=0
Max=1000
Initial=1000
[ValueExpr:Quote]
Expr=IfGTE(Counter(OwnerHouse,Discount),2,0,IfGTE(Counter(OwnerHouse,Discount),1,0.75,1))
"#
}

fn scaled_work() -> String {
    rules("Entity", 2000)
        .replace("ChargeTime=4", "ChargeTime=100")
        .replace("BuildSpeed,2)", "BuildSpeed,WorkRate)")
        + r#"
[ValueExpr:WorkRate]
Expr=PowInt(1.25,Sub(Counter(Self,Fast),1))
"#
}

#[test]
fn powered_work_rates_round_trip_and_only_affect_remaining_work() {
    use engine_schema::vrules::{StripMode, export_runtime_rules, read_runtime_rules};
    let src = scaled_work();
    let c = compile_ini("work.ini", &src).unwrap();
    let bytes = export_runtime_rules(&c, StripMode::All).unwrap();
    let restored = read_runtime_rules(&bytes).unwrap();
    assert_eq!(restored.rules.abilities, c.rules.abilities);
    assert_eq!(restored.rules.value_exprs, c.rules.value_exprs);
    for (n, frames) in [(1, 100), (2, 80), (3, 64)] {
        let mut s = setup_rules(&src);
        let factory = ScopeTarget::Entity(s.factory);
        s.sim.step(&[add(factory, s.fast, n)]).unwrap();
        s.sim.step(&[request(&s)]).unwrap();
        for _ in 1..frames {
            s.sim.step(&[]).unwrap();
        }
        assert_eq!(units(&s), 0);
        s.sim.step(&[]).unwrap();
        assert_eq!(units(&s), 1, "count {n}");
        assert_eq!(money(&s), 1100);
    }
    let mut s = setup_rules(&src);
    let factory = ScopeTarget::Entity(s.factory);
    s.sim.step(&[request(&s)]).unwrap();
    for _ in 1..20 {
        s.sim.step(&[]).unwrap();
    }
    s.sim.step(&[add(factory, s.fast, 2)]).unwrap();
    assert_eq!(money(&s), 2000 - 180);
    for _ in 1..64 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(units(&s), 0);
    s.sim.step(&[]).unwrap();
    assert_eq!(units(&s), 1);
    assert_eq!(money(&s), 1100);
}

const HOUSE: ScopeTarget = ScopeTarget::House(HouseId(0));

#[test]
fn observing_a_new_order_is_bounded_owner_scoped_and_does_not_reprice_work_in_progress() {
    let src = rules("House", 2000);
    let compiled = compile_ini("pricing.ini", &src).unwrap();
    let discount = compiled.symbols.counter("Discount").unwrap();
    let mut s = setup_houses(&src, 2);
    s.sim.step(&[request(&s)]).unwrap();
    s.sim.step(&[add(HOUSE, discount, 1)]).unwrap();
    let before = s.sim.state_hash();
    let mut budget = 100;
    for (house, expected) in [(0, [675, 30]), (1, [900, 40])] {
        let amounts: Vec<_> = s
            .sim
            .observe_ability_costs(HouseId(house), s.ability, &mut budget)
            .unwrap()
            .map(|line| line.amount)
            .collect();
        assert_eq!(amounts, expected);
    }
    assert!(budget < 100);
    assert!(
        s.sim
            .observe_ability_costs(HouseId(2), s.ability, &mut budget)
            .is_err()
    );
    assert!(
        s.sim
            .observe_ability_costs(HouseId(0), s.ability, &mut 0)
            .is_err()
    );
    assert_eq!(s.sim.state_hash(), before);
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(units(&s), 1);
    assert_eq!(money(&s), 1100);
}

#[test]
fn each_order_freezes_all_lines_at_first_positive_work_even_without_cash() {
    for scope in ["Entity", "House"] {
        let src = rules(scope, 0);
        let c = compile_ini("pricing.ini", &src).unwrap();
        let discount = c.symbols.counter("Discount").unwrap();
        let ore = c.symbols.counter("Ore").unwrap();
        let mut s = setup_rules(&src);
        s.sim.step(&[request(&s), request(&s)]).unwrap();
        s.sim.step(&[]).unwrap();
        assert_eq!(money(&s), 0);
        assert_eq!(s.sim.counter(HOUSE, ore), Some(1000));
        s.sim
            .step(&[add(HOUSE, discount, 1), add(HOUSE, s.money, 2000)])
            .unwrap();
        for _ in 0..15 {
            s.sim.step(&[]).unwrap();
        }
        assert_eq!(units(&s), 2);
        assert_eq!(money(&s), 2000 - 900 - 675);
        assert_eq!(s.sim.counter(HOUSE, ore), Some(1000 - 40 - 30));
    }
}

#[test]
fn rate_zero_is_not_opening_and_a_zero_quote_stays_zero() {
    let src = rules("Entity", 0).replace("Money(900),Ore(40)", "Money(900)");
    let discount = compile_ini("pricing.ini", &src)
        .unwrap()
        .symbols
        .counter("Discount")
        .unwrap();
    let mut s = setup_rules(&src);
    let machine = ScopeTarget::Entity(s.factory);
    s.sim.step(&[add(machine, s.stop, 1)]).unwrap();
    s.sim.step(&[request(&s)]).unwrap();
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(s.sim.production_queue(s.factory).len(), 1);
    s.sim.step(&[add(HOUSE, discount, 2)]).unwrap();
    s.sim.step(&[add(machine, s.fast, 1)]).unwrap();
    s.sim.step(&[add(HOUSE, discount, -2)]).unwrap();
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(units(&s), 1);
    assert_eq!(money(&s), 0);
}

#[test]
fn cancel_refunds_the_locked_partial_bill_and_rejects_contextual_prices() {
    let src = rules("Entity", 2000);
    let c = compile_ini("pricing.ini", &src).unwrap();
    let discount = c.symbols.counter("Discount").unwrap();
    let ore = c.symbols.counter("Ore").unwrap();
    let mut s = setup_rules(&src);
    s.sim.step(&[add(HOUSE, discount, 1)]).unwrap();
    s.sim.step(&[request(&s)]).unwrap();
    s.sim.step(&[add(HOUSE, discount, -1)]).unwrap();
    assert_eq!(money(&s), 2000 - 168);
    assert_eq!(s.sim.counter(HOUSE, ore), Some(993));
    let order = s.sim.production_queue(s.factory)[0].id;
    s.sim
        .step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: OperationId::EntityProduction {
                entity: s.factory,
                order,
            },
        }])
        .unwrap();
    assert_eq!(money(&s), 2000);
    assert_eq!(s.sim.counter(HOUSE, ore), Some(1000));
    for bad in [
        src.replace("DuringCharge", "Prepay"),
        src.replace("0.75", "HP(Target)"),
        src.replace("ChargeTime=4", "ChargeTime=0"),
        src.replace("CostScale=Quote", "CostScale=Unknown"),
    ] {
        assert!(compile_ini("bad-price.ini", &bad).is_err());
    }
}

#[test]
fn cost_scale_accepts_pow_int_for_stacked_production_discounts() {
    let src = rules("Entity", 2000).replace(
        "Expr=IfGTE(Counter(OwnerHouse,Discount),2,0,IfGTE(Counter(OwnerHouse,Discount),1,0.75,1))",
        "Expr=PowInt(0.75,Counter(OwnerHouse,Discount))",
    );
    let c = compile_ini("pow-price.ini", &src).unwrap();
    let discount = c.symbols.counter("Discount").unwrap();
    let mut s = setup_rules(&src);
    s.sim.step(&[add(HOUSE, discount, 1)]).unwrap();
    s.sim.step(&[request(&s)]).unwrap();
    for _ in 0..15 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(units(&s), 1);
    assert_eq!(money(&s), 2000 - 675);
}
