// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use std::sync::Arc;

fn setup() -> (Sim, Vec<SlotHandle>, DataLinkId) {
    let input = include_str!(
        "../../../../engine-schema/tests/fixtures/rule_compiler/05_factory.ini"
    )
    .replace(
        "OnSourceLost=Keep",
        "OnSourceLost=Transfer\nTransferFilter=Successors",
    ) + "\n[Filter:Successors]\nRequireTags=Factory_War\n[Entity:Backup]\nTags=Factory_War,Upgrade_A\n";
    let compiled = compile_ini("transfer.ini", &input).unwrap();
    let factory = compiled.symbols.template("NAWEAP").unwrap();
    let child = compiled.symbols.template("MTNK").unwrap();
    let backup = compiled.symbols.template("Backup").unwrap();
    let ability = compiled.rules.templates()[factory.0 as usize].abilities[0];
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
    let spawn = |template, x: i64| Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits((2 << 32) + (1 << 31)),
        },
    };
    sim.step(&[
        spawn(factory, 1),
        spawn(child, 2),
        spawn(backup, 3),
        spawn(backup, 4),
    ])
    .unwrap();
    let handles = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    (sim, handles, link)
}

#[test]
fn transfer_skips_a_descendant_and_rewires_to_the_next_candidate() {
    let (mut sim, h, id) = setup();
    sim.materialize_data_link(h[0], h[1], id);
    sim.materialize_data_link(h[1], h[2], id);
    sim.despawn_entity::<false>(h[0]);
    let link = sim
        .entities
        .data_links
        .children
        .get(h[1].slot)
        .unwrap()
        .links[0];
    assert_eq!(link.source, h[3]);
    assert!(link.reverse_index.is_some());
    assert!(!sim.data_link_transfer_work_exhausted());
}

#[test]
fn transfer_budget_exhaustion_is_observable_and_detaches() {
    let (mut sim, h, id) = setup();
    sim.materialize_data_link(h[0], h[1], id);
    sim.entities.data_links.transfer_work_remaining = 1;
    sim.despawn_entity::<false>(h[0]);
    let link = sim
        .entities
        .data_links
        .children
        .get(h[1].slot)
        .unwrap()
        .links[0];
    assert!(!link.active);
    assert!(link.reverse_index.is_none());
    assert!(sim.data_link_transfer_work_exhausted());
    sim.step(&[]).unwrap();
    assert!(!sim.data_link_transfer_work_exhausted());
}

#[test]
fn transitive_chain_survives_successor_loss_and_source_slot_reuse() {
    let (mut sim, h, id) = setup();
    let backup = sim.entities.templates[h[3].slot as usize];
    sim.materialize_data_link(h[0], h[1], id);
    sim.materialize_data_link(h[1], h[2], id);
    sim.despawn_entity::<false>(h[0]);
    assert_eq!(
        sim.entities
            .data_links
            .children
            .get(h[1].slot)
            .unwrap()
            .links[0]
            .source,
        h[3]
    );
    sim.despawn_entity::<false>(h[3]);
    assert!(
        sim.entities
            .data_links
            .children
            .get(h[1].slot)
            .unwrap()
            .links[0]
            .reverse_index
            .is_none()
    );
    let spawn = |x: i64| Command::Spawn {
        template: backup,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits((2 << 32) + (1 << 31)),
        },
    };
    sim.step(&[spawn(4), spawn(1)]).unwrap();
    let replacement = sim
        .slot_handles()
        .find(|handle| handle.slot == h[0].slot)
        .unwrap();
    assert_ne!(replacement.generation, h[0].generation);
    assert!(
        sim.entities
            .data_links
            .children
            .get(h[1].slot)
            .unwrap()
            .links[0]
            .reverse_index
            .is_none()
    );
    sim.despawn_entity::<false>(h[1]);
    let link = sim
        .entities
        .data_links
        .children
        .get(h[2].slot)
        .unwrap()
        .links[0];
    assert_eq!(link.source, replacement);
    assert!(link.reverse_index.is_some());
}

#[test]
fn transfer_skips_bucket_retirements_and_does_not_confuse_reused_slots() {
    let (mut sim, h, id) = setup();
    let backup = sim.entities.templates[h[2].slot as usize];
    sim.materialize_data_link(h[0], h[1], id);
    sim.set_data_link_retirements(&[h[2], h[0]]);
    sim.despawn_entity::<false>(h[0]);
    sim.despawn_entity::<false>(h[2]);
    sim.finalize_data_link_transfers();
    assert_eq!(
        sim.entities
            .data_links
            .children
            .get(h[1].slot)
            .unwrap()
            .links[0]
            .source,
        h[3]
    );
    sim.clear_data_link_retirements();
    sim.step(&[Command::Spawn {
        template: backup,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((3 << 32) + (1 << 31)),
            y: SimFixed::from_bits((2 << 32) + (1 << 31)),
        },
    }])
    .unwrap();
    let replacement = sim
        .slot_handles()
        .find(|handle| handle.slot == h[2].slot)
        .unwrap();
    assert_ne!(replacement.generation, h[2].generation);
    sim.despawn_entity::<false>(h[3]);
    assert_eq!(
        sim.entities
            .data_links
            .children
            .get(h[1].slot)
            .unwrap()
            .links[0]
            .source,
        replacement
    );
}

#[test]
fn transfer_skips_replacement_born_in_the_retiring_slot_during_bucket() {
    let (mut sim, h, id) = setup();
    let backup = sim.entities.templates[h[2].slot as usize];
    let pose = sim.spatial_pose_slot(h[2]).unwrap();
    sim.materialize_data_link(h[0], h[1], id);
    sim.set_data_link_retirements(&[h[2]]);
    sim.despawn_entity::<false>(h[2]);
    let replacement = sim.register_spawn(backup, HouseId(0), pose).unwrap();
    assert_ne!(replacement.generation, h[2].generation);
    sim.despawn_entity::<false>(h[0]);
    sim.finalize_data_link_transfers();
    assert_eq!(
        sim.entities
            .data_links
            .children
            .get(h[1].slot)
            .unwrap()
            .links[0]
            .source,
        h[3]
    );
    sim.clear_data_link_retirements();
}

#[test]
fn low_slot_successors_share_one_20k_slot_scratch_allocation() {
    let (mut sim, h, id) = setup();
    let template = sim.entities.templates[h[3].slot as usize];
    let pose = sim.spatial_pose_slot(h[3]).unwrap();
    let mut allocated = Vec::new();
    while sim.entities.live.len() < MAX_ENTITIES {
        allocated.push(sim.entities.allocate(template, HouseId(0), pose).unwrap());
    }
    for entity in allocated {
        sim.entities.despawn(entity);
    }
    for _ in 0..3 {
        sim.materialize_data_link(h[0], h[1], id);
    }
    sim.despawn_entity::<false>(h[0]);
    let links = &sim
        .entities
        .data_links
        .children
        .get(h[1].slot)
        .unwrap()
        .links;
    assert_eq!(links.len(), 3);
    assert!(
        links
            .iter()
            .all(|link| link.source == h[2] && link.reverse_index.is_some())
    );
    assert!(!sim.data_link_transfer_work_exhausted());
    assert!(sim.entities.data_links.transfer_work_remaining > 20_000);
}

#[test]
fn repeated_settlements_at_20k_slots_reuse_one_scratch_within_budget() {
    let (mut sim, h, id) = setup();
    let template = sim.entities.templates[h[3].slot as usize];
    let pose = sim.spatial_pose_slot(h[3]).unwrap();
    let mut allocated = Vec::new();
    while sim.entities.live.len() < MAX_ENTITIES {
        allocated.push(sim.entities.allocate(template, HouseId(0), pose).unwrap());
    }
    for entity in allocated {
        sim.entities.despawn(entity);
    }
    // Two independent source losses settle through separate finalize calls in
    // the same frame; the second must reuse the slot scratch instead of
    // charging a fresh 2 x 20,000 table build.
    sim.materialize_data_link(h[0], h[1], id);
    sim.despawn_entity::<false>(h[0]);
    sim.materialize_data_link(h[3], h[1], id);
    sim.despawn_entity::<false>(h[3]);
    let links = &sim
        .entities
        .data_links
        .children
        .get(h[1].slot)
        .unwrap()
        .links;
    assert_eq!(links.len(), 2);
    assert!(links.iter().all(|link| link.source == h[2]));
    assert!(links.iter().all(|link| link.reverse_index.is_some()));
    assert!(!sim.data_link_transfer_work_exhausted());
    assert!(sim.entities.data_links.transfer_work_remaining > 20_000);
}

#[test]
fn transfer_filter_rejects_lost_source_in_named_and_value_conditions() {
    let base =
        include_str!("../../../../engine-schema/tests/fixtures/rule_compiler/05_factory.ini")
            .replace(
                "OnSourceLost=Keep",
                "OnSourceLost=Transfer\nTransferFilter=Successors",
            );
    for condition in [
        "[Condition:Gate]\nOp=Cond_HasTag(Source,Upgrade_A)\n",
        "[Condition:Gate]\nOp=Cond_ValueGTE(Probe,1)\n[ValueExpr:Probe]\nExpr=HP(Source)\n",
    ] {
        let ini = format!(
            "{base}\n[Filter:Successors]\nCondition=Outer\n[Condition:Outer]\nAll=Gate\n{condition}"
        );
        let compiled = compile_ini("transfer-invalid-source.ini", &ini).unwrap();
        let factory = compiled.symbols.template("NAWEAP").unwrap();
        let ability = compiled.rules.templates()[factory.0 as usize].abilities[0];
        let link = compiled.rules.abilities[ability.0 as usize].data_links[0];
        assert!(!supported(&compiled.rules, link));
    }
}
