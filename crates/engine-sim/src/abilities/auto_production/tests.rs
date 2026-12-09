// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use std::sync::Arc;

#[test]
fn entity_fee_credit_wakes_only_the_factory_without_restarting_house_scan() {
    let ini = "[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n\
        [Entity:Factory]\nAbilities=Build\nCounters=Money\n[Entity:Child]\n\
        [QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
        [Ability:Build]\nTriggerMode=Auto\nQueueManager=Q\nChargeTime=100\n\
        CostMode=Prepay\nCost=Money(30)\nProduceEntity=Child\n";
    let compiled = compile_ini("local-fee-wake.ini", ini).unwrap();
    let template = compiled.symbols.template("Factory").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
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
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let pos = |x: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template,
            house: HouseId(0),
            position: pos(1),
        },
        Command::Spawn {
            template,
            house: HouseId(0),
            position: pos(4),
        },
    ])
    .unwrap();
    let factories: Vec<_> = sim.entities().collect();
    sim.auto_production.dirty = 0;
    sim.auto_production.cursors[0] = 42;
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(factories[1]),
        counter: money,
        delta: 30,
    }])
    .unwrap();
    assert_eq!(sim.auto_production.cursors[0], 42);
    assert!(sim.production_queue(factories[0]).is_empty());
    assert_eq!(sim.production_queue(factories[1]).len(), 1);
    assert_eq!(
        sim.counter(ScopeTarget::Entity(factories[1]), money),
        Some(0)
    );
}

#[test]
fn local_queue_restarts_without_starving_others_and_discards_old_generation() {
    let mut local = local::LocalWake::default();
    let first = SlotHandle {
        slot: 2,
        generation: 1,
    };
    let second = SlotHandle {
        slot: 3,
        generation: 1,
    };
    local.wake(first);
    local.wake(second);
    local.defer(first);
    assert_eq!(local.head(), Some((second, 0)));
    local.defer(second);
    local.advance(first, 2);
    local.wake(first);
    assert_eq!(local.head(), Some((second, 0)));
    local.advance(second, 1);
    assert_eq!(local.head(), Some((first, 1)));
    local.advance(first, 2);
    assert_eq!(local.head(), Some((first, 0)));
    let replacement = SlotHandle {
        slot: 2,
        generation: 2,
    };
    local.wake(replacement);
    local.remove(first);
    assert_eq!(local.head(), Some((replacement, 0)));
}

#[test]
fn sparse_mounts_keep_slot_and_ability_order_across_generation_reuse() {
    let rules = compile_ini("auto-index.ini", "[Entity:Factory]\nAbilities=Beta,Alpha\n[Entity:Child]\n[QueueManager:Queue]\nMode=SingleThread\n[Ability:Alpha]\nTriggerMode=Auto\nQueueManager=Queue\nProduceEntity=Child\nChargeTime=1\n[Ability:Beta]\nTriggerMode=Auto\nQueueManager=Queue\nProduceEntity=Child\nChargeTime=1\n").expect("rules");
    let template = rules.symbols.template("Factory").unwrap();
    let mut auto = AutoProduction::new(&rules.rules, 2);
    let lower = SlotHandle {
        slot: 2,
        generation: 9,
    };
    let higher = SlotHandle {
        slot: 9000,
        generation: 1,
    };
    auto.mount(HouseId(0), higher, template);
    auto.mount(HouseId(0), lower, template);
    let mut next = 0;
    let mut seen = Vec::new();
    while let Some(mount) = auto.next_mount(0, next) {
        seen.push((mount.factory, mount.ability));
        next = mount.next_cursor();
    }
    let mut abilities = rules.rules.templates()[template.0 as usize]
        .abilities
        .clone();
    abilities.sort_unstable();
    abilities.dedup();
    assert_eq!(
        seen,
        vec![
            (lower, abilities[0]),
            (lower, abilities[1]),
            (higher, abilities[0]),
            (higher, abilities[1])
        ]
    );
    auto.unmount(
        HouseId(0),
        SlotHandle {
            slot: 2,
            generation: 8,
        },
    );
    assert_eq!(auto.next_mount(0, 0).unwrap().factory, lower);
    auto.unmount(HouseId(0), lower);
    let replacement = SlotHandle {
        slot: 2,
        generation: 10,
    };
    auto.mount(HouseId(1), replacement, template);
    auto.unmount(HouseId(0), lower);
    assert_eq!(auto.next_mount(0, 0).unwrap().factory, higher);
    assert_eq!(auto.next_mount(1, 0).unwrap().factory, replacement);
}
