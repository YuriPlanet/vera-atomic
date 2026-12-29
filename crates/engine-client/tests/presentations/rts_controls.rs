// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use engine_client::{session::SessionHost, sidebar::SidebarConfig};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Replay, ReplayError};
use engine_schema::{IniLayer, compile_layers};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget};

const HOUSE: HouseId = HouseId(0);
const OVERLAY: &str = include_str!("../fixtures/rts-controls.ini");
const SIDEBAR: &str = include_str!("../fixtures/rts-controls.ui.ini");

fn position(x: i32, y: i32) -> Position {
    let center = |n| SimFixed::from_bits((i64::from(n) << 32) + (1 << 31));
    Position {
        x: center(x),
        y: center(y),
    }
}

fn scene() -> SessionHost {
    let compilation = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: include_str!("../../src/app/session/demo.ini"),
        },
        IniLayer {
            name: "rts-controls.ini",
            text: OVERLAY,
        },
    ])
    .unwrap();
    let scout = compilation.symbols.template("Scout").unwrap();
    let map = StaticMap::from_cells(
        (0..8)
            .flat_map(|y| {
                (0..12).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            blocked: false,
                            edges: 15,
                            height: 0,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let scouts = [position(2, 2), position(3, 4)]
        .into_iter()
        .map(|position| Command::Spawn {
            template: scout,
            house: HOUSE,
            position,
        })
        .collect();
    SessionHost::new(
        map,
        compilation,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        scouts,
    )
    .unwrap()
}

fn request(host: &SessionHost, caster: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house: HOUSE,
        caster: caster.into(),
        ability: host.symbols().ability(name).unwrap(),
    }
}

fn find(host: &SessionHost, name: &str) -> EntityId {
    let template = host.symbols().template(name).unwrap();
    host.sim()
        .entities()
        .find(|&entity| host.sim().template(entity) == Some(template))
        .unwrap()
}

fn funds(host: &SessionHost) -> i64 {
    let funds = host.symbols().counter("Funds").unwrap();
    host.sim()
        .counter(ScopeTarget::House(HOUSE), funds)
        .unwrap()
}

#[test]
fn rules_drive_deploy_repair_placement_and_sell_through_a_saved_recording() {
    let mut host = scene();
    SidebarConfig::compile("rts-controls.ui.ini", SIDEBAR, host.rules(), host.symbols()).unwrap();
    let [base_unit, scout] = host.sim().entities().collect::<Vec<_>>()[..] else {
        panic!("two units in the scenario");
    };
    host.start_recording().unwrap();

    host.step(&[request(&host, base_unit, "Repair")]).unwrap();
    assert_eq!(funds(&host), 50, "full health repair does not charge");
    host.step(&[request(&host, base_unit, "Deploy")]).unwrap();
    let outpost = find(&host, "Outpost");
    assert_eq!(host.sim().position(base_unit), None);
    assert_eq!(host.sim().position(outpost), Some(position(2, 2)));
    assert_eq!(host.sim().owner(outpost), Some(HOUSE));

    let rally = CellCoord { x: 7, y: 2 };
    host.step(&[
        Command::AttackMove {
            house: HOUSE,
            entities: vec![scout],
            target: CellCoord { x: 4, y: 4 },
            append: false,
        },
        Command::Stop {
            house: HOUSE,
            entities: vec![scout],
        },
        Command::Guard {
            retaliate: true,
            house: HOUSE,
            entities: vec![scout],
            target: Some(CellCoord { x: 3, y: 4 }),
        },
        Command::SetRallyPoint {
            house: HOUSE,
            factories: vec![outpost],
            target: rally,
        },
    ])
    .unwrap();
    assert_eq!(host.sim().factory_rally_point(outpost), Some(rally));
    host.step(&[Command::ForceAttack {
        house: HOUSE,
        entities: vec![scout],
        target: AbilityTarget::Entity(outpost),
    }])
    .unwrap();
    assert_eq!(host.sim().health(outpost), Some((180, 200)));
    host.step(&[
        Command::Stop {
            house: HOUSE,
            entities: vec![scout],
        },
        request(&host, outpost, "Repair"),
    ])
    .unwrap();
    assert_eq!(host.sim().health(outpost), Some((200, 200)));
    assert_eq!(funds(&host), 45);

    host.step(&[
        request(&host, outpost, "BuildAnnex"),
        request(&host, outpost, "TrainScout"),
    ])
    .unwrap();
    for _ in 0..25 {
        host.step(&[]).unwrap();
    }
    let annex = find(&host, "Annex");
    host.step(&[request(&host, annex, "PlaceAnnex")]).unwrap();
    let cast = host
        .sim()
        .cast_sessions(annex)
        .into_iter()
        .next()
        .unwrap()
        .id;
    for cell in [CellCoord { x: 2, y: 2 }, CellCoord { x: 6, y: 5 }] {
        let valid = cell.x == 6;
        let forecast = host.sim().preview_blueprint_at(HOUSE, annex, cell).unwrap();
        assert_eq!(forecast.valid, valid);
        host.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: host.sim().cast_session(annex, cast).unwrap().attempt,
            house: HOUSE,
            caster: annex.into(),
            cast,
            target: AbilityTarget::Cell(cell),
        }])
        .unwrap();
        assert_eq!(host.sim().is_blueprint_pending(annex), Some(!valid));
    }
    assert_eq!(host.sim().position(annex), Some(position(6, 5)));

    for _ in 0..35 {
        host.step(&[]).unwrap();
    }
    let trained = host
        .sim()
        .entities()
        .find(|&entity| ![annex, outpost, scout].contains(&entity))
        .unwrap();
    assert_eq!(
        host.sim().position(trained),
        Some(position(rally.x, rally.y))
    );

    host.step(&[request(&host, outpost, "Sell")]).unwrap();
    assert_eq!(host.sim().position(outpost), None);
    assert_eq!(funds(&host), 45);
    let replay = host.finish_recording().unwrap();
    let path =
        std::env::temp_dir().join(format!("vera-atomic-rts-{}.vareplay", std::process::id()));
    replay.write_file(&path).unwrap();
    let stored = Replay::read_file(&path);
    std::fs::remove_file(&path).unwrap();
    let mut stored = stored.unwrap();
    let hashes = host.verify(&stored).unwrap();
    assert_eq!(hashes.last(), Some(&host.sim().state_hash()));
    let Some(Command::SetRallyPoint { target, .. }) =
        stored.frame_commands_mut(2).unwrap().last_mut()
    else {
        panic!("the third frame contains the rally order");
    };
    target.x += 1;
    assert!(matches!(
        host.verify(&stored),
        Err(ReplayError::Diverged { frame: 3, .. })
    ));
}

// Temporary evidence capture: remove after producing the reviewed screenshot.
