// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, SurfaceCell, SurfaceId, SurfaceNode, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Compilation, RuleSources, compile_layers};
use engine_sim::{
    AbilityTarget, Command, HouseId, HouseSetup, Position, PresentationEvent, ScopeTarget, Sim,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn pack() -> (PathBuf, Compilation) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    (root, compiled)
}

fn coast_map(width: i32, height: i32, land_from_x: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: if x >= land_from_x { 0 } else { 3 },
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

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn new_sim(
    compiled: Compilation,
    width: i32,
    height: i32,
    land_from_x: i32,
) -> (Sim, engine_schema::Symbols) {
    let symbols = compiled.symbols;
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
        coast_map(width, height, land_from_x),
    )
    .unwrap();
    (sim, symbols)
}

fn entities_of(sim: &Sim, template: engine_schema::TemplateId) -> Vec<engine_sim::EntityId> {
    sim.entities()
        .filter(|&id| sim.template(id) == Some(template))
        .collect()
}

fn first_of(
    sim: &Sim,
    template: engine_schema::TemplateId,
    house: HouseId,
) -> engine_sim::EntityId {
    sim.entities()
        .find(|&id| sim.template(id) == Some(template) && sim.owner(id) == Some(house))
        .expect("spawned entity")
}

fn spawn(template: engine_schema::TemplateId, house: HouseId, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house,
        position: position(x, y),
    }
}

#[test]
fn d4_bsub_cruise_config_uses_staged_slots_and_separate_clocks() {
    let (_, compiled) = pack();
    let rules = &compiled.rules;
    let symbols = &compiled.symbols;
    let template = |name: &str| &rules.templates()[symbols.template(name).unwrap().0 as usize];
    let ability = |name: &str| &rules.abilities[symbols.ability(name).unwrap().0 as usize];
    let bsub = template("BSUB");
    for name in [
        "BoomerTorpedo",
        "BoomerTorpedoE",
        "Ability_CruiseMissile",
        "Ability_CruiseMissileElite",
    ] {
        assert!(
            bsub.abilities.contains(&symbols.ability(name).unwrap()),
            "{name}"
        );
    }
    for name in ["Ability_CruiseMissile", "Ability_CruiseMissileElite"] {
        let cruise = ability(name);
        assert_eq!(cruise.burst, 2, "{name}");
        assert_eq!(cruise.cooldown.frames(), 50, "{name}");
        let area = &rules.search_areas[cruise.search_area.unwrap().0 as usize];
        assert_eq!(area.radius, 20_i64 << 32, "{name}");
        let filter = &rules.filters[area.target_filter.unwrap().0 as usize];
        assert!(!filter.require_tags.is_empty());
    }
    let cmisl = template("CMISL_Projectile");
    assert_eq!(cmisl.max_hp, Some(50));
    for name in ["CMISL_Projectile", "CMISLElite_Projectile"] {
        let def = template(name);
        assert!(
            def.tags
                .contains(&symbols.tag("Match_Interceptable").unwrap())
        );
        assert!(def.tags.contains(&symbols.tag("Combat_AirTarget").unwrap()));
        let motion = &rules.locomotors[def.locomotor.unwrap().0 as usize];
        let vector = motion.vector_motion.as_ref().unwrap();
        assert!(!vector.launch.mirror);
        let lepton = 1_i64 << 24;
        assert_eq!(vector.muzzle_offset(0), (0, 0, -30 * lepton));
        assert_eq!(vector.muzzle_offset(1), (-70 * lepton, 0, -30 * lepton));
        let (link, delay) = vector.launch.hold.unwrap();
        assert_eq!(delay, 120, "{name}: pause 20 + rise 100");
        let ascent = vector.launch.ascent.unwrap();
        assert_eq!(ascent.wait, 20);
        assert_eq!(ascent.pitch, 1_i64 << 32);
        assert_eq!(ascent.rest, 1_i64 << 32);
        assert_eq!(ascent.raise_rate, 1_i64 << 24, "one lepton/frame");
        let data_link = &rules.data_links[link.0 as usize];
        assert_eq!(data_link.reuse_delay, 80);
        let queue = &rules.queue_managers[data_link.retain_queue.unwrap().0 as usize];
        assert_eq!(queue.capacity, 2);
    }
}

#[test]
fn bsub_cruise_accepts_only_dry_land_targets_within_8_to_20_cells() {
    for (distance, expected) in [(7, false), (8, true), (20, true), (21, false)] {
        let (_, compiled) = pack();
        let symbols = compiled.symbols.clone();
        let (mut sim, _) = new_sim(compiled, 36, 16, 11);
        let bsub = symbols.template("BSUB").unwrap();
        let amcv = symbols.template("AMCV").unwrap();
        let round = symbols.template("CMISL_Projectile").unwrap();
        let target_x = 5 + distance;
        sim.step(&[
            spawn(bsub, HouseId(0), 5, 8),
            spawn(amcv, HouseId(1), target_x, 8),
            spawn(amcv, HouseId(0), target_x - 1, 8),
        ])
        .unwrap();
        let host = first_of(&sim, bsub, HouseId(0));
        let target = first_of(&sim, amcv, HouseId(1));
        let mut budget = 100_000;
        assert_eq!(
            sim.visible_to(HouseId(0), target, &mut budget),
            Ok(true),
            "spotter reveals target at {distance}"
        );
        for _ in 0..24 {
            sim.step(&[]).unwrap();
        }
        let spawned = entities_of(&sim, round).len();
        if expected {
            assert!(spawned > 0, "distance {distance} should launch");
            assert!(spawned <= 2, "one salvo is capped at two slots");
        } else {
            assert_eq!(spawned, 0, "distance {distance} must be rejected");
        }
        let _ = host;
    }

    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let (mut sim, _) = new_sim(compiled, 36, 16, 25);
    let bsub = symbols.template("BSUB").unwrap();
    let sapc = symbols.template("SAPC").unwrap();
    let round = symbols.template("CMISL_Projectile").unwrap();
    sim.step(&[
        spawn(bsub, HouseId(0), 5, 8),
        spawn(sapc, HouseId(1), 20, 8),
        spawn(sapc, HouseId(0), 21, 8),
    ])
    .unwrap();
    let mut budget = 100_000;
    let target = first_of(&sim, sapc, HouseId(1));
    assert_eq!(sim.visible_to(HouseId(0), target, &mut budget), Ok(true));
    for _ in 0..24 {
        sim.step(&[]).unwrap();
    }
    assert!(
        entities_of(&sim, round).is_empty(),
        "surface ships on water are not land cruise targets"
    );
}

#[test]
fn bsub_cruise_accepts_a_dry_ground_target_on_a_bridge_over_water() {
    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let base = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let water = TerrainCell {
        land_type: 3,
        ..base
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..30)
                .flat_map(|x| {
                    (0..16).map(move |y| (CellCoord { x, y }, if x >= 15 { base } else { water }))
                })
                .collect(),
        )
        .unwrap()
        .with_topology(
            (12..=14)
                .flat_map(|x| {
                    (0..16).map(move |y| SurfaceCell {
                        node: SurfaceNode {
                            cell: CellCoord { x, y },
                            surface: SurfaceId(7),
                        },
                        terrain: base,
                    })
                })
                .collect(),
            Vec::new(),
        )
        .unwrap(),
    );
    let bsub = symbols.template("BSUB").unwrap();
    let amcv = symbols.template("AMCV").unwrap();
    let round = symbols.template("CMISL_Projectile").unwrap();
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
        ],
        map,
    )
    .unwrap();
    sim.step(&[
        spawn(bsub, HouseId(0), 5, 8),
        Command::SpawnOnSurface {
            template: amcv,
            house: HouseId(1),
            position: position(13, 8),
            surface_id: 7,
        },
        spawn(amcv, HouseId(0), 16, 8),
    ])
    .unwrap();
    let target = first_of(&sim, amcv, HouseId(1));
    let mut budget = 100_000;
    assert_eq!(sim.visible_to(HouseId(0), target, &mut budget), Ok(true));
    for _ in 0..24 {
        sim.step(&[]).unwrap();
    }
    assert!(
        !entities_of(&sim, round).is_empty(),
        "a unit on a bridge over water is a land target 8 cells away"
    );
}

fn spawn_bsub_scene(
    sim: &mut Sim,
    symbols: &engine_schema::Symbols,
) -> (
    engine_sim::EntityId,
    engine_sim::EntityId,
    engine_sim::EntityId,
) {
    let bsub = symbols.template("BSUB").unwrap();
    let amcv = symbols.template("AMCV").unwrap();
    sim.step(&[
        spawn(bsub, HouseId(0), 5, 8),
        spawn(amcv, HouseId(1), 20, 8),
        spawn(amcv, HouseId(0), 20, 12),
    ])
    .unwrap();
    (
        first_of(sim, bsub, HouseId(0)),
        first_of(sim, amcv, HouseId(1)),
        first_of(sim, amcv, HouseId(0)),
    )
}

#[test]
fn cmisl_waits_twenty_frames_rises_one_lepton_for_hundred_then_propels() {
    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let (mut sim, _) = new_sim(compiled, 36, 16, 11);
    let round = symbols.template("CMISL_Projectile").unwrap();
    sim.set_presentation_enabled(true);
    let (host, target, _) = spawn_bsub_scene(&mut sim, &symbols);
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![host],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    let spawn_frame = sim.frame();
    let rounds = entities_of(&sim, round);
    assert_eq!(rounds.len(), 2);
    let id = rounds[0];
    let start = sim.spatial_pose(id).unwrap();
    assert_eq!(start.z.to_bits(), -30_i64 << 24, "sub secondary FLH + lift");
    for wait in 0..20 {
        if wait > 0 {
            sim.step(&[]).unwrap();
        }
        let pose = sim.spatial_pose(id).unwrap();
        assert_eq!(pose.z.to_bits(), start.z.to_bits(), "wait {wait}");
        assert_eq!(
            sim.held_direction(id),
            Some([0, 0, 1_i64 << 32]),
            "wait pitch is vertical"
        );
    }
    assert_eq!(sim.frame(), spawn_frame + 19);
    let mut released = Vec::new();
    for k in 1..=100_i64 {
        sim.step(&[]).unwrap();
        let pose = sim.spatial_pose(id).unwrap();
        assert_eq!(pose.position, start.position, "rise {k} horizontal");
        assert_eq!(
            pose.z.to_bits() - start.z.to_bits(),
            k << 24,
            "rise {k} one lepton per frame"
        );
        assert_eq!(
            sim.held_direction(id),
            Some([0, 0, 1_i64 << 32]),
            "rise {k} is not rotation"
        );
        for event in sim.presentation_events() {
            if let PresentationEvent::ProjectileLaunched { projectile, .. } = event
                && *projectile == id
            {
                released.push((sim.frame(), *projectile));
            }
        }
    }
    let release_frame = sim.frame();
    assert_eq!(release_frame, spawn_frame + 119);
    assert!(
        released
            .iter()
            .any(|(f, p)| *f == release_frame && *p == id)
    );
    sim.step(&[]).unwrap();
    assert_eq!(sim.held_direction(id), None);
    let propelled = sim.spatial_pose(id).unwrap();
    assert!(
        propelled.z.to_bits() > start.z.to_bits() + (100_i64 << 24),
        "propulsion starts after release"
    );
    let hp_before = sim.health(target);
    let mut arrived = None;
    for _ in 0..260 {
        for event in sim.presentation_events() {
            if let PresentationEvent::ProjectileArrived {
                projectile, pose, ..
            } = event
                && *projectile == id
            {
                arrived = Some(pose.position.cell_floor());
            }
        }
        if arrived.is_some() && !sim.is_alive(id) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    for event in sim.presentation_events() {
        if let PresentationEvent::ProjectileArrived {
            projectile, pose, ..
        } = event
            && *projectile == id
        {
            arrived = Some(pose.position.cell_floor());
        }
    }
    assert_eq!(arrived, Some(CellCoord { x: 20, y: 8 }));
    assert_ne!(sim.health(target), hp_before);
}

#[test]
fn cmisl_normal_and_elite_warheads_deliver_200_and_250_base_damage() {
    for elite in [false, true] {
        let (_, compiled) = pack();
        let symbols = compiled.symbols.clone();
        let (mut sim, _) = new_sim(compiled, 36, 16, 11);
        let round_name = if elite {
            "CMISLElite_Projectile"
        } else {
            "CMISL_Projectile"
        };
        let expected_round = symbols.template(round_name).unwrap();
        let bsub = symbols.template("BSUB").unwrap();
        let amcv = symbols.template("AMCV").unwrap();
        let combat_xp = symbols.counter("Rank_Experience").unwrap();
        let elite_tag = symbols.tag("Rank_Elite").unwrap();
        sim.set_presentation_enabled(true);
        sim.step(&[spawn(bsub, HouseId(0), 5, 8)]).unwrap();
        let host = first_of(&sim, bsub, HouseId(0));
        if elite {
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::Entity(host),
                counter: combat_xp,
                delta: 20000,
            }])
            .unwrap();
            assert!(sim.has_tag(ScopeTarget::Entity(host), elite_tag));
        }
        sim.step(&[
            spawn(amcv, HouseId(1), 20, 8),
            spawn(amcv, HouseId(0), 20, 12),
        ])
        .unwrap();
        let target = first_of(&sim, amcv, HouseId(1));
        let mut launched = Vec::new();
        let mut damage = Vec::new();
        'frames: for _ in 0..260 {
            sim.step(&[]).unwrap();
            for event in sim.presentation_events() {
                match event {
                    PresentationEvent::ProjectileLaunched { template, .. } => {
                        launched.push(*template);
                    }
                    PresentationEvent::DamageApplied {
                        entity,
                        previous,
                        current,
                        warhead: Some(_),
                        ..
                    } if *entity == target => {
                        damage.push(previous - current);
                        if damage.len() == 2 {
                            break 'frames;
                        }
                    }
                    _ => {}
                }
            }
        }
        assert!(launched.len() >= 2, "elite={elite} {launched:?}");
        assert!(
            launched[..2]
                .iter()
                .all(|&template| template == expected_round),
            "elite={elite} expected {expected_round:?} got {launched:?}"
        );
        assert_eq!(damage.len(), 2, "elite={elite}");
        // Staged payloads use their nominal amount once. The fixed-point
        // 80% heavy armor resistance rounds both HP deltas down.
        let expected_hit = if elite { 199 } else { 159 };
        assert_eq!(damage, vec![expected_hit, expected_hit], "elite={elite}");
    }
}

#[test]
fn bsub_salvo_is_capped_at_two_slots_without_multiplying_burst() {
    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let (mut sim, _) = new_sim(compiled, 36, 16, 11);
    let round = symbols.template("CMISL_Projectile").unwrap();
    sim.set_presentation_enabled(true);
    let (host, target, _) = spawn_bsub_scene(&mut sim, &symbols);
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![host],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    let spawn_frame = sim.frame();
    assert_eq!(entities_of(&sim, round).len(), 2, "one cast, two slots");
    let mut peak = 2;
    let mut release_frames = Vec::new();
    while sim.frame() < spawn_frame + 198 {
        sim.step(&[]).unwrap();
        peak = peak.max(entities_of(&sim, round).len());
        for event in sim.presentation_events() {
            if let PresentationEvent::ProjectileLaunched { source, .. } = event
                && *source == host
            {
                release_frames.push(sim.frame());
            }
        }
    }
    assert_eq!(peak, 2, "burst times slots must not produce four rounds");
    assert_eq!(
        release_frames,
        vec![spawn_frame + 119, spawn_frame + 120],
        "each slot releases once per salvo"
    );
}

#[test]
fn bsub_cruise_requires_visible_target_and_cancel_stops_uncommitted_order() {
    for commands in [true, false] {
        let (_, compiled) = pack();
        let symbols = compiled.symbols.clone();
        let (mut sim, _) = new_sim(compiled, 36, 16, 11);
        let bsub = symbols.template("BSUB").unwrap();
        let amcv = symbols.template("AMCV").unwrap();
        let round = symbols.template("CMISL_Projectile").unwrap();
        sim.step(&[
            spawn(bsub, HouseId(0), 5, 8),
            spawn(amcv, HouseId(1), 20, 8),
        ])
        .unwrap();
        let target = first_of(&sim, amcv, HouseId(1));
        let mut budget = 100_000;
        assert_eq!(
            sim.visible_to(HouseId(0), target, &mut budget),
            Ok(false),
            "target at 15 is outside BSUB sight 8 without a spotter"
        );
        for _ in 0..32 {
            sim.step(&[]).unwrap();
        }
        assert!(
            entities_of(&sim, round).is_empty(),
            "hidden target is never acquired"
        );
        if !commands {
            continue;
        }
        sim.step(&[spawn(amcv, HouseId(0), 20, 12)]).unwrap();
        assert_eq!(sim.visible_to(HouseId(0), target, &mut budget), Ok(true));
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            entities_of(&sim, round).len(),
            2,
            "revealed target is launched at"
        );
    }

    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let (mut sim, _) = new_sim(compiled, 36, 16, 11);
    let bsub = symbols.template("BSUB").unwrap();
    let round = symbols.template("CMISL_Projectile").unwrap();
    sim.step(&[spawn(bsub, HouseId(0), 5, 8)]).unwrap();
    let host = first_of(&sim, bsub, HouseId(0));
    sim.step(&[
        Command::ForceAttack {
            house: HouseId(0),
            entities: vec![host],
            target: AbilityTarget::Cell(CellCoord { x: 20, y: 8 }),
        },
        Command::Stop {
            house: HouseId(0),
            entities: vec![host],
        },
    ])
    .unwrap();
    for _ in 0..24 {
        sim.step(&[]).unwrap();
    }
    assert!(
        entities_of(&sim, round).is_empty(),
        "cancelled cell order commits no round"
    );
}

#[test]
fn cmisl_empty_cell_order_flies_to_commanded_cell_without_hidden_binding() {
    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let (mut sim, _) = new_sim(compiled, 36, 16, 11);
    let bsub = symbols.template("BSUB").unwrap();
    let amcv = symbols.template("AMCV").unwrap();
    let round = symbols.template("CMISL_Projectile").unwrap();
    sim.set_presentation_enabled(true);
    sim.step(&[
        spawn(bsub, HouseId(0), 5, 8),
        spawn(amcv, HouseId(1), 20, 8),
    ])
    .unwrap();
    let host = first_of(&sim, bsub, HouseId(0));
    let target = first_of(&sim, amcv, HouseId(1));
    let mut budget = 100_000;
    assert_eq!(sim.visible_to(HouseId(0), target, &mut budget), Ok(false));
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![host],
        target: AbilityTarget::Cell(CellCoord { x: 20, y: 8 }),
    }])
    .unwrap();
    let spawn_frame = sim.frame();
    let mut first_salvo_peak = entities_of(&sim, round).len();
    let mut launches = 0;
    let mut arrivals = 0;
    for _ in 0..260 {
        sim.step(&[]).unwrap();
        if sim.frame() < spawn_frame + 119 {
            first_salvo_peak = first_salvo_peak.max(entities_of(&sim, round).len());
        }
        for event in sim.presentation_events() {
            match event {
                PresentationEvent::ProjectileLaunched { .. } => launches += 1,
                PresentationEvent::ProjectileArrived { target, pose, .. } => {
                    assert_eq!(target, &None, "no entity binding was fabricated");
                    assert_eq!(pose.position.cell_floor(), CellCoord { x: 20, y: 8 });
                    arrivals += 1;
                }
                _ => {}
            }
        }
        if arrivals == 2 {
            break;
        }
    }
    assert_eq!(first_salvo_peak, 2, "cell order uses both slots");
    assert_eq!(launches, 2);
    assert_eq!(arrivals, 2);
    assert!(
        sim.health(target).unwrap().0 < 1000,
        "commanded-cell splash damages the unbound target there"
    );
}

#[test]
fn cmisl_keeps_valid_target_cell_when_target_dies_during_hold() {
    let (_, compiled) = pack();
    let symbols = compiled.symbols.clone();
    let (mut sim, _) = new_sim(compiled, 36, 16, 11);
    let round = symbols.template("CMISL_Projectile").unwrap();
    let amcv = symbols.template("AMCV").unwrap();
    sim.set_presentation_enabled(true);
    let (host, target, _) = spawn_bsub_scene(&mut sim, &symbols);
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![host],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    let spawn_frame = sim.frame();
    let rounds = entities_of(&sim, round);
    assert_eq!(rounds.len(), 2);
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[
        Command::Despawn { entity: target },
        spawn(amcv, HouseId(1), 20, 8),
    ])
    .unwrap();
    assert!(sim.health(target).is_none());
    let replacement = first_of(&sim, amcv, HouseId(1));
    let mut releases = Vec::new();
    let mut arrivals = Vec::new();
    for _ in 0..300 {
        sim.step(&[]).unwrap();
        for event in sim.presentation_events() {
            match event {
                PresentationEvent::ProjectileLaunched { projectile, .. } => {
                    releases.push((*projectile, sim.frame()));
                }
                PresentationEvent::ProjectileArrived {
                    projectile,
                    pose,
                    target,
                    ..
                } if rounds.contains(projectile) => {
                    assert_eq!(target, &None);
                    arrivals.push((*projectile, pose.position.cell_floor()));
                }
                _ => {}
            }
        }
        if arrivals.len() == 2 {
            break;
        }
    }
    assert_eq!(releases.len(), 2, "both held slots still release once");
    assert_eq!(releases[0].1, spawn_frame + 119);
    assert_eq!(releases[1].1, spawn_frame + 120);
    assert_eq!(arrivals.len(), 2);
    assert!(
        arrivals
            .iter()
            .all(|(_, cell)| *cell == CellCoord { x: 20, y: 8 })
    );
    assert_eq!(sim.health(target), None);
    assert!(
        sim.health(replacement).unwrap().0 < 1000,
        "the frozen target cell still takes legal splash damage"
    );
}

#[path = "m10_3_d4_pack/lifecycle.rs"]
mod lifecycle;
