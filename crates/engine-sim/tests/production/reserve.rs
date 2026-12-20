// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const RULES: &str = "
[Counter:Cash]
Scope=House
Initial=10
Min=0
Max=100000
Reserve.Capacity=5
Reserve.Stores=Depot,Other
Reserve.Items=Stock(Bins,25,Load),Stock(Vault,50,Gems)
[Counter:Bins]
Scope=Entity
Initial=0
Min=0
Max=200
[Counter:Vault]
Scope=Entity
Initial=0
Min=0
Max=200
[Counter:Load]
Scope=Entity
Initial=20
Min=0
Max=20
[Counter:Gems]
Scope=Entity
Initial=3
Min=0
Max=4
[Tag:Other]
[Entity:Depot]
Tags=Other
[Entity:Truck]
Events=Unload
[Event:Unload]
Event=OnSpawn
Effect=Eff_TransferCounterScaled(Self,Load,OwnerHouse,Cash,25)
";

fn setup(ini: &str, stores: u32) -> (Sim, Symbols) {
    let c = compile_ini("reserve.ini", ini).unwrap();
    let mut sim = Sim::new(c.rules, 2);
    let mut cmds: Vec<_> = (0..stores)
        .map(|i| spawn(&c.symbols, "Depot", 0, i as i32))
        .collect();
    cmds.push(spawn(&c.symbols, "Depot", 1, 50));
    cmds.push(spawn(&c.symbols, "Truck", 0, 60));
    sim.step(&cmds).unwrap();
    (sim, c.symbols)
}

fn amount(sim: &Sim, sy: &Symbols, name: &str, slot: Option<usize>) -> i64 {
    let target = slot.map_or(ScopeTarget::House(HouseId(0)), |i| {
        ScopeTarget::Entity(sim.entities().nth(i).unwrap())
    });
    sim.counter(target, sy.counter(name).unwrap()).unwrap()
}

#[test]
fn all_stores_before_discard_and_no_store_is_not_overflow() {
    for (policy, discard) in [
        ("", false),
        ("Reserve.Overflow=Retain", false),
        ("Reserve.Overflow=Discard", true),
    ] {
        for (stores, capacity) in [(0, 5), (1, 0), (1, 5), (3, 5), (5, 5)] {
            let ini = RULES.replace(
                "Reserve.Capacity=5",
                &format!("Reserve.Capacity={capacity}\n{policy}"),
            );
            let (sim, sy) = setup(&ini, stores);
            let n = (i64::from(stores) * capacity).min(20);
            assert_eq!(amount(&sim, &sy, "Cash", None), 10 + 25 * n);
            assert_eq!(
                amount(&sim, &sy, "Load", Some(stores as usize + 1)),
                if discard && stores != 0 { 0 } else { 20 - n }
            );
            assert_eq!(amount(&sim, &sy, "Bins", Some(stores as usize)), 0);
            assert_eq!(
                (0..stores as usize)
                    .map(|i| amount(&sim, &sy, "Bins", Some(i)))
                    .sum::<i64>(),
                n
            );
            assert!(sim.diagnostics().is_empty());
        }
    }
}

#[test]
fn mixed_stock_same_bucket_reordering_and_same_frame_contention() {
    let ini = RULES
        .replace("Initial=20", "Initial=3")
        .replace("Events=Unload", "Events=Unload,Jewels")
        + "\n[Event:Jewels]\nEvent=OnSpawn\nEffect=Eff_TransferCounterScaled(Self,Gems,OwnerHouse,Cash,50)\n";
    for text in [&ini, &ini.replace("Jewels", "ZZZ").replace("Unload", "AAA")] {
        let (sim, sy) = setup(text, 1);
        let a = amount(&sim, &sy, "Bins", Some(0));
        let b = amount(&sim, &sy, "Vault", Some(0));
        assert_eq!(a + b, 5);
        assert_eq!(a + amount(&sim, &sy, "Load", Some(2)), 3);
        assert_eq!(b + amount(&sim, &sy, "Gems", Some(2)), 3);
        assert_eq!(amount(&sim, &sy, "Cash", None), 10 + a * 25 + b * 50);
    }
    let (mut sim, sy) = setup(&RULES.replace("Initial=20", "Initial=2"), 1);
    sim.step(&[spawn(&sy, "Truck", 0, 61), spawn(&sy, "Truck", 0, 62)])
        .unwrap();
    assert_eq!(amount(&sim, &sy, "Cash", None), 135);
    assert_eq!(amount(&sim, &sy, "Load", Some(4)), 1);
}

#[test]
fn malformed_backing_and_overflow_fail_closed() {
    for bad in [
        "Reserve.Overflow=Lose",
        "Reserve.Items=Stock(Bins,0,Load)",
        "Reserve.Items=Stock(Bins,25,Load,Load)",
        "Reserve.Items=Stock(Cash,25,Load)",
        "Reserve.Capacity=201",
        "Reserve.Stores=Depot,Depot",
    ] {
        let key = bad.split_once('=').unwrap().0;
        let ini = RULES
            .lines()
            .filter(|line| !line.starts_with(key))
            .collect::<Vec<_>>()
            .join("\n")
            .replace("[Counter:Cash]", &format!("[Counter:Cash]\n{bad}"));
        assert!(compile_ini("reject.ini", &ini).is_err(), "{bad}");
    }
}

#[test]
fn storage_exhausting_event_budget_cannot_discard_or_credit() {
    let ini = RULES
        .replace(
            "Reserve.Capacity=5",
            "Reserve.Capacity=1\nReserve.Overflow=Discard",
        )
        .replace("Initial=20", "Initial=260")
        .replace("Max=20\n", "Max=260\n");
    let (sim, sy) = setup(&ini, 260);
    assert_eq!(amount(&sim, &sy, "Load", Some(261)), 260);
    assert_eq!(amount(&sim, &sy, "Cash", None), 10);
    assert_eq!(amount(&sim, &sy, "Bins", Some(0)), 0);
    assert!(!sim.diagnostics().is_empty());
}
