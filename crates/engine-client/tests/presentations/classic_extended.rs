// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

const BASE: &str = "\
[Counter:Money]\nScope=House\nMin=0\nMax=10000\nInitial=1000\n\
[Locomotor:Wheel]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Collector]\nVitality.MaxHP=100\nLocomotor=Wheel\n\
[Entity:Attacker]\nAbilities=Fire\n\
[SearchArea:GunRange]\nRadius=8\n\
[Ability:Fire]\nSearchArea=GunRange\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,5)\n";

fn setup() -> (Sim, Symbols) {
    let input = format!(
        "{BASE}\n{}",
        include_str!("../fixtures/classic-rules/extended.ini")
    );
    let compiled = compile_ini("classic-extended.ini", &input).unwrap();
    let cells = (0..8)
        .flat_map(|y| {
            (0..12).map(move |x| {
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
        .collect();
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    (
        Sim::try_new_on_map(
            compiled.rules,
            houses,
            Arc::new(StaticMap::from_cells(cells).unwrap()),
        )
        .unwrap(),
        compiled.symbols,
    )
}

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
        },
    }
}

#[test]
fn same_cell_crate_grants_one_deterministic_random_house_reward() {
    let mut observed = [false; 2];
    for delay in 0..32 {
        let (mut sim, symbols) = setup();
        sim.step(&[
            spawn(&symbols, "Collector", 0, 2, 2),
            spawn(&symbols, "Crate", 1, 4, 2),
        ])
        .unwrap();
        let collector = sim.entities().next().unwrap();
        for _ in 0..delay {
            sim.step(&[]).unwrap();
        }
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![collector],
            target: CellCoord { x: 4, y: 2 },
            append: false,
        }])
        .unwrap();
        for _ in 0..12 {
            sim.step(&[]).unwrap();
        }
        let house = ScopeTarget::House(HouseId(0));
        let total = symbols.counter("CratesCollected").unwrap();
        let small = sim
            .counter(house, symbols.counter("CrateSmallWins").unwrap())
            .unwrap();
        let large = sim
            .counter(house, symbols.counter("CrateLargeWins").unwrap())
            .unwrap();
        assert_eq!(sim.counter(house, total), Some(1));
        assert_eq!(small + large, 1);
        assert_eq!(
            sim.counter(house, symbols.counter("Money").unwrap()),
            Some(1000 + small * 100 + large * 300)
        );
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), total), Some(0));
        assert!(
            sim.entities()
                .all(|id| sim.template(id) != symbols.template("Crate"))
        );
        observed[large as usize] = true;
    }
    assert_eq!(observed, [true, true]);
}

#[test]
fn damaged_tree_ignites_and_embers_hurt_a_passing_unit_after_removal() {
    let (mut sim, symbols) = setup();
    sim.step(&[
        spawn(&symbols, "Attacker", 0, 1, 2),
        spawn(&symbols, "Tree", 1, 4, 2),
    ])
    .unwrap();
    let tree = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Tree"))
        .unwrap();
    assert!(sim.has_tag(
        ScopeTarget::Entity(tree),
        symbols.tag("TreeBurning").unwrap()
    ));
    sim.step(&[
        Command::Despawn { entity: tree },
        spawn(&symbols, "Collector", 1, 5, 2),
    ])
    .unwrap();
    let collector = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Collector"))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![collector],
        target: CellCoord { x: 4, y: 2 },
        append: false,
    }])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.health(collector).unwrap().0 < 100);
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn stock_tree01_takes_damage_without_igniting() {
    let base = BASE.replace(
        "Eff_DealDamage(Target,5)",
        "Eff_SearchArea(Target,BlastArea,BlastLeaf)",
    );
    let compiled = engine_schema::compile_layers(&[
        engine_schema::IniLayer { name: "base.ini", text: &base },
        engine_schema::IniLayer { name: "extended.ini", text: include_str!("../fixtures/classic-rules/extended.ini") },
        engine_schema::IniLayer { name: "retail.ini", text: include_str!("../fixtures/classic-rules/retail.ini") },
        engine_schema::IniLayer { name: "test.ini", text: "[TileResource:OreField]\nCapacity=200\nInterval=4\n[SearchArea:GunRange]\nTargetFilter=RetailCombatTarget\n[SearchArea:InfantryRange]\nRadius=3\n[SearchArea:TankRange]\nRadius=4\n[SearchArea:DefenseRange]\nRadius=5\n[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=2\nShape=Cylinder\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\nSample=Occupied\n[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,5,Warhead=Blast)\n" },
    ]).unwrap();
    let cells = (0..4)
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
        .collect();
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
            HouseSetup {
                side: 0,
                alliance: 2,
            },
        ],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[
        spawn(&compiled.symbols, "Attacker", 0, 1, 2),
        spawn(&compiled.symbols, "RetailTREE01", 1, 4, 2),
    ])
    .unwrap();
    let tree = sim
        .entities()
        .find(|&id| sim.template(id) == compiled.symbols.template("RetailTREE01"))
        .unwrap();
    assert_eq!(sim.health(tree), Some((200, 200)));
    sim.step(&[spawn(&compiled.symbols, "Collector", 1, 5, 2)])
        .unwrap();
    assert_eq!(sim.health(tree), Some((195, 200)));
    assert!(!sim.has_tag(
        ScopeTarget::Entity(tree),
        compiled.symbols.tag("TreeBurning").unwrap()
    ));
    assert!(sim.diagnostics().is_empty());
}
