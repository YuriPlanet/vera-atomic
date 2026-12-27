// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Compilation, RuleSources, compile_layers};
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn pack() -> (PathBuf, Compilation) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    (root, compiled)
}

fn water_map(width: i32, height: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 3,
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

fn entities_of(sim: &Sim, template: engine_schema::TemplateId) -> Vec<engine_sim::EntityId> {
    sim.entities()
        .filter(|&id| sim.template(id) == Some(template))
        .collect()
}

fn new_sim(compiled: Compilation, width: i32, height: i32) -> (Sim, engine_schema::Symbols) {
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
        water_map(width, height),
    )
    .unwrap();
    (sim, symbols)
}

#[test]
fn d3_naval_config_has_sensors_and_torpedo_rhythm() {
    let (_, compiled) = pack();
    let rules = &compiled.rules;
    let symbols = &compiled.symbols;
    let template = |name: &str| &rules.templates()[symbols.template(name).unwrap().0 as usize];
    assert_eq!(
        (
            template("SUB").vision_radius,
            template("SUB").vision_sensors
        ),
        (4, 7)
    );
    assert_eq!(
        (
            template("BSUB").vision_radius,
            template("BSUB").vision_sensors
        ),
        (8, 8)
    );
    assert_eq!(
        (
            template("DEST").vision_radius,
            template("DEST").vision_sensors
        ),
        (7, 8)
    );
    assert_eq!(template("CARRIER").vision_sensors, 0);
    let sonar = symbols.tag("Unit_Sonar").unwrap();
    let combatant = symbols.tag("Combat_Unit").unwrap();
    assert!(template("DEST").tags.contains(&combatant));
    for name in ["SUB", "BSUB"] {
        assert!(template(name).tags.contains(&sonar));
        assert!(template(name).visibility_hidden_tag.is_some());
        assert_eq!(template(name).visibility_detector_tag, Some(sonar));
    }
    let ability = |name: &str| &rules.abilities[symbols.ability(name).unwrap().0 as usize];
    assert_eq!(ability("SubTorpedo").burst, 1);
    assert_eq!(ability("SubTorpedoE").burst, 2);
    assert_eq!(ability("BoomerTorpedo").burst, 2);
    assert_eq!(ability("BoomerTorpedoE").burst, 4);
    for name in [
        "SubTorpedo",
        "SubTorpedoE",
        "BoomerTorpedo",
        "BoomerTorpedoE",
    ] {
        let torpedo = ability(name);
        assert_eq!(torpedo.cooldown.frames(), 120, "{name}");
        let area = &rules.search_areas[torpedo.search_area.unwrap().0 as usize];
        assert_eq!(area.radius, 7_i64 << 32, "{name}");
    }
    let speed = |name: &str| {
        let entity = &rules.templates()[symbols.template(name).unwrap().0 as usize];
        rules.locomotors[entity.locomotor.unwrap().0 as usize].speed_per_tick
    };
    assert_eq!(speed("SubTorpedo_Projectile"), Some((25_i64 << 32) / 64));
    assert_eq!(speed("SubTorpedoE_Projectile"), Some((18_i64 << 32) / 64));
    assert_eq!(speed("BoomerTorpedo_Projectile"), Some((25_i64 << 32) / 64));
    assert_eq!(
        speed("BoomerTorpedoE_Projectile"),
        Some((18_i64 << 32) / 64)
    );
    for host in ["CARRIER", "DEST"] {
        let def = template(host);
        assert!(def.abilities.iter().any(|&id| {
            let ability = &rules.abilities[id.0 as usize];
            ability
                .queue_manager
                .and_then(|queue| rules.queue_managers[queue.0 as usize].service)
                .is_some_and(|service| service.target_filter.is_some())
        }));
    }
}

#[test]
fn d3_destroyer_sensor_uses_strict_range_and_submarines_are_hidden() {
    let (_, compiled) = pack();
    let (mut sim, symbols) = new_sim(compiled, 32, 16);
    let dest = symbols.template("DEST").unwrap();
    let sub = symbols.template("SUB").unwrap();
    sim.step(&[
        Command::Spawn {
            template: dest,
            house: HouseId(0),
            position: position(5, 5),
        },
        Command::Spawn {
            template: sub,
            house: HouseId(1),
            position: position(13, 5),
        },
        Command::Spawn {
            template: sub,
            house: HouseId(1),
            position: position(12, 5),
        },
    ])
    .unwrap();
    let subs: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(sub))
        .collect();
    let mut budget = 100_000;
    assert_eq!(sim.visible_to(HouseId(0), subs[0], &mut budget), Ok(false));
    assert_eq!(
        sim.visible_to(HouseId(0), subs[1], &mut budget),
        Ok(true),
        "enemy submarine is exposed by destroyer sensors inside 8 cells"
    );
    assert_eq!(
        sim.visible_to(HouseId(0), subs[0], &mut budget),
        Ok(false),
        "sensor boundary 8 is strictly outside"
    );
}

#[test]
fn d3_destroyer_sorties_asw_to_ally_detected_far_submarine_without_chasing() {
    let (_, compiled) = pack();
    let (mut sim, symbols) = new_sim(compiled, 36, 16);
    let dest = symbols.template("DEST").unwrap();
    let sub = symbols.template("SUB").unwrap();
    let asw = symbols.template("ASW").unwrap();
    let round = symbols.template("155mm_Projectile").unwrap();
    sim.step(&[
        Command::Spawn {
            template: dest,
            house: HouseId(0),
            position: position(4, 5),
        },
        Command::Spawn {
            template: sub,
            house: HouseId(0),
            position: position(24, 5),
        },
        Command::Spawn {
            template: sub,
            house: HouseId(1),
            position: position(26, 5),
        },
    ])
    .unwrap();
    let dest_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(dest))
        .unwrap();
    let enemy = sim
        .entities()
        .find(|&id| sim.template(id) == Some(sub) && sim.owner(id) == Some(HouseId(1)))
        .unwrap();
    let mut budget = 100_000;
    assert_eq!(sim.visible_to(HouseId(0), enemy, &mut budget), Ok(true));
    let asw_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(asw))
        .unwrap();
    assert_eq!(sim.spatial_pose(asw_id), None, "wing waits hidden in deck");
    let destroyer_start = sim.position(dest_id);
    for _ in 0..15 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(asw_id), None, "no autonomous sortie");
    sim.step(&[Command::Attack {
        house: HouseId(0),
        entities: vec![dest_id],
        target: enemy,
    }])
    .unwrap();
    let mut released = false;
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        if sim.spatial_pose(asw_id).is_some() {
            released = true;
            break;
        }
    }
    assert!(released, "ally-authorized far submarine releases Osprey");
    assert_eq!(
        sim.position(dest_id),
        destroyer_start,
        "destroyer does not chase"
    );
    assert!(
        !sim.entities().any(|id| sim.template(id) == Some(round)),
        "155mm filter rejects submerged target"
    );
}

#[test]
fn d3_submarine_torpedo_fire_does_not_reveal_boat() {
    let (_, compiled) = pack();
    let (mut sim, symbols) = new_sim(compiled, 20, 16);
    let sub = symbols.template("SUB").unwrap();
    let aegis = symbols.template("AEGIS").unwrap();
    let round = symbols.template("SubTorpedo_Projectile").unwrap();
    sim.step(&[
        Command::Spawn {
            template: sub,
            house: HouseId(0),
            position: position(5, 5),
        },
        Command::Spawn {
            template: aegis,
            house: HouseId(1),
            position: position(8, 5),
        },
    ])
    .unwrap();
    let sub_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(sub))
        .unwrap();
    let mut budget = 100_000;
    assert_eq!(sim.visible_to(HouseId(1), sub_id, &mut budget), Ok(false));
    let mut fired = false;
    for _ in 0..10 {
        sim.step(&[]).unwrap();
        let sub_id = sim
            .entities()
            .find(|&id| sim.template(id) == Some(sub))
            .unwrap();
        assert_eq!(
            sim.visible_to(HouseId(1), sub_id, &mut budget),
            Ok(false),
            "firing torpedoes never reveals the submarine"
        );
        if entities_of(&sim, round).iter().any(|&id| sim.is_alive(id)) {
            fired = true;
            break;
        }
    }
    assert!(fired, "submarine auto-fired a torpedo");
}

#[test]
fn d3_carrier_requires_manual_order_within_25_and_never_auto_acquires() {
    let (_, compiled) = pack();
    let (mut sim, symbols) = new_sim(compiled, 40, 16);
    let carrier = symbols.template("CARRIER").unwrap();
    let dest = symbols.template("DEST").unwrap();
    let hornet = symbols.template("HORNET").unwrap();
    let sub = symbols.template("SUB").unwrap();
    sim.step(&[
        Command::Spawn {
            template: carrier,
            house: HouseId(0),
            position: position(5, 5),
        },
        Command::Spawn {
            template: dest,
            house: HouseId(1),
            position: position(31, 5),
        },
        Command::Spawn {
            template: sub,
            house: HouseId(0),
            position: position(28, 5),
        },
    ])
    .unwrap();
    let carrier_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(carrier))
        .unwrap();
    let target = sim
        .entities()
        .find(|&id| sim.template(id) == Some(dest))
        .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    let hornets = entities_of(&sim, hornet);
    assert_eq!(hornets.len(), 3);
    assert!(hornets.iter().all(|&id| sim.spatial_pose(id).is_none()));
    sim.step(&[Command::Attack {
        house: HouseId(0),
        entities: vec![carrier_id],
        target,
    }])
    .unwrap();
    assert!(
        !sim.weapon_diagnostics().is_empty(),
        "order outside carrier range 25 is rejected"
    );
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert!(
        entities_of(&sim, hornet)
            .iter()
            .all(|&id| sim.spatial_pose(id).is_none())
    );

    let (_, compiled) = pack();
    let (mut sim, symbols) = new_sim(compiled, 40, 16);
    let hornet = symbols.template("HORNET").unwrap();
    sim.step(&[
        Command::Spawn {
            template: carrier,
            house: HouseId(0),
            position: position(5, 5),
        },
        Command::Spawn {
            template: dest,
            house: HouseId(1),
            position: position(30, 5),
        },
        Command::Spawn {
            template: sub,
            house: HouseId(0),
            position: position(28, 5),
        },
    ])
    .unwrap();
    let carrier_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(carrier))
        .unwrap();
    let target = sim
        .entities()
        .find(|&id| sim.template(id) == Some(dest))
        .unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[Command::Attack {
        house: HouseId(0),
        entities: vec![carrier_id],
        target,
    }])
    .unwrap();
    assert!(
        sim.weapon_diagnostics().is_empty(),
        "{:?}",
        sim.weapon_diagnostics()
    );
    let mut released = 0;
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        released = entities_of(&sim, hornet)
            .iter()
            .filter(|&&id| sim.spatial_pose(id).is_some())
            .count();
        if released == 3 {
            break;
        }
    }
    assert_eq!(
        released, 3,
        "a legal carrier order sorties all three Hornets"
    );
}
