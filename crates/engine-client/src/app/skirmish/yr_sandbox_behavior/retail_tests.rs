// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::presentation::audio::movement::MovementAudio;
use crate::sidebar::TacticalAbility;
use engine_render_proto::RenderFramePacket;

#[test]
fn move_start_ini_requires_template_and_effect_channel() {
    let symbols = engine_schema::compile_ini("rules", "[Entity:AMCV]\n")
        .unwrap()
        .symbols;
    for (ini, line) in [
        (
            "[Sound:S]\nAsset=s\nDuration=1\n[Event:MoveStart]\nSound=S\n",
            4,
        ),
        (
            "[Sound:S]\nAsset=s\nDuration=1\n[Event:MoveStart:Missing]\nSound=S\n",
            4,
        ),
        (
            "[Sound:S]\nAsset=s\nDuration=1\nChannel=EVA\n[Event:MoveStart:AMCV]\nSound=S\n",
            6,
        ),
        (
            "[Sound:S]\nAsset=s\nDuration=1\n[Event:MoveStart:AMCV]\nSound=S\nUnknown=x\n",
            6,
        ),
        (
            "[Sound:S]\nAsset=s\nDuration=1\n[Event:MoveStart:AMCV]\nSound=S\n[Event:MoveStart:AMCV]\nSound=S\n",
            6,
        ),
    ] {
        let error = AudioConfig::compile("audio.ini", ini, &symbols).unwrap_err();
        assert_eq!(error.line, line, "{error}");
    }
}

#[test]
fn sandbox_vehicles_start_only_on_observed_motion_and_resume_after_stop() {
    for name in ["AMCV", "HTNK"] {
        let mut session = session();
        let host = &mut session.host;
        let config = AudioConfig::compile("audio.ini", &read("audio.ini"), host.symbols()).unwrap();
        let (impact, _) = config.animation_sounds.get("SandboxImpact").unwrap();
        assert_eq!(
            config.sound(impact.unwrap()).unwrap().variants,
            ["gexp14a", "gexp14b", "gexp14c", "gexp14d"]
        );
        assert!(
            config
                .animation_sounds
                .get("SandboxMuzzleMarker")
                .unwrap()
                .0
                .is_some()
        );
        let template = host.symbols().template(name).unwrap();
        host.enable_presentation();
        let id = host
            .sim()
            .entities()
            .find(|&id| {
                host.sim().template(id) == Some(template)
                    && host.sim().owner(id) == Some(HouseId(0))
            })
            .unwrap();
        let start = host.sim().position(id).unwrap().cell_floor();
        let mut previous = host.snapshot_for(HouseId(0), None);
        assert_eq!(previous.frame, 1);
        let mut audio = MovementAudio::default();
        audio.prime(&config, &previous);
        let tick = |host: &mut crate::session::SessionHost,
                    audio: &mut MovementAudio,
                    previous: &mut RenderFramePacket,
                    commands: &[Command]| {
            host.step(commands).unwrap();
            let current = host.snapshot_for(HouseId(0), Some(previous));
            let triggers = audio.observe(&config, previous, &current);
            *previous = current;
            triggers
        };
        let goal = CellCoord {
            x: start.x + 4,
            y: start.y,
        };
        let order = Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: goal,
            append: false,
        };
        let mut started = false;
        for frame in 0..160 {
            let commands = if frame == 0 {
                std::slice::from_ref(&order)
            } else {
                &[]
            };
            let before = host.sim().position(id).unwrap();
            let triggers = tick(host, &mut audio, &mut previous, commands);
            let after = host.sim().position(id).unwrap();
            if !triggers.is_empty() {
                assert_ne!(before, after, "{name} must really move");
                assert_eq!(triggers.len(), 1);
                let sound = config.sound(triggers[0].sound).unwrap();
                assert_eq!(
                    sound.asset,
                    if name == "AMCV" {
                        "vmcvstaa"
                    } else {
                        "vrhistaa"
                    }
                );
                started = true;
                break;
            }
        }
        assert!(
            started,
            "{name} never started along the sandbox route: start={start:?} goal={goal:?} position={:?} status={:?} diagnostics={:?}",
            host.sim().position(id),
            host.sim().movement_status(id),
            host.sim().movement_diagnostics()
        );
        let stop = Command::Stop {
            house: HouseId(0),
            entities: vec![id],
        };
        let _ = tick(host, &mut audio, &mut previous, &[stop]);
        for _ in 0..5 {
            assert!(tick(host, &mut audio, &mut previous, &[]).is_empty());
        }
        // An unreachable order cannot play an engine sound without displacement.
        let stopped = host.sim().position(id).unwrap();
        let blocked = Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: CellCoord { x: -100, y: -100 },
            append: false,
        };
        assert!(tick(host, &mut audio, &mut previous, &[blocked]).is_empty());
        for _ in 0..3 {
            assert!(tick(host, &mut audio, &mut previous, &[]).is_empty());
        }
        assert_eq!(host.sim().position(id), Some(stopped));
        let restart = Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: start,
            append: false,
        };
        let mut restarted = false;
        for frame in 0..160 {
            let commands = if frame == 0 {
                std::slice::from_ref(&restart)
            } else {
                &[]
            };
            if !tick(host, &mut audio, &mut previous, commands).is_empty() {
                restarted = true;
                break;
            }
        }
        assert!(restarted, "{name} did not restart after stopping");
    }
}

#[test]
fn retail_samples_deploy_and_fire_in_the_existing_sandbox() {
    let mut session = session();
    let host = &mut session.host;
    let mcv = entity(host, "AMCV");
    let tank = entity(host, "HTNK");
    assert_eq!(host.sim().health(mcv), Some((1000, 1000)));
    assert_eq!(host.sim().health(tank), Some((400, 400)));
    assert_eq!(
        host.sim().position(mcv).unwrap().cell_floor(),
        sandbox_cell(4, 2)
    );
    assert_eq!(
        host.sim().position(tank).unwrap().cell_floor(),
        sandbox_cell(7, 7)
    );
    let config = SidebarConfig::compile(
        "sidebar.ini",
        &read("sidebar.ini"),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let sidebar = Sidebar::new(config);
    assert_eq!(sidebar.tactical_bindings(TacticalAbility::Deploy).len(), 1);

    let supply = house_counter(host, "PowerSupply");
    let demand = house_counter(host, "PowerDemand");
    host.step(&[request(host, mcv, "RetailDeploy")]).unwrap();
    assert_eq!(host.sim().position(mcv), None);
    let yard = entity(host, "GACNST");
    assert_eq!(host.sim().health(yard), Some((1000, 1000)));
    assert_eq!(host.sim().owner(yard), Some(PLAYER));
    assert_eq!(
        host.sim().position(yard).unwrap().cell_floor(),
        sandbox_cell(4, 2)
    );
    assert_eq!(house_counter(host, "PowerSupply"), supply);
    assert_eq!(house_counter(host, "PowerDemand"), demand);

    let template = host.symbols().template("HTNK").unwrap();
    host.step(&[Command::Spawn {
        house: HouseId(1),
        template,
        position: Position {
            x: SimFixed::from_bits((87_i64 << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits((61_i64 << 32) + (1_i64 << 31)),
        },
    }])
    .unwrap();
    let enemy = host
        .sim()
        .entities()
        .find(|&id| {
            host.sim().template(id) == Some(template) && host.sim().owner(id) == Some(HouseId(1))
        })
        .unwrap();
    host.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![tank],
        target: AbilityTarget::Entity(enemy),
    }])
    .unwrap();
    let shell = host.symbols().template("Retail120mmShell").unwrap();
    let mut saw_shell = false;
    for _ in 0..20 {
        saw_shell |= host
            .sim()
            .entities()
            .any(|id| host.sim().template(id) == Some(shell));
        if host.sim().health(enemy).unwrap().0 < 400 {
            break;
        }
        host.step(&[]).unwrap();
    }
    assert!(saw_shell, "the tank launches a projectile");
    assert_eq!(host.sim().health(enemy), Some((310, 400)));
}

#[test]
fn tracked_sandbox_units_crush_hostile_infantry_but_not_allies() {
    for template_name in ["HeavyTank", "VisualTank", "AMCV", "HTNK"] {
        for victim_house in [HouseId(1), PLAYER] {
            let mut session = session();
            let host = &mut session.host;
            let idle_ally = host
                .sim()
                .entities()
                .find(|&id| {
                    host.sim().position(id).map(|p| p.cell_floor()) == Some(sandbox_cell(9, 8))
                })
                .unwrap();
            let before: Vec<_> = host.sim().entities().collect();
            let center = |n: i32| SimFixed::from_bits((i64::from(n) << 32) + (1_i64 << 31));
            let spawn = |name: &str, house, x, y| Command::Spawn {
                house,
                template: host.symbols().template(name).unwrap(),
                position: Position {
                    x: center(x + 80),
                    y: center(y + 50),
                },
            };
            let mover_spawn = spawn(template_name, PLAYER, 8, 8);
            // Infantry has Crushable but no SandboxTarget; no weapon can
            // remove it before the contact behavior is observed.
            let victim_spawn = spawn("Infantry", victim_house, 10, 8);
            host.step(&[
                Command::Despawn { entity: idle_ally },
                mover_spawn,
                victim_spawn,
            ])
            .unwrap();
            let spawned: Vec<_> = host
                .sim()
                .entities()
                .filter(|id| !before.contains(id))
                .collect();
            let mover = *spawned
                .iter()
                .find(|&&id| host.sim().template(id) == host.symbols().template(template_name))
                .unwrap();
            let victim = *spawned
                .iter()
                .find(|&&id| host.sim().template(id) == host.symbols().template("Infantry"))
                .unwrap();
            host.step(&[Command::Move {
                house: PLAYER,
                entities: vec![mover],
                // Target the occupied cell: a goal beyond it may legitimately route around the cost.
                target: sandbox_cell(10, 8),
                append: false,
            }])
            .unwrap();
            let mut entered_gate = false;
            for _ in 0..600 {
                let mover_cell = host.sim().position(mover).unwrap().cell_floor();
                let victim_cell = host.sim().position(victim).map(|p| p.cell_floor());
                entered_gate |= mover_cell == sandbox_cell(10, 8);
                if victim_house == PLAYER {
                    assert!(victim_cell.is_some(), "{template_name} removed an ally");
                    assert_ne!(victim_cell, Some(mover_cell), "allies share a cell");
                } else if victim_cell.is_none() && entered_gate {
                    break;
                }
                host.step(&[]).unwrap();
            }
            if victim_house != PLAYER {
                assert_eq!(
                    host.sim().position(victim),
                    None,
                    "{template_name} did not crush"
                );
                assert!(
                    entered_gate,
                    "{template_name} did not enter the victim's cell"
                );
            } else {
                assert_eq!(host.sim().health(victim), Some((60, 60)));
                assert_eq!(host.sim().owner(victim), Some(PLAYER));
            }
        }
    }
}

#[test]
#[ignore = "reads installed retail archives from VERA_ASSET_ROOT"]
fn retail_samples_decode_from_the_retail_asset_stack() {
    use crate::visuals::{AssetLimits, VisualAssets};
    use engine_assets::{
        ArchiveSource,
        csf_file::{CsfFile, MAX_CSF_BYTES},
    };
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("retail asset directory"));
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    let explosion = source
        .read("explolrg.shp", 16 * 1024 * 1024)
        .unwrap()
        .expect("retail explosion SHP");
    let explosion =
        engine_assets::shp_file::ShpFile::from_bytes_bounded(&explosion, 16 * 1024 * 1024).unwrap();
    assert_eq!((explosion.width, explosion.height), (182, 158));
    assert_eq!(explosion.frames.len(), 21);
    assert!(
        explosion.frames.iter().any(|frame| frame
            .pixels
            .iter()
            .filter(|&&index| index != 0)
            .count()
            > 500)
    );
    let language = source.cameo_source().unwrap();
    let csf = ["ra2md.csf", "ra2.csf"]
        .into_iter()
        .find_map(|name| language.read(name, MAX_CSF_BYTES).unwrap())
        .expect("default language archive must contain a CSF");
    let csf = CsfFile::from_bytes(&csf).unwrap();
    assert!(csf.get("Name:HTNK").is_some());
    let session = session();
    let host = &session.host;
    let config = VisualConfig::compile(
        "visuals.ini",
        &read("visuals.ini"),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    for name in ["AMCV", "HTNK", "GACNST", "Retail120mmShell"] {
        assert!(
            assets.has_template(host.symbols().template(name).unwrap().0),
            "{name}"
        );
    }
    let tank = host.symbols().template("HTNK").unwrap().0;
    assert_eq!(config.layers(tank).len(), 2);
    assert!(assets.has_layer(tank, 0));
    assert!(assets.has_layer(tank, 1));
}
