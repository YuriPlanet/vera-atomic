// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
#[ignore = "requires retail SHP sheets"]
fn retail_badge_and_gain_sheets() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    for name in ["bombcurs", "veteran", "mindanim", "mindanimr"] {
        let bytes = source
            .read(&format!("{name}.shp"), 16 << 20)
            .unwrap()
            .unwrap_or_else(|| panic!("missing {name}"));
        let art = engine_assets::shp_file::ShpFile::from_bytes_bounded(&bytes, 16 << 20).unwrap();
        let expected = match name {
            "bombcurs" => (55, 43, 13),
            "veteran" => (31, 30, 23),
            _ => (30, 22, 8),
        };
        assert_eq!((art.width, art.height, art.frames.len()), expected);
        assert!(art.frames.iter().all(|f| f.pixels.iter().any(|&b| b != 0)));
    }
}

#[test]
#[ignore = "requires retail SHP sheets"]
fn retail_fragment_sheets_decode_complete_loops() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    let names = (1..=10)
        .flat_map(|n| {
            ["lg", "sm"].map(|size| format!("{}{n}{size}", if n == 10 { "dbrs" } else { "dbris" }))
        })
        .chain(["dbri-wm1", "dbri-wm2", "dbri-wm3", "h2o_exp3", "wake1"].map(str::to_owned));
    for name in names {
        let bytes = source
            .read(&format!("{name}.shp"), 16 << 20)
            .unwrap()
            .unwrap_or_else(|| panic!("missing {name}"));
        let art = engine_assets::shp_file::ShpFile::from_bytes_bounded(&bytes, 16 << 20).unwrap();
        let expected = match name.as_str() {
            "h2o_exp3" => (112, 150, 16),
            "wake1" => (62, 31, 10),
            "dbrs10sm" => (30, 30, 30),
            _ if name.starts_with("dbri-wm") => (32, 28, 15),
            _ => (30, 30, 15),
        };
        assert_eq!(
            (art.width, art.height, art.frames.len()),
            expected,
            "{name}"
        );
        assert!(
            art.frames
                .iter()
                .any(|frame| frame.pixels.iter().any(|&v| v != 0)),
            "{name}"
        );
    }
}

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_shatter_follows_the_physical_flights_and_only_the_reached_surface() {
    use crate::app::skirmish::pack::{compile_extra, scenario_file};
    use engine_schema::LandType;
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    let overlay = std::fs::read_to_string(scenario_file("testing/fragment-field.ini")).unwrap();
    let c = compile_extra(&[("test", &overlay)]);
    let text = VisualConfig::read(scenario_file("visuals.ini")).unwrap();
    let text = format!(
        "{text}\n[HiddenBody:Test_DropWeight]\n[HiddenBody:Test_Witness]\n[AnimationBinding:ProbeHit]\nTrigger=ProjectileArrived\nSubject=Test_DropWeight\nContactLand=Clear\nAnimList=TWLT036\n"
    );
    let cfg = VisualConfig::compile("pack", &text, &c.rules, &c.symbols).unwrap();
    let mut view = SceneVisuals::load(cfg, &source, flat_map().bounds()).unwrap();
    for terrain in [LandType::Clear, LandType::Water] {
        let ground = TerrainCell {
            blocked: false,
            edges: 15,
            height: 0,
            ramp: 0,
            land_type: terrain as u8,
        };
        let cells = (0..32)
            .flat_map(|x| (0..32).map(move |y| (CellCoord { x, y }, ground)))
            .collect();
        let mut host = SessionHost::new(
            StaticMap::from_cells(cells).unwrap(),
            c.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Vec::new(),
        )
        .unwrap();
        host.enable_presentation();
        let start = Command::Spawn {
            house: HouseId(0),
            template: c.symbols.template("Test_ScatterPanel").unwrap(),
            position: Position {
                x: SimFixed::from_bits((11_i64 << 32) + (1_i64 << 31)),
                y: SimFixed::from_bits((11_i64 << 32) + (1_i64 << 31)),
            },
        };
        let mut pieces = 0;
        let mut settled = 0;
        let mut visible = [false; 4];
        let mut trails = 0;
        for step in 0..=140 {
            host.step(if step == 0 {
                std::slice::from_ref(&start)
            } else {
                &[]
            })
            .unwrap();
            let f = host.snapshot();
            let cues = &f.transient_fx.cues;
            view.update_with_terrain(&f, cues, &[], None, Some(&host))
                .unwrap();
            assert_eq!(view.debris.count(), 0);
            if step == 0 {
                pieces = f.entities.len();
                assert!((4..=5).contains(&pieces));
            }
            for e in &f.entities {
                let mut actual = view
                    .sprites
                    .instances
                    .iter()
                    .filter(|s| s.entity == e.handle);
                let sprite = actual.next().expect("visible thrown piece");
                assert_eq!(
                    sprite.position,
                    world(Point {
                        x: e.x,
                        y: e.y,
                        z: e.z
                    })
                );
                assert!(!sprite.pickable);
                assert!(actual.next().is_none());
            }
            let hits = cues
                .iter()
                .filter(|e| {
                    if let CueKind::ProjectileArrived { contact_land, .. } = e.kind {
                        assert_eq!(contact_land, Some(terrain as u8));
                        return true;
                    }
                    false
                })
                .count();
            settled += hits;
            assert_eq!(f.entities.len() + settled, pieces);
            let started: Vec<_> = view
                .animation_pool
                .take_sounds()
                .into_iter()
                .filter_map(|e| e.start.then_some(e.name))
                .collect();
            let count = |name| started.iter().filter(|n| n.as_str() == name).count();
            trails += count("SMOKEY2");
            let water = if terrain == LandType::Water { hits } else { 0 };
            assert_eq!(count("WAKE1"), water, "{step} {started:?}");
            assert_eq!(count("Anim_SplashSmall"), water);
            assert_eq!(count("TWLT026") + count("TWLT036"), hits - water);
            for (v, a) in visible.iter_mut().zip([0.25, 0.5, 0.75, 1.]) {
                *v |= view.sprites.instances.iter().any(|s| s.opacity == a);
            }
            if step == 17 || settled == pieces && hits != 0 {
                let _ = render(
                    &format!("shatter-{terrain:?}-{step}"),
                    &Geometry::empty(&view.sprites),
                    project(12., 12., 0.),
                    384,
                );
            }
        }
        eprintln!("{terrain:?}: {pieces} pieces, {settled} hits, {trails} trail clips");
        assert_eq!(settled, pieces);
        assert!(trails > 0);
        if terrain == LandType::Clear {
            assert!(visible.into_iter().all(|v| v));
        }
        assert_eq!(view.animation_pool.len(), 0);
        assert!(view.sprites.instances.is_empty());
    }
    // Replay a real contact three times. Future clips reserve the visible pool
    // without expiring or generating any sounds during the short test.
    let mut baseline = Vec::new();
    for pass in 0..3 {
        let mut host = SessionHost::new(
            flat_map(),
            c.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Vec::new(),
        )
        .unwrap();
        if pass != 0 {
            host.enable_presentation();
        }
        let spawn = |kind| Command::Spawn {
            house: HouseId(0),
            template: c.symbols.template(kind).unwrap(),
            position: Position {
                x: SimFixed::from_bits((7_i64 << 32) + (1_i64 << 31)),
                y: SimFixed::from_bits((7_i64 << 32) + (1_i64 << 31)),
            },
        };
        let commands = [spawn("Test_Witness"), spawn("Test_DropSample")];
        let mut dropped = 0;
        let mut clips = 0;
        for step in 0..=40 {
            host.step(if step == 0 { &commands } else { &[] }).unwrap();
            let sim = host.sim();
            let id = sim
                .entities()
                .find(|&id| sim.template(id) == c.symbols.template("Test_Witness"))
                .unwrap();
            let state = (sim.state_hash(), sim.health(id));
            assert_eq!(state.1, Some((if step < 5 { 100 } else { 80 }, 100)));
            if pass == 0 {
                baseline.push(state);
                continue;
            }
            assert_eq!(state, baseline[step]);
            let f = host.snapshot();
            dropped += view
                .update_with_terrain(&f, &f.transient_fx.cues, &[], None, Some(&host))
                .unwrap();
            // The witness only measures damage. Neither probe has battlefield art.
            let witness = f
                .entities
                .iter()
                .find(|e| e.template_id == c.symbols.template("Test_Witness").unwrap().0)
                .unwrap()
                .handle;
            assert!(view.hidden_entities.contains(&witness));
            assert!(view.sprites.instances.iter().all(|s| s.entity != witness));
            if step < 5 {
                let drop_id = f
                    .entities
                    .iter()
                    .find(|e| e.template_id == c.symbols.template("Test_DropWeight").unwrap().0)
                    .unwrap()
                    .handle;
                assert!(view.hidden_entities.contains(&drop_id));
                assert!(view.sprites.instances.iter().all(|s| s.entity != drop_id));
            }
            if pass == 2 && step == 0 {
                while view.animation_pool.emit(0, u64::MAX / 2, [7., 7., 0.], 0) == 0 {}
            }
            clips += view
                .animation_pool
                .take_sounds()
                .into_iter()
                .filter(|e| e.start && e.name == "TWLT036")
                .count();
        }
        if pass == 1 {
            assert_eq!((dropped, clips), (0, 1));
        }
        if pass == 2 {
            assert!(dropped > 0);
            assert_eq!(clips, 0);
        }
    }
}
