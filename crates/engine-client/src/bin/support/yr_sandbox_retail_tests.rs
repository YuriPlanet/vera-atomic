// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_client::sidebar::TacticalAbility;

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
        CellCoord { x: 4, y: 2 }
    );
    assert_eq!(
        host.sim().position(tank).unwrap().cell_floor(),
        CellCoord { x: 7, y: 7 }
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
        CellCoord { x: 4, y: 2 }
    );
    assert_eq!(house_counter(host, "PowerSupply"), supply);
    assert_eq!(house_counter(host, "PowerDemand"), demand);

    let template = host.symbols().template("HTNK").unwrap();
    host.step(&[Command::Spawn {
        house: HouseId(1),
        template,
        position: Position {
            x: SimFixed::from_bits((7_i64 << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits((11_i64 << 32) + (1_i64 << 31)),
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
                    host.sim().position(id).map(|p| p.cell_floor())
                        == Some(CellCoord { x: 9, y: 8 })
                })
                .unwrap();
            let before: Vec<_> = host.sim().entities().collect();
            let center = |n: i32| SimFixed::from_bits((i64::from(n) << 32) + (1_i64 << 31));
            let spawn = |name: &str, house, x, y| Command::Spawn {
                house,
                template: host.symbols().template(name).unwrap(),
                position: Position {
                    x: center(x),
                    y: center(y),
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
                target: CellCoord { x: 12, y: 8 },
                append: false,
            }])
            .unwrap();
            let mut entered_gate = false;
            for _ in 0..600 {
                let mover_cell = host.sim().position(mover).unwrap().cell_floor();
                let victim_cell = host.sim().position(victim).map(|p| p.cell_floor());
                entered_gate |= mover_cell == CellCoord { x: 10, y: 8 };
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
fn retail_samples_decode_from_the_grid_asset_stack() {
    use engine_client::visuals::{AssetLimits, VisualAssets};
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("retail asset directory"));
    let source = crate::support::retail::open_grid_sources(Some(&root)).unwrap();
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
