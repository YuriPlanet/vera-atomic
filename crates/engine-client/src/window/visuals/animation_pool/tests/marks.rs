// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::{
    scenario::SceneFile,
    session::{RuleLayerFile, ScenarioSession},
};

fn marked() -> String {
    let clip = CONFIG.replace("Opacity=75",
        "Smudge.AtFrame=1\nSmudge.Art=Spot\nSmudge.Ticks=0\nSmudge.MaxHeight=30\nSmudge.Land=Clear,Rough");
    format!("{clip}[SmudgeVisual:Spot]\nImages=anim.shp\nPalette=anim.pal\n")
}

#[test]
fn clip_smudge_requires_a_valid_frame_and_bundled_art() {
    let compiled = compile_ini("rules", RULES).unwrap();
    let parse = |s: &str| VisualConfig::compile("visuals", s, &compiled.rules, &compiled.symbols);
    for (a, b) in [
        ("Smudge.Art=Spot", ""),
        ("Smudge.Art=Spot", "Smudge.Art=Missing"),
        ("Smudge.AtFrame=1", ""),
        ("Smudge.AtFrame=1", "Smudge.AtFrame=2"),
        ("MaxHeight=30", "MaxHeight=0"),
        ("Clear,Rough", "Clear,Clear"),
        ("Clear,Rough", "Lava"),
    ] {
        assert!(parse(&marked().replace(a, b)).is_err(), "{a} -> {b}");
    }
    let required = parse(&marked().replace("Images=anim.shp", "Images=no-file.shp")).unwrap();
    assert!(VisualAssets::load(&required, &Source, AssetLimits::default()).is_err());
}

#[test]
fn clip_smudge_crosses_once_in_forward_reverse_and_loop_clocks() {
    for (text, expected) in [
        (marked(), 1),
        (
            marked().replace("TicksPerFrame=1", "TicksPerFrame=2\nPlayback=Reverse"),
            0,
        ),
        (
            marked().replace("TicksPerFrame=1", "TicksPerFrame=2\nLoopEnd=1\nLoopCount=3"),
            6,
        ),
    ] {
        let (config, mut assets, _, _, _) = fixture(&text);
        let mut pool = Pool::default();
        assert_eq!(pool.emit(0, 8, [0.; 3], 9), 0);
        let mut scene = SpriteScene::default();
        for t in 0..=expected {
            pool.draw_from(0, 8 + t, &config, &mut assets, &mut scene)
                .unwrap();
            pool.draw_from(0, 8 + t, &config, &mut assets, &mut scene)
                .unwrap();
            assert_eq!(pool.stamps.len(), usize::from(t == expected));
        }
        let mut after = Pool::default();
        after.copy_from(&pool);
        after
            .draw_from(0, 8 + expected, &config, &mut assets, &mut scene)
            .unwrap();
        assert!(after.stamps.is_empty());
    }
}

#[test]
fn clip_smudge_checks_height_terrain_foundations_and_observer_reset() {
    use crate::window::visuals::runtime_tests::{entity, packet};
    use engine_render_proto::{Cell, TerrainPacket};

    let coords = (0..6).map(|x| CellCoord { x, y: 0 });
    let map = StaticMap::from_cells(
        coords
            .clone()
            .map(|coord| {
                (
                    coord,
                    TerrainCell {
                        height: 0,
                        ramp: u8::from(coord.x == 1),
                        blocked: false,
                        edges: 15,
                        land_type: if coord.x == 2 { 3 } else { 0 },
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let scene = SceneFile::parse(
        "s",
        "[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=0\nAlliance=1\n",
    )
    .unwrap();
    let rules = RuleLayerFile::new(
        "rules".into(),
        "[Entity:Tank]\nFootprint=Rect(2,1)\n[Entity:Shell]\n".into(),
    );
    let host = ScenarioSession::from_map_with_scene(map, Some(&rules), &scene)
        .unwrap()
        .host;
    let terrain = TerrainIndex::new(&TerrainPacket {
        cells: coords
            .map(|cell| Cell {
                x: cell.x,
                y: 0,
                height: 0,
                blocked: false,
            })
            .collect(),
    });
    let config = VisualConfig::compile("v", &marked(), host.rules(), host.symbols()).unwrap();
    let mut visuals = SceneVisuals::load(config, &Source, host.map().bounds()).unwrap();
    let tank = host.symbols().template("Tank").unwrap().0;
    let observer = entity(7, tank, 4i64 << 32, 0);
    for x in 0..6 {
        let height = if x == 3 { 30. } else { 29. };
        visuals
            .animation_pool
            .emit(0, 2, [x as f32 + 0.5, 0.5, height / 256.], x);
    }
    let mut frame = packet(3, &[observer]);
    let observe = |v: &mut SceneVisuals, f: &RenderFramePacket| {
        v.update_with_terrain(f, &[], &[], Some(&terrain), Some(&host))
            .unwrap();
    };
    observe(&mut visuals, &frame);
    for x in 0..6 {
        assert_eq!(
            visuals
                .smudges
                .has_ground_art((x, 0), "spot", 3, &visuals.sprites),
            x == 0,
            "cell {x}"
        );
    }
    frame.observer = Some(1);
    observe(&mut visuals, &frame);
    assert!(
        !visuals
            .smudges
            .has_ground_art((0, 0), "spot", 3, &visuals.sprites)
    );
}
