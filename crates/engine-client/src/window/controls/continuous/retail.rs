// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10.5 H2, see docs/milestones/m10-5-in-game.md. No OS events or screenshot.
//! One real spawn, one selection and one order, then the normal F9 writer and disk verifier.

use super::*;
use crate::app::{bundle, cncnet};
use crate::session::SessionHost;
use engine_assets::ArchiveSource;
use engine_map::{SurfaceId, SurfaceNode};
use engine_sim::EntityId;
use std::{env, fs, path::PathBuf};

const SPAWN: &str = "[Settings]
Name=Local
Scenario=spawnmap.ini
PlayerCount=1
AIPlayers=1
Side=0
Color=1
Seed=105579515
Bases=Yes
ShortGame=True
Crates=False
Credits=15000
UnitCount=10
GameSpeed=2
GameMode=1

[HouseHandicaps]
Multi2=2

[HouseCountries]
Multi2=7

[HouseColors]
Multi2=5

[SpawnLocations]
Multi1=0
Multi2=1
";

const NO_SCREENSHOT: &str = "headless input regression, no screenshot";

fn position(host: &SessionHost, entity: EntityId) -> CellCoord {
    host.sim().position(entity).unwrap().cell_floor()
}

fn alamo() -> App {
    let root = PathBuf::from(env::var_os("VERA_ASSET_ROOT").unwrap());
    let bytes = {
        let source = crate::app::retail::open_visual_sources(&root).unwrap();
        let mix = source
            .read("multimd.mix", 1024 * 1024 * 1024)
            .unwrap()
            .unwrap();
        engine_assets::mix_archive::MixArchive::from_shared(mix)
            .unwrap()
            .read("xmp29u2.map", 16 * 1024 * 1024)
            .unwrap()
            .unwrap()
    };
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let options = cncnet::parse(SPAWN, "").unwrap();
    let (_, session, _) =
        cncnet::load_session_with_art_from_inputs(&root, options, &bytes, Some(&pack)).unwrap();
    let host = &session.host;
    let base = host.symbols().template("AMCV").unwrap();
    let mcv = host
        .sim()
        .entities()
        .find(|&id| {
            host.sim().owner(id) == Some(LOCAL_HOUSE) && host.sim().template(id) == Some(base)
        })
        .expect("local starting MCV");
    let focus = position(host, mcv);
    let mut app = battle_view(session, focus);
    app.spawn_inputs = Some((SPAWN.as_bytes().to_vec(), bytes.to_vec()));
    app
}

struct TankBox {
    start: [f32; 2],
    end: [f32; 2],
    units: Vec<EntityId>,
}

// Use the visible spawn, not assumed slots or hard-coded unit coordinates. Pick
// a compact rectangle containing only tanks, before dispatching any input.
fn tank_box(app: &App) -> TankBox {
    let host = &app.session.host;
    let tank = host.symbols().template("MTNK").unwrap();
    let camera = app.display_camera.unwrap();
    let own: Vec<_> = app
        .display_frame
        .entities
        .iter()
        .filter_map(|e| {
            let id = EntityId::from_wire(e.handle.0)?;
            (host.sim().owner(id) == Some(LOCAL_HOUSE))
                .then(|| (id, camera.screen(crate::project_entity(e))))
        })
        .collect();
    let tanks: Vec<_> = own
        .iter()
        .filter_map(|&(id, point)| (host.sim().template(id) == Some(tank)).then_some(point))
        .collect();
    assert!((2..=10).contains(&tanks.len()), "opening tanks: {tanks:?}");
    let mut best = None;
    let mut shortest = f32::INFINITY;
    for (i, &[x, y]) in tanks.iter().enumerate() {
        for &[u, v] in &tanks[i + 1..] {
            let distance = (x - u).hypot(y - v);
            if distance >= shortest {
                continue;
            }
            let start = [x.min(u) - 3., y.min(v) - 3.];
            let end = [x.max(u) + 3., y.max(v) + 3.];
            let units: Vec<_> = own
                .iter()
                .filter_map(|&(id, [px, py])| {
                    (px >= start[0] && px <= end[0] && py >= start[1] && py <= end[1]).then_some(id)
                })
                .collect();
            if units
                .iter()
                .all(|&id| host.sim().template(id) == Some(tank))
            {
                best = Some(TankBox { start, end, units });
                shortest = distance;
            }
        }
    }
    best.expect("at least two friendly tanks in a separate rectangle")
}

fn distance(a: CellCoord, b: CellCoord) -> u32 {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))
}

// Require a vacant, level patch where the formation can spread around the
// clicked cell. Do not try commands until one happens to succeed.
fn open_ground(app: &App, units: &[EntityId]) -> CellCoord {
    let host = &app.session.host;
    let map = host.map();
    let sim = host.sim();
    let template = sim.template(units[0]).unwrap();
    let anchor = position(host, units[0]);
    let height = map.cell(anchor).unwrap().height;
    let vacant = |cell| {
        map.is_playable(cell) == Some(true)
            && map.cell(cell).is_some_and(|terrain| {
                terrain.ramp == 0
                    && terrain.height == height
                    && engine_sim::template_terrain_allows_cell(
                        host.rules(),
                        template,
                        terrain,
                        false,
                    )
            })
            && !sim.debug_node_occupied(SurfaceNode {
                cell,
                surface: SurfaceId(0),
            })
    };
    let square = |center: CellCoord, radius: i32| {
        (-radius..=radius).flat_map(move |dx| {
            (-radius..=radius).map(move |dy| CellCoord {
                x: center.x + dx,
                y: center.y + dy,
            })
        })
    };
    square(anchor, 8)
        .filter(|&c| units.iter().all(|&id| distance(position(host, id), c) >= 4))
        .filter(|&c| square(c, 1).all(vacant))
        .min_by_key(|&c| {
            units
                .iter()
                .map(|&id| distance(position(host, id), c))
                .sum::<u32>()
        })
        .expect("vacant ground near the Alamo starting formation")
}

fn verify_report(app: &App, commands: &[Command], hashes: &[u64]) {
    let host = &app.session.host;
    let report = bug_report::write(
        host,
        &app.display_camera.unwrap(),
        &app.selected,
        &app.previous_frame,
        &app.frame,
        Err(NO_SCREENSHOT.into()),
        app.spawn_inputs.as_ref(),
    )
    .unwrap();
    let dir = report.path;
    let (rules, map) = host.scenario_fingerprints();
    eprintln!(
        "The Alamo xmp29u2.map headless F9 {} frames={} map={map:016x} rules={rules:016x} hash={:016x}",
        dir.display(),
        hashes.len(),
        host.sim().state_hash()
    );
    let state: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("state.json")).unwrap()).unwrap();
    assert_eq!(state["git"], env!("VERA_GIT_HASH"));
    assert_eq!(state["frame"], host.sim().frame());
    assert_eq!(state["map_fingerprint"], format!("{map:016x}"));
    assert_eq!(state["rules_fingerprint"], format!("{rules:016x}"));
    assert_eq!(
        state["state_hash"],
        format!("{:016x}", hashes.last().unwrap())
    );
    assert_eq!(state["screenshot"]["error"], NO_SCREENSHOT);
    assert!(!dir.join("screenshot.png").exists());
    let selected = state["selected"].as_array().unwrap();
    assert_eq!(selected.len(), app.selected.len());
    for (item, handle) in selected.iter().zip(&app.selected) {
        assert_eq!(item["id"], handle.0);
        assert_eq!(item["template"], "MTNK");
        let id = EntityId::from_wire(handle.0).unwrap();
        let cell = position(host, id);
        assert_eq!(
            item["occupied"]["cell"],
            serde_json::json!([cell.x, cell.y])
        );
    }
    assert_eq!(fs::read(dir.join("spawn.ini")).unwrap(), SPAWN.as_bytes());
    assert_eq!(
        fs::read(dir.join("spawnmap.ini")).unwrap(),
        app.spawn_inputs.as_ref().unwrap().1
    );
    let mut replay = engine_net::Replay::read_file(dir.join("session.vareplay")).unwrap();
    assert_eq!(replay.map_fingerprint(), Some(map));
    assert_eq!(replay.frame_count(), hashes.len());
    assert!(replay.frame_commands_mut(0).unwrap().starts_with(commands));
    assert_eq!(bundle::verify(&dir).unwrap(), hashes);
    // The writer allocated a unique child. Never remove the configured root.
    if !["VERA_TEST_ARTIFACT_DIR", "VERA_BUG_DIR"]
        .iter()
        .all(|key| env::var_os(key).is_some_and(|v| !v.is_empty()))
    {
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
#[ignore = "requires installed MIX data and the retail map converter"]
fn retail_alamo_first_order_and_bug_bundle_replay() {
    let mut app = alamo();
    app.session.host.start_persistent_recording().unwrap();
    let team = tank_box(&app);
    let goal = open_ground(&app, &team.units);
    let [x, y] = point(&app, goal.x, goal.y);
    let selected = ids(&team.units);
    assert!(selected.len() >= 2);
    let frame = app.display_frame.frame;
    gesture(&mut app, team.start, team.end);
    assert_eq!(app.selected, selected);
    assert!(app.orders.is_empty());
    gesture(&mut app, [x - 5., y], [x, y]);
    assert_eq!(app.display_frame.frame, frame);
    assert_eq!(app.selected, selected);
    assert_eq!(app.orders.len(), 1);
    let commands = take_batch(&mut app);
    let [
        Command::Move {
            house,
            entities,
            target,
            append: false,
        },
    ] = &commands[..]
    else {
        panic!("first gesture produced {commands:?}");
    };
    assert_eq!(*house, LOCAL_HOUSE);
    assert_eq!(ids(entities), selected);
    assert_eq!(entities.len(), selected.len());
    assert_eq!(*target, goal);

    let host = &mut app.session.host;
    let starts: Vec<_> = entities.iter().map(|&id| position(host, id)).collect();
    host.step(&commands).unwrap();
    let mut hashes = vec![host.sim().state_hash()];
    let destinations: Vec<_> = entities
        .iter()
        .map(|&id| {
            host.sim()
                .debug_movement(id)
                .unwrap()
                .goal
                .expect("accepted movement")
                .cell
        })
        .collect();
    eprintln!("MTNK {selected:?} {starts:?} -> {goal:?}, assigned {destinations:?}");
    assert!(destinations.iter().all(|&cell| distance(cell, goal) <= 2));
    assert_eq!(
        destinations.iter().collect::<BTreeSet<_>>().len(),
        selected.len()
    );
    for _ in 1..360 {
        if entities
            .iter()
            .all(|&id| host.sim().movement_status(id).unwrap().arrivals > 0)
        {
            break;
        }
        host.step(&[]).unwrap();
        hashes.push(host.sim().state_hash());
    }
    for ((&id, start), end) in entities.iter().zip(starts).zip(destinations) {
        assert_ne!(start, end);
        assert_eq!(
            position(host, id),
            end,
            "MTNK {id:?} did not reach its allocated cell"
        );
        assert_eq!(host.sim().movement_status(id).unwrap().arrivals, 1);
    }
    app.previous_frame = host.snapshot_for(LOCAL_HOUSE, None);
    host.step(&[]).unwrap();
    hashes.push(host.sim().state_hash());
    app.frame = host.snapshot_for(LOCAL_HOUSE, None);
    verify_report(&app, &commands, &hashes);
}
