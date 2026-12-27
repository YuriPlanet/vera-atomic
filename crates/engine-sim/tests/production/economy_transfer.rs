// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, DiagnosticKind, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn spawn(symbols: &Symbols, template: &str, house: u32, x: i32) -> Command {
    Command::Spawn {
        template: symbols.template(template).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..10)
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
    )
}

const FRACTIONAL: &str = r#"
[Counter:Stock]
Scope=Entity
Min=0
Max=10
Initial=4
[Counter:Bank]
Scope=House
Min=0
Max=125
Initial=0
[Counter:Fraction]
Scope=House
Min=0
Max=4294967295
Initial=0
[Entity:Source]
Events=Unload
[ValueExpr:Rate]
Expr=1.25
[Event:Unload]
Event=OnPeriodicTick(1)
Effect=Eff_TransferCounterScaled(Self,Stock,OwnerHouse,Bank,25,Scale=Rate,Remainder=Fraction,Limit=1)
"#;

#[test]
fn transfer_carries_only_completed_units_by_owner_and_channel() {
    use engine_schema::vrules::{StripMode, export_runtime_rules, read_runtime_rules};
    for limit in [1, 4] {
        let src = FRACTIONAL.replace("Limit=1", &format!("Limit={limit}"));
        let c = compile_ini("transfer.ini", &src).unwrap();
        let rules = read_runtime_rules(&export_runtime_rules(&c, StripMode::All).unwrap())
            .unwrap()
            .rules;
        let stock = c.symbols.counter("Stock").unwrap();
        let money = c.symbols.counter("Bank").unwrap();
        let carry = c.symbols.counter("Fraction").unwrap();
        let mut sim = Sim::try_new_on_map(
            rules,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0
                };
                2
            ],
            map(),
        )
        .unwrap();
        let owner = ScopeTarget::House(HouseId(0));
        let peer = ScopeTarget::House(HouseId(1));
        sim.step(&[spawn(&c.symbols, "Source", 0, 0)]).unwrap();
        for _ in 0..5 {
            sim.step(&[]).unwrap();
            let qty = 4 - sim
                .counter(ScopeTarget::Entity(sim.entities().next().unwrap()), stock)
                .unwrap();
            assert_eq!(sim.counter(owner, money), Some(qty * 125 / 4));
            assert_eq!(sim.counter(owner, carry), Some((qty % 4) << 30));
            assert_eq!(sim.counter(peer, carry), Some(0));
        }
        assert_eq!(sim.counter(owner, money), Some(125));
        sim.step(&[
            spawn(&c.symbols, "Source", 0, 1),
            spawn(&c.symbols, "Source", 1, 2),
        ])
        .unwrap();
        sim.step(&[]).unwrap();
        let ids: Vec<_> = sim.entities().collect();
        assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), stock), Some(4));
        assert_eq!(sim.counter(owner, carry), Some(0));
        assert!(sim.counter(peer, money).unwrap() > 0);
    }
    for bad in [
        FRACTIONAL.replace("Scale=Rate,", ""),
        FRACTIONAL.replace("Remainder=Fraction", "Remainder=Bank"),
        FRACTIONAL.replace("4294967295", "99"),
        FRACTIONAL.replace("Scale=Rate", "Scale=Missing"),
    ] {
        assert!(compile_ini("invalid.ini", &bad).is_err(), "{bad}");
    }
}

#[test]
fn entity_price_without_a_map_reads_only_the_live_owners_plants() {
    let text = FRACTIONAL.replace(
        "Expr=1.25",
        "Expr=Add(1,OwnedCount(Plant,Self))\n[Entity:Plant]",
    );
    let c = compile_ini("live-price.ini", &text).unwrap();
    let money = c.symbols.counter("Bank").unwrap();
    let mut sim = Sim::try_new(c.rules, 2).unwrap();
    sim.step(&[
        spawn(&c.symbols, "Plant", 0, 0),
        spawn(&c.symbols, "Source", 0, 1),
        spawn(&c.symbols, "Source", 1, 2),
    ])
    .unwrap();
    let plant = sim
        .entities()
        .find(|&e| sim.template(e) == c.symbols.template("Plant"))
        .unwrap();
    let balances =
        |sim: &Sim| [0, 1].map(|id| sim.counter(ScopeTarget::House(HouseId(id)), money).unwrap());
    let before = balances(&sim);
    sim.step(&[]).unwrap();
    assert_eq!(balances(&sim), [before[0] + 50, before[1] + 25]);
    let before = balances(&sim);
    sim.step(&[Command::Despawn { entity: plant }]).unwrap();
    assert_eq!(balances(&sim), [before[0] + 25, before[1] + 25]);
}

#[test]
fn periodic_harvest_unloads_only_same_house_and_keeps_remainder() {
    let c = compile_ini(
        "02_harvesting.ini",
        include_str!("../../../engine-schema/tests/fixtures/rule_compiler/02_harvesting.ini"),
    )
    .unwrap();
    let symbols = c.symbols;
    // Same alliance is intentional: SameOwner is stricter than Allied.
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0
        };
        2
    ];
    let mut sim = Sim::try_new_on_map(c.rules, houses, map()).unwrap();
    sim.step(&[
        spawn(&symbols, "OreResource", 0, 2),
        spawn(&symbols, "HARV_EX", 0, 1),
        spawn(&symbols, "PROC_EX", 0, 0),
        spawn(&symbols, "HARV_EX", 1, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let load = symbols.counter("Cnt_OreLoad").unwrap();
    let money = symbols.counter("Money").unwrap();
    let ore = symbols.counter("Cnt_OreRemain").unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(50));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), money), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[3]), load), Some(2));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), ore), Some(16));
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(75));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), load), Some(1));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: money,
        delta: -50,
    }])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(75));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), load), Some(1));
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn fixed_route_carries_real_ore_and_unloads_at_the_refinery() {
    let c = compile_ini(
        "02_harvesting.ini",
        include_str!("../../../engine-schema/tests/fixtures/rule_compiler/02_harvesting.ini"),
    )
    .unwrap();
    let house = HouseId(0);
    let load = c.symbols.counter("Cnt_OreLoad").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        spawn(&c.symbols, "HARV_EX", 0, 8),
        spawn(&c.symbols, "OreResource", 0, 9),
        spawn(&c.symbols, "PROC_EX", 0, 0),
    ])
    .unwrap();
    let truck = sim.entities().next().unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(truck), load), Some(4));
    assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(0));
    sim.step(&[Command::Move {
        house,
        entities: vec![truck],
        target: CellCoord { x: 1, y: 0 },
        append: false,
    }])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(truck).unwrap().cell_floor(),
        CellCoord { x: 1, y: 0 }
    );
    assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(75));
    assert_eq!(sim.counter(ScopeTarget::Entity(truck), load), Some(1));
}

#[test]
fn competing_transfers_use_projected_ordinary_write_and_ignore_event_names() {
    let ini = "[Counter:Stock]\nScope=Entity\nMin=0\nMax=10\nInitial=6\n\
[Counter:A]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:B]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Entity:Unit]\nEvents=First,Second\n[Event:First]\nEvent=OnSpawn\n\
Effect=Eff_AddCounter(Self,Stock,2),Eff_TransferCounterScaled(Self,Stock,OwnerHouse,A,3,Limit=5)\n\
[Event:Second]\nEvent=OnSpawn\nEffect=Eff_TransferCounterScaled(Self,Stock,OwnerHouse,B,2,Limit=5)\n";
    for input in [
        ini.to_string(),
        ini.replace("First", "Zulu").replace("Second", "Alpha"),
    ] {
        let c = compile_ini("competing.ini", &input).unwrap();
        let symbols = c.symbols;
        let mut sim = Sim::new(c.rules, 1);
        sim.step(&[spawn(&symbols, "Unit", 0, 0)]).unwrap();
        let unit = sim.entities().next().unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::Entity(unit), symbols.counter("Stock").unwrap()),
            Some(0)
        );
        assert_eq!(
            sim.counter(
                ScopeTarget::House(HouseId(0)),
                symbols.counter("A").unwrap()
            ),
            Some(15)
        );
        assert_eq!(
            sim.counter(
                ScopeTarget::House(HouseId(0)),
                symbols.counter("B").unwrap()
            ),
            Some(6)
        );
    }
}

#[test]
fn transfer_budget_rejection_rolls_back_every_write() {
    let mut ini = String::from("[Tag:Committed]\n[Entity:Unit]\nEvents=Start\n");
    let mut effects = Vec::new();
    for i in 0..257 {
        ini.push_str(&format!(
            "[Counter:C{i:03}]\nScope=House\nMin=0\nMax=2\nInitial=0\n"
        ));
        effects.push(format!(
            "Eff_TransferCounterScaled(Self,Stock,OwnerHouse,C{i:03},1,Limit=1)"
        ));
    }
    ini.push_str("[Counter:Stock]\nScope=Entity\nMin=0\nMax=300\nInitial=300\n");
    ini.push_str(&format!(
        "[Event:Start]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Committed,true),{}\n",
        effects.join(",")
    ));
    let c = compile_ini("budget.ini", &ini).unwrap();
    let symbols = c.symbols;
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[spawn(&symbols, "Unit", 0, 0)]).unwrap();
    let unit = sim.entities().next().unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::Entity(unit), symbols.counter("Stock").unwrap()),
        Some(300)
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("C000").unwrap()
        ),
        Some(0)
    );
    assert!(!sim.has_tag(ScopeTarget::Entity(unit), symbols.tag("Committed").unwrap()));
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::EventLimit)
    );
}

#[test]
fn transfers_use_full_integer_range_and_one_event_per_counter() {
    let ini = "[Counter:Stock]\nScope=Entity\nMin=-9223372036854775808\nMax=9223372036854775807\nInitial=9223372036854775807\n\
[Counter:Money]\nScope=House\nMin=-9223372036854775808\nMax=9223372036854775807\nInitial=-9223372036854775808\n\
[Counter:Notices]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Unit]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\n\
Effect=Eff_TransferCounterScaled(Self,Stock,OwnerHouse,Money,9223372036854775807,Limit=1),Eff_TransferCounterScaled(Self,Stock,OwnerHouse,Money,9223372036854775807,Limit=1),Eff_TransferCounterScaled(Self,Stock,Self,Stock,2)\n\
[Event:Notice]\nGlobal=yes\nEvent=OnCounterChanged(Money)\nEffect=Eff_AddCounter(OwnerHouse,Notices,1)\n";
    let c = compile_ini("integer-range.ini", ini).unwrap();
    let symbols = c.symbols;
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[spawn(&symbols, "Unit", 0, 0)]).unwrap();
    let unit = sim.entities().next().unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::Entity(unit), symbols.counter("Stock").unwrap()),
        Some(i64::MAX - 2)
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Money").unwrap()
        ),
        Some(i64::MAX - 1)
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Notices").unwrap()
        ),
        Some(1)
    );
}

#[path = "reserve.rs"]
mod reserve;
