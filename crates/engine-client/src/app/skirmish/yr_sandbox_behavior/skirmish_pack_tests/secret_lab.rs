// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! I34 secret technology lab (CASLAB) pool/fixed presets, once-per-instance binding,
//! live owner-scoped multi-source grants, capture/loss/recapture, map/scene import
//! and public-INI diagnostics. Production-chain tests live in `secret_lab/production.rs`.

use super::*;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::{IniLayer, RuleSources, compile_layers};
use engine_sim::{AbilityTarget, InitialEntitySpawn, InitialScene, Sim};
use std::{collections::BTreeSet, sync::Arc};

mod production;

const REWARDS: [&str; 8] = [
    "SNIPE", "TERROR", "DESO", "YURI", "TNKD", "TTNK", "DTRUCK", "GTGCAN",
];

fn pack_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack")
}

fn try_compile_extra(extra: &[(&str, &str)]) -> Result<engine_schema::Compilation, String> {
    let sources =
        RuleSources::read(&pack_path().join("rules.ini")).map_err(|e| format!("{e:?}"))?;
    let mut layers: Vec<IniLayer> = sources.layers().collect();
    for (name, text) in extra {
        layers.push(IniLayer { name, text });
    }
    compile_layers(&layers).map_err(|d| format!("{d:?}"))
}

fn compile_extra(extra: &[(&str, &str)]) -> engine_schema::Compilation {
    try_compile_extra(extra).expect("variant pack must compile")
}

fn fixed_lab_extra(effect: &str) -> String {
    format!("[Entity:CASLAB]\n@Preset=YRLabFixed(Fixed={effect},Grant=FixedLabGrant)\n")
}

fn wide_map() -> Arc<StaticMap> {
    let cells = (0..64)
        .flat_map(|y| {
            (0..64).map(move |x| {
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
    Arc::new(StaticMap::from_cells(cells).unwrap())
}

fn wide_sim(compiled: &engine_schema::Compilation, sides: &[u32]) -> Sim {
    let houses = sides
        .iter()
        .enumerate()
        .map(|(i, &side)| engine_sim::HouseSetup {
            side,
            alliance: i as u32,
        })
        .collect();
    Sim::try_new_on_map(compiled.rules.clone(), houses, wide_map()).unwrap()
}

fn lab_tag(s: &engine_schema::Symbols, reward: &str) -> engine_schema::TagId {
    s.tag(&format!("Lab{reward}")).unwrap()
}

fn entity_has_reward(
    sim: &Sim,
    s: &engine_schema::Symbols,
    entity: EntityId,
    reward: &str,
) -> bool {
    sim.has_tag(ScopeTarget::Entity(entity), lab_tag(s, reward))
}

/// Asserts at most one pool/fixed reward tag and returns it if present.
fn entity_reward(sim: &Sim, s: &engine_schema::Symbols, lab: EntityId) -> Option<&'static str> {
    let found: Vec<&'static str> = REWARDS
        .into_iter()
        .filter(|&r| entity_has_reward(sim, s, lab, r))
        .collect();
    assert!(
        found.len() <= 1,
        "lab {lab:?} has multiple reward tags: {found:?}"
    );
    found.first().copied()
}

fn house_reward_count(
    sim: &Sim,
    s: &engine_schema::Symbols,
    house: HouseId,
    reward: &str,
) -> usize {
    sim.entities()
        .filter(|&e| sim.owner(e) == Some(house) && entity_has_reward(sim, s, e, reward))
        .count()
}

fn house_labs(sim: &Sim, s: &engine_schema::Symbols, house: HouseId) -> Vec<EntityId> {
    let t = s.template("CASLAB").unwrap();
    sim.entities()
        .filter(|&e| sim.owner(e) == Some(house) && sim.template(e) == Some(t))
        .collect()
}

fn fund(sim: &mut Sim, s: &engine_schema::Symbols, house: HouseId, delta: i64) {
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(house),
        counter: s.counter("Money").unwrap(),
        delta,
    }])
    .unwrap();
}

fn cash(sim: &Sim, s: &engine_schema::Symbols, house: HouseId) -> i64 {
    sim.counter(ScopeTarget::House(house), s.counter("Money").unwrap())
        .unwrap()
}

fn lower_room_tech(sim: &mut Sim, s: &engine_schema::Symbols, delta: i64) {
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Global,
        counter: s.counter("RoomTechLevel").unwrap(),
        delta,
    }])
    .unwrap();
}

fn request_id(house: HouseId, caster: EntityId, ability: engine_schema::AbilityId) -> Command {
    Command::RequestAbility {
        house,
        caster: caster.into(),
        ability,
    }
}

fn capture_with_engineer(
    sim: &mut Sim,
    s: &engine_schema::Symbols,
    engineer: EntityId,
    house: HouseId,
    target: EntityId,
) -> bool {
    sim.step(&[request_id(
        house,
        engineer,
        s.ability("CaptureBuilding").unwrap(),
    )])
    .unwrap();
    let Some(cast) = sim.cast_sessions(engineer).first().map(|v| v.id) else {
        return false;
    };
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: engineer.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    for _ in 0..90 {
        if sim.owner(target) == Some(house) {
            return true;
        }
        sim.step(&[]).unwrap();
    }
    sim.owner(target) == Some(house)
}

/// Pick a cell outside every existing entity's 3x3 block, within approach reach.
fn free_engineer_cell(sim: &Sim, target: EntityId) -> (i32, i32) {
    let origin = sim.position(target).unwrap().cell_floor();
    for r in 3..=7i32 {
        for dx in -r..=r {
            for dy in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let (cx, cy) = (origin.x + dx, origin.y + dy);
                if cx < 1 || cy < 1 || cx > 60 || cy > 60 {
                    continue;
                }
                let free = sim.entities().all(|e| {
                    let p = sim.position(e).unwrap().cell_floor();
                    !(cx >= p.x && cx < p.x + 3 && cy >= p.y && cy < p.y + 3)
                });
                if free {
                    return (cx, cy);
                }
            }
        }
    }
    (origin.x, origin.y + 4)
}

#[test]
fn skirmish_pack_secret_lab_pool_draws_each_reward_once_per_instance_and_replays_exactly() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    assert!(
        s.counter("LabRoll").is_none(),
        "legacy roll counter removed"
    );
    assert!(
        s.tag("LabUnlockSNIPE").is_none(),
        "legacy house tag removed"
    );

    let run = || {
        let mut sim = wide_sim(&compiled, &[0, 5, 9]);
        let mut draws = Vec::new();
        for i in 0..48 {
            let x = 2 + (i % 10) * 6;
            let y = 2 + (i / 10) * 6;
            let lab = spawn_template(&mut sim, s, "CASLAB", PLAYER, x, y);
            let r = entity_reward(&sim, s, lab).expect("pool lab draws a reward on spawn");
            draws.push((lab, r));
        }
        (sim, draws)
    };
    let (mut sim, draws) = run();
    let (sim2, draws2) = run();
    let seq: Vec<&str> = draws.iter().map(|(_, r)| *r).collect();
    let seq2: Vec<&str> = draws2.iter().map(|(_, r)| *r).collect();
    assert_eq!(seq, seq2, "same map spawn order must draw identically");
    assert_eq!(sim.state_hash(), sim2.state_hash());
    let distinct: BTreeSet<&str> = seq.iter().copied().collect();
    assert_eq!(
        distinct.len(),
        8,
        "weighted pool must draw all 8 retail candidates including index 0 SNIPE: {distinct:?}"
    );

    // Idle frames never redraw a bound lab reward.
    let before_tags: Vec<&str> = draws
        .iter()
        .map(|&(lab, _)| entity_reward(&sim, s, lab).unwrap())
        .collect();
    for _ in 0..120 {
        sim.step(&[]).unwrap();
    }
    let after_tags: Vec<&str> = draws
        .iter()
        .map(|&(lab, _)| entity_reward(&sim, s, lab).unwrap())
        .collect();
    assert_eq!(before_tags, after_tags);

    // Real engineer capture moves live source count without changing the draw.
    let enemy = HouseId(1);
    let (target_lab, chosen) = draws[3];
    let count_owner_before = house_reward_count(&sim, s, PLAYER, chosen);
    let count_enemy_before = house_reward_count(&sim, s, enemy, chosen);
    let (ex, ey) = free_engineer_cell(&sim, target_lab);
    let engineer = spawn_template(&mut sim, s, "ENGINEER", enemy, ex, ey);
    assert!(capture_with_engineer(
        &mut sim, s, engineer, enemy, target_lab
    ));
    assert_eq!(entity_reward(&sim, s, target_lab), Some(chosen));
    assert_eq!(
        house_reward_count(&sim, s, PLAYER, chosen),
        count_owner_before - 1
    );
    assert_eq!(
        house_reward_count(&sim, s, enemy, chosen),
        count_enemy_before + 1
    );

    // Recapture back by the original owner keeps the same binding and restores counts.
    let (ox, oy) = free_engineer_cell(&sim, target_lab);
    let owner_eng = spawn_template(&mut sim, s, "ENGINEER", PLAYER, ox, oy);
    assert!(capture_with_engineer(
        &mut sim, s, owner_eng, PLAYER, target_lab
    ));
    assert_eq!(entity_reward(&sim, s, target_lab), Some(chosen));
    assert_eq!(
        house_reward_count(&sim, s, PLAYER, chosen),
        count_owner_before
    );
    assert_eq!(
        house_reward_count(&sim, s, enemy, chosen),
        count_enemy_before
    );
}

#[test]
fn skirmish_pack_secret_lab_public_fixed_and_weighted_pool_presets() {
    let fixed = include_str!("secret_lab/grant-fixed.ini");
    let compiled = compile_extra(&[("fixed-lab.ini", fixed)]);
    let s = &compiled.symbols;
    let mut sim = wide_sim(&compiled, &[0, 5]);
    for i in 0..8 {
        let lab = spawn_template(&mut sim, s, "CASLAB", PLAYER, 2 + i * 6, 4);
        assert_eq!(entity_reward(&sim, s, lab), Some("YURI"));
    }
    assert_eq!(house_reward_count(&sim, s, PLAYER, "YURI"), 8);
    for r in REWARDS.iter().filter(|&&r| r != "YURI") {
        assert_eq!(house_reward_count(&sim, s, PLAYER, r), 0, "{r}");
    }

    let pool = include_str!("secret_lab/grant-pool.ini");
    let weighted = compile_extra(&[("weighted-lab.ini", pool)]);
    let s = &weighted.symbols;
    let mut sim = wide_sim(&weighted, &[0, 5]);
    let (mut snipe, mut tank, mut others) = (0, 0, 0);
    for i in 0..40 {
        let lab = spawn_template(
            &mut sim,
            s,
            "CASLAB",
            PLAYER,
            2 + (i % 10) * 6,
            2 + (i / 10) * 6,
        );
        match entity_reward(&sim, s, lab) {
            Some("SNIPE") => snipe += 1,
            Some("TNKD") => tank += 1,
            _ => others += 1,
        }
    }
    assert_eq!(others, 0, "pool choices restrict candidate subset");
    assert!(
        snipe > 0 && tank > 0,
        "both candidates reachable: {snipe}, {tank}"
    );
    assert!(
        snipe > tank,
        "weight 5 must outdraw weight 1 deterministically: {snipe} vs {tank}"
    );
}

#[test]
fn skirmish_pack_secret_lab_public_ini_rejects_invalid_refs_duplicates_and_conflicts() {
    let cases: Vec<(&str, &str, Option<&str>)> = vec![
        (
            "bad-fixed-effect.ini",
            "[Entity:CASLAB]\n@Preset=YRLabFixed(Fixed=NoSuchRewardEffect,Grant=G1)\n",
            Some("nosuchrewardeffect"),
        ),
        (
            "bad-pool-choice.ini",
            "[Entity:CASLAB]\n@Preset=YRLabPool(Grant=G2,Choices=(Choice(1,NoSuchChoiceEffect)))\n",
            Some("nosuchchoiceeffect"),
        ),
        (
            "missing-grant.ini",
            "[Entity:CASLAB]\n@Preset=YRLabPool(Choices=(Choice(1,LabRewardSNIPE)))\n",
            None,
        ),
        (
            "missing-fixed.ini",
            "[Entity:CASLAB]\n@Preset=YRLabFixed(Grant=G3)\n",
            None,
        ),
        (
            "unknown-param.ini",
            "[Entity:CASLAB]\n@Preset=YRLabPool(Grant=G4,Choices=(Choice(1,LabRewardSNIPE)),Unexpected=7)\n",
            None,
        ),
        (
            "duplicate-param.ini",
            "[Entity:CASLAB]\n@Preset=YRLabPool(Grant=GA,Grant=GB,Choices=(Choice(1,LabRewardSNIPE)))\n",
            None,
        ),
        (
            "seed-range-conflict.ini",
            "[Entity:CASLAB]\n@Preset=YRLabPool(Grant=G5,Choices=(Choice(1,LabRewardSNIPE)),Seed=-1)\n",
            None,
        ),
        (
            "mixed-fixed-pool-params.ini",
            "[Entity:CASLAB]\n@Preset=YRLabFixed(Fixed=LabRewardSNIPE,Grant=G6,Choices=(Choice(1,LabRewardTNKD)))\n",
            None,
        ),
    ];
    for (name, ini, needle) in cases {
        let err = try_compile_extra(&[(name, ini)]).expect_err(&format!(
            "{name} must be rejected by schema/preset validation"
        ));
        if let Some(n) = needle {
            assert!(err.to_lowercase().contains(n), "{name} diagnostic: {err}");
        }
    }
}

#[test]
fn skirmish_pack_secret_lab_multi_source_and_distinct_rewards_revoke_independently() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = wide_sim(&compiled, &[0, 5]);
    let mut keep_snipe = Vec::new();
    let mut keep_tnk = None;
    for i in 0..200 {
        let (x, y) = (2 + (i % 12) * 5, 24 + (i / 12) * 5);
        let lab = spawn_template(&mut sim, s, "CASLAB", PLAYER, x, y);
        match entity_reward(&sim, s, lab) {
            Some("SNIPE") if keep_snipe.len() < 2 => keep_snipe.push(lab),
            Some("TNKD") if keep_tnk.is_none() => keep_tnk = Some(lab),
            _ => {
                sim.step(&[Command::Despawn { entity: lab }]).unwrap();
            }
        }
        if keep_snipe.len() == 2 && keep_tnk.is_some() {
            break;
        }
    }
    let tnk_lab = keep_tnk.expect("found TTNK pool lab");
    assert_eq!(keep_snipe.len(), 2, "found two same-reward pool labs");
    assert_eq!(house_reward_count(&sim, s, PLAYER, "SNIPE"), 2);
    assert_eq!(house_reward_count(&sim, s, PLAYER, "TNKD"), 1);

    fund(&mut sim, s, PLAYER, 500_000);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 4, 4);
    production::place_blueprint_near_base(&mut sim, s, "GAPOWR", true);
    production::place_blueprint_near_base(&mut sim, s, "GAPOWR", true);
    production::place_blueprint_near_base(&mut sim, s, "GAPOWR", true);
    let barracks = production::place_blueprint_near_base(&mut sim, s, "GAPILE", true);
    let factory = production::place_blueprint_near_base(&mut sim, s, "GAWEAP", true);
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    let snipe_ab = s.ability("TrainSNIPE").unwrap();
    let tnk_ab = s.ability("TrainTNKD").unwrap();
    assert_eq!(
        sim.observe_production_admission(PLAYER, barracks, snipe_ab, &mut 16_384),
        Ok(true),
        "barracks snipe denial={:?}",
        sim.observe_production_denial(PLAYER, barracks, snipe_ab, &mut 16_384)
    );
    assert_eq!(
        sim.observe_production_admission(PLAYER, factory, tnk_ab, &mut 16_384),
        Ok(true),
        "factory tnk denial={:?}",
        sim.observe_production_denial(PLAYER, factory, tnk_ab, &mut 16_384)
    );
    sim.step(&[
        request_id(PLAYER, barracks, snipe_ab),
        request_id(PLAYER, factory, tnk_ab),
    ])
    .unwrap();
    let inf_q = compiled.rules.abilities[snipe_ab.0 as usize]
        .queue_manager
        .unwrap();
    let veh_q = compiled.rules.abilities[tnk_ab.0 as usize]
        .queue_manager
        .unwrap();
    assert_eq!(
        sim.house_production_queue(PLAYER, inf_q)
            .iter()
            .filter(|o| o.ability == snipe_ab)
            .count(),
        1
    );

    // Losing one of two same-reward sources keeps both grant and in-queue order.
    sim.step(&[Command::Despawn {
        entity: keep_snipe[0],
    }])
    .unwrap();
    assert_eq!(house_reward_count(&sim, s, PLAYER, "SNIPE"), 1);
    assert_eq!(
        sim.observe_production_admission(PLAYER, barracks, snipe_ab, &mut 16_384),
        Ok(true),
        "barracks snipe denial={:?}",
        sim.observe_production_denial(PLAYER, barracks, snipe_ab, &mut 16_384)
    );
    assert_eq!(
        sim.house_production_queue(PLAYER, inf_q)
            .iter()
            .filter(|o| o.ability == snipe_ab)
            .count(),
        1,
        "surviving duplicate source keeps order alive"
    );

    // Losing the last SNIPE source revokes ONLY SNIPE and abandons its order,
    // leaving TTNK admission and its queue order intact.
    sim.step(&[Command::Despawn {
        entity: keep_snipe[1],
    }])
    .unwrap();
    assert_eq!(house_reward_count(&sim, s, PLAYER, "SNIPE"), 0);
    assert_eq!(
        sim.observe_production_admission(PLAYER, barracks, snipe_ab, &mut 16_384),
        Ok(false)
    );
    assert_eq!(
        sim.house_production_queue(PLAYER, inf_q)
            .iter()
            .filter(|o| o.ability == snipe_ab)
            .count(),
        0,
        "last-source loss abandons SNIPE orders"
    );
    assert_eq!(
        sim.observe_production_admission(PLAYER, factory, tnk_ab, &mut 16_384),
        Ok(true),
        "factory tnk denial={:?}",
        sim.observe_production_denial(PLAYER, factory, tnk_ab, &mut 16_384)
    );
    assert_eq!(
        sim.house_production_queue(PLAYER, veh_q)
            .iter()
            .filter(|o| o.ability == tnk_ab)
            .count(),
        1,
        "independent TTNK order survives SNIPE loss"
    );
    let _ = tnk_lab;
}

#[test]
fn skirmish_pack_secret_lab_same_frame_capture_and_loss_and_stale_handle_rebuild() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;

    let setup = || {
        let mut sim = wide_sim(&compiled, &[0, 5, 9]);
        for i in 0..48 {
            spawn_template(
                &mut sim,
                s,
                "CASLAB",
                PLAYER,
                2 + (i % 12) * 5,
                2 + (i / 12) * 5,
            );
        }
        let mut entries: Vec<(EntityId, &str)> = house_labs(&sim, s, PLAYER)
            .into_iter()
            .filter_map(|e| entity_reward(&sim, s, e).map(|r| (e, r)))
            .collect();
        entries.sort_by_key(|&(_, r)| r);
        let (lab_a, ra) = entries[0];
        let (lab_b, rb) = entries
            .iter()
            .copied()
            .find(|(_, r)| *r != ra)
            .expect("two distinct pool rewards present");
        let (ex, ey) = free_engineer_cell(&sim, lab_b);
        let enemy = HouseId(1);
        let engineer = spawn_template(&mut sim, s, "ENGINEER", enemy, ex, ey);
        (sim, lab_a, ra, lab_b, rb, engineer, enemy)
    };

    // Exact capture script: one request, one target select, then empty approach steps.
    let make_script = |probe: &mut Sim, eng: EntityId, enemy: HouseId, target: EntityId| {
        let mut script: Vec<Vec<Command>> = Vec::new();
        let req = vec![request_id(
            enemy,
            eng,
            s.ability("CaptureBuilding").unwrap(),
        )];
        probe.step(&req).unwrap();
        script.push(req);
        let cast = probe.cast_sessions(eng)[0].id;
        let sel = vec![Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: enemy,
            caster: eng.into(),
            cast,
            target: AbilityTarget::Entity(target),
        }];
        probe.step(&sel).unwrap();
        script.push(sel);
        let mut steps = 2usize;
        while probe.owner(target) != Some(enemy) && steps < 200 {
            probe.step(&[]).unwrap();
            script.push(Vec::new());
            steps += 1;
        }
        assert_eq!(probe.owner(target), Some(enemy), "probe capture completed");
        script
    };
    let (mut probe, _, _, probe_lab_b, _, probe_eng, enemy) = setup();
    let script = make_script(&mut probe, probe_eng, enemy, probe_lab_b);

    let run = || {
        let (mut sim, lab_a, ra, lab_b, rb, eng_run, enemy) = setup();
        assert_eq!(eng_run, probe_eng);
        assert_eq!(sim.owner(lab_b), Some(PLAYER));
        let n = script.len();
        for (idx, cmds) in script.iter().enumerate() {
            if idx + 1 == n {
                let mut batch = cmds.clone();
                batch.push(Command::Despawn { entity: lab_a });
                let cx0 = house_reward_count(&sim, s, PLAYER, ra);
                let cy0 = house_reward_count(&sim, s, PLAYER, rb);
                let ey0 = house_reward_count(&sim, s, enemy, rb);
                sim.step(&batch).unwrap();
                assert_eq!(
                    sim.owner(lab_b),
                    Some(enemy),
                    "capture commits on same frame"
                );
                assert!(
                    !sim.entities().any(|e| e == lab_a),
                    "peer lab lost same frame"
                );
                assert_eq!(
                    entity_reward(&sim, s, lab_b),
                    Some(rb),
                    "no redraw on capture"
                );
                assert_eq!(house_reward_count(&sim, s, PLAYER, ra), cx0 - 1);
                assert_eq!(house_reward_count(&sim, s, PLAYER, rb), cy0 - 1);
                assert_eq!(house_reward_count(&sim, s, enemy, rb), ey0 + 1);
            } else {
                sim.step(cmds).unwrap();
            }
        }
        // Rebuild after loss/slot churn: new instances bind their own reward and never
        // read stale tags from the despawned handle.
        for i in 0..6 {
            spawn_template(&mut sim, s, "ENGINEER", PLAYER, 20 + i * 5, 36);
            let lab = spawn_template(&mut sim, s, "CASLAB", PLAYER, 20 + i * 6, 46);
            assert!(entity_reward(&sim, s, lab).is_some());
        }
        for r in REWARDS {
            assert!(!sim.has_tag(ScopeTarget::Entity(lab_a), lab_tag(s, r)));
        }
        sim.state_hash()
    };
    assert_eq!(
        run(),
        run(),
        "same-frame capture+loss+rebuild is replay deterministic"
    );
}

#[test]
fn skirmish_pack_secret_lab_scene_file_and_initial_scene_bind_once_in_stable_order() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let caslab = s.template("CASLAB").unwrap();
    let cells = [(4, 4), (12, 4), (20, 4), (28, 4), (36, 4), (44, 4)];

    let mut text = String::from("[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=5\nAlliance=1\n");
    for (i, &(x, y)) in cells.iter().enumerate() {
        text.push_str(&format!(
            "[Spawn:Lab{i}]\nTemplate=CASLAB\nHouse=0\nCell={x},{y}\n"
        ));
    }
    let scene = crate::app::scenario::scene::SceneFile::parse("lab-scene.ini", &text).unwrap();
    let (setups, commands) = scene.assemble(&wide_map(), s, &compiled.rules).unwrap();
    let mut from_map =
        Sim::try_new_on_map(compiled.rules.clone(), setups.clone(), wide_map()).unwrap();
    from_map.step(&commands).unwrap();

    // Direct spawn of the exact assembled command batch on the same frame must match.
    let mut direct =
        Sim::try_new_on_map(compiled.rules.clone(), setups.clone(), wide_map()).unwrap();
    direct.step(&commands).unwrap();
    let mut direct_labs: Vec<EntityId> = Vec::new();
    for &(x, y) in &cells {
        let lab = direct
            .entities()
            .find(|&e| {
                direct.template(e) == Some(caslab)
                    && direct.position(e).unwrap().cell_floor() == (CellCoord { x, y })
            })
            .unwrap();
        direct_labs.push(lab);
    }
    let direct_draws: Vec<&str> = direct_labs
        .iter()
        .map(|&e| entity_reward(&direct, s, e).unwrap())
        .collect();
    let mut map_labs: Vec<EntityId> = Vec::new();
    for (i, &(x, y)) in cells.iter().enumerate() {
        let lab = from_map
            .entities()
            .find(|&e| {
                from_map.template(e) == Some(caslab)
                    && from_map.position(e).unwrap().cell_floor() == (CellCoord { x, y })
            })
            .unwrap_or_else(|| panic!("map CASLAB {i} at {x},{y}"));
        map_labs.push(lab);
    }
    let map_draws: Vec<&str> = map_labs
        .iter()
        .map(|&e| entity_reward(&from_map, s, e).unwrap())
        .collect();
    assert_eq!(map_draws, direct_draws, "stable map object order preserved");

    for _ in 0..60 {
        from_map.step(&[]).unwrap();
    }
    let map_draws_later: Vec<&str> = map_labs
        .iter()
        .map(|&e| entity_reward(&from_map, s, e).unwrap())
        .collect();
    assert_eq!(map_draws_later, map_draws, "map-imported labs never redraw");

    // InitialScene (try_start_on_map) also binds each initial lab once.
    let run_init = || {
        let scene_init = InitialScene {
            spawns: cells
                .iter()
                .map(|&(x, y)| InitialEntitySpawn {
                    cell: CellCoord { x, y },
                    template: caslab,
                    house: HouseId(0),
                    surface_id: 0,
                    facing: 0,
                    health_override: None,
                })
                .collect(),
            ..Default::default()
        };
        let houses = vec![
            engine_sim::HouseSetup {
                side: 0,
                alliance: 0,
            },
            engine_sim::HouseSetup {
                side: 5,
                alliance: 1,
            },
        ];
        let mut sim =
            Sim::try_start_on_map(compiled.rules.clone(), houses, wide_map(), &scene_init, &[])
                .unwrap();
        sim.step(&[]).unwrap();
        let mut labs = house_labs(&sim, s, HouseId(0));
        labs.sort_by_key(|&e| sim.position(e).unwrap().cell_floor().x);
        let tags: Vec<&str> = labs
            .iter()
            .map(|&e| entity_reward(&sim, s, e).unwrap())
            .collect();
        assert_eq!(labs.len(), 6);
        assert_eq!(tags.len(), 6);
        (sim, tags)
    };
    let (mut init_sim, init_tags) = run_init();
    let (mut init_sim2, init_tags2) = run_init();
    assert_eq!(init_tags, init_tags2);
    for _ in 0..30 {
        init_sim.step(&[]).unwrap();
        init_sim2.step(&[]).unwrap();
    }
    let later: Vec<&str> = house_labs(&init_sim, s, HouseId(0))
        .into_iter()
        .map(|e| entity_reward(&init_sim, s, e).unwrap())
        .collect();
    assert_eq!(init_tags.len(), 6);
    assert_eq!(later.len(), 6);
    assert!(later.iter().all(|t| init_tags.contains(t)));
    assert_eq!(init_sim.state_hash(), init_sim2.state_hash());
}
