// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use std::sync::Arc;

#[test]
fn deferred_child_update_is_atomic_and_keep_freezes_committed_value() {
    let input =
        include_str!("../../../../engine-schema/tests/fixtures/rule_compiler/05_factory.ini")
            .replace("Tags=Factory_War,Upgrade_A", "Tags=Factory_War");
    let compiled = compile_ini("data-link-deferred.ini", &input).unwrap();
    let source_template = compiled.symbols.template("NAWEAP").unwrap();
    let child_template = compiled.symbols.template("MTNK").unwrap();
    let source_tag = compiled.symbols.tag("Upgrade_A").unwrap();
    let child_tag = compiled.symbols.tag("Upgrade_A1").unwrap();
    let ability = compiled.rules.templates()[source_template.0 as usize].abilities[0];
    let link = compiled.rules.abilities[ability.0 as usize].data_links[0];
    let cells = (0..8)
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
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let position = |x: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
    };
    sim.step(&[
        Command::Spawn {
            template: source_template,
            house: HouseId(0),
            position: position(2),
        },
        Command::Spawn {
            template: child_template,
            house: HouseId(0),
            position: position(4),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let child = sim.registry.get(ids[1]).unwrap();
    sim.materialize_data_link(source, child, link);
    sim.entities.data_links.work_remaining = 0;
    sim.set_entity_tag(source.slot, source_tag, true);
    assert!(!sim.has_tag_slot(SlotTarget::Entity(child), child_tag));
    assert_eq!(
        sim.combined_modifier(child, ModifierKind::WeaponDamage),
        1_i64 << 32
    );
    let queued_hash = sim.state_hash();
    sim.begin_data_link_frame();
    assert!(sim.has_tag_slot(SlotTarget::Entity(child), child_tag));
    assert_eq!(
        sim.combined_modifier(child, ModifierKind::WeaponDamage),
        5_i64 << 30
    );
    assert_ne!(queued_hash, sim.state_hash());

    sim.entities.data_links.work_remaining = 0;
    sim.set_entity_tag(source.slot, source_tag, false);
    sim.despawn_entity::<false>(source);
    sim.begin_data_link_frame();
    assert!(sim.has_tag_slot(SlotTarget::Entity(child), child_tag));
    assert_eq!(
        sim.combined_modifier(child, ModifierKind::WeaponDamage),
        5_i64 << 30
    );
}

#[test]
fn refresh_passes_are_fair_and_survive_reverse_index_churn() {
    let input =
        include_str!("../../../../engine-schema/tests/fixtures/rule_compiler/05_factory.ini")
            .replace("Tags=Factory_War,Upgrade_A", "Tags=Factory_War");
    let compiled = compile_ini("data-link-fairness.ini", &input).unwrap();
    let factory_type = compiled.symbols.template("NAWEAP").unwrap();
    let child_type = compiled.symbols.template("MTNK").unwrap();
    let condition_tag = compiled.symbols.tag("Upgrade_A").unwrap();
    let noise_tag = compiled.symbols.tag("Tech_Radar").unwrap();
    let result_tag = compiled.symbols.tag("Upgrade_A1").unwrap();
    let ability = compiled.rules.templates()[factory_type.0 as usize].abilities[0];
    let link = compiled.rules.abilities[ability.0 as usize].data_links[0];
    let cells = (0..8)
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
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let mut commands = Vec::new();
    for index in 0..9 {
        let position = Position {
            x: SimFixed::from_bits(((i64::from(index) % 7) << 32) + (1 << 31)),
            y: SimFixed::from_bits(((i64::from(index) / 7 + 1) << 32) + (1 << 31)),
        };
        commands.push(Command::Spawn {
            template: if index < 2 { factory_type } else { child_type },
            house: HouseId(0),
            position,
        });
    }
    sim.step(&commands).unwrap();
    let handles: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    let source_a = handles[0];
    let source_b = handles[1];
    for &child in &handles[2..5] {
        sim.materialize_data_link(source_a, child, link);
    }
    for &child in &handles[5..8] {
        sim.materialize_data_link(source_b, child, link);
    }
    sim.entities.data_links.work_remaining = 0;
    sim.set_entity_tag(source_a.slot, condition_tag, true);
    sim.set_entity_tag(source_b.slot, condition_tag, true);
    let initial_hash = sim.state_hash();
    sim.entities.data_links.schedule_source(source_a);
    assert_ne!(
        initial_hash,
        sim.state_hash(),
        "rescan state must be hashed"
    );
    // One reverse reference plus one single-link child per forced frame.
    const SMALL_BUDGET: usize = 2 + CONDITION_BUDGET + 32 * MAX_LINK_EFFECTS;
    for frame in 0..16 {
        sim.entities.data_links.work_remaining = 0;
        sim.set_entity_tag(source_a.slot, noise_tag, frame % 2 == 0);
        sim.entities.data_links.work_remaining = SMALL_BUDGET;
        sim.drain_data_link_work();
        if frame == 1 {
            assert!(
                sim.has_tag_slot(SlotTarget::Entity(handles[5]), result_tag),
                "second source receives service before first scan completes"
            );
            // Removing an already-scanned child swaps an unscanned one into its
            // place. The pending rescan must eventually visit the moved entry.
            sim.despawn_entity::<false>(handles[2]);
            // A newly appended link observes the current source state at birth.
            sim.materialize_data_link(source_a, handles[8], link);
        }
    }
    for &child in &handles[3..9] {
        assert!(
            sim.has_tag_slot(SlotTarget::Entity(child), result_tag),
            "child {child:?} was starved or skipped"
        );
    }
}
