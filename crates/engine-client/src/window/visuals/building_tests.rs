// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    SceneVisuals,
    building::Slots,
    runtime_tests::{Practice, entity, packet},
};
use crate::visuals::{VisualConfig, VisualPose};
use engine_render_proto::Gauge;
use engine_schema::compile_ini;
use std::sync::Arc;

#[path = "building_transform_tests.rs"]
mod transform_tests;

const BASE: &str = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Frames=3\n\
[Layer:B:Bib]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nOrder=Behind\nFrameSync=Body\n\
[Layer:B:GroundNormal]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nOrder=Behind\nIdle.Start=10\nSlot=GroundDoor\n\
[Layer:B:GroundYellow]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nOrder=Behind\nIdle.Start=11\nSlot=GroundDoor\nPriority=2\nWhen.HealthAtMost=50\n\
[Layer:B:DoorYellow]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=5\nSlot=Door\nPriority=2\nWhen.HealthAtMost=50\n\
[Layer:B:DoorNormal]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=4\nSlot=Door\n\
[Layer:B:Build]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=6\nIdle.Frames=4\nRole=ReplaceBody\nPlayback=Once\nWhen.HealthAtMost=25\n";

#[test]
fn bib_and_roof_door_follow_body_and_health_at_runtime() {
    let c = compile_ini("rules", "[Entity:B]\n").unwrap();
    let config = VisualConfig::compile("visuals", BASE, &c.rules, &c.symbols).unwrap();
    let id = c.symbols.template("B").unwrap().0;
    let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();
    let mut e = entity(1, id, 0, 0);
    e.health = Some(Gauge {
        current: 80,
        maximum: 100,
    });
    scene.update(&packet(1, &[e]), &[], &[]).unwrap();
    assert_eq!(scene.sprites.instances.len(), 4);
    assert!(Arc::ptr_eq(
        &scene.sprites.instances[0].frame,
        &scene.sprites.instances[2].frame
    ));
    assert!(scene.sprites.instances[2].primary && scene.sprites.instances[2].pickable);
    let ground_normal = scene.sprites.instances[1].frame.clone();
    let normal = scene.sprites.instances[3].frame.clone();
    e.health = Some(Gauge {
        current: 50,
        maximum: 100,
    });
    scene.update(&packet(2, &[e]), &[], &[]).unwrap();
    assert!(!Arc::ptr_eq(&normal, &scene.sprites.instances[3].frame));
    assert!(!Arc::ptr_eq(
        &ground_normal,
        &scene.sprites.instances[1].frame
    ));
    e.health = Some(Gauge {
        current: 20,
        maximum: 100,
    });
    scene.update(&packet(3, &[e]), &[], &[]).unwrap();
    assert!(scene.sprites.instances[2].primary && scene.sprites.instances[2].pickable);
    assert!(Arc::ptr_eq(
        &scene.sprites.instances[0].frame,
        &scene.sprites.instances[2].frame
    ));
}

#[test]
fn unchanged_once_clock_survives_unrelated_paused_reload() {
    let c = compile_ini("rules", "[Entity:B]\n").unwrap();
    let old = VisualConfig::compile("old", BASE, &c.rules, &c.symbols).unwrap();
    let new = VisualConfig::compile(
        "new",
        &(BASE.to_owned() + "\n[Lighting]\nAmbient=.5\n"),
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    let id = c.symbols.template("B").unwrap().0;
    let mut e = entity(1, id, 0, 0);
    e.health = Some(Gauge {
        current: 20,
        maximum: 100,
    });
    let mut slots = Slots::default();
    slots.begin();
    slots.select(old.layers(id), &e, None, 10, None, None);
    slots.finish();
    slots.begin();
    slots.select(old.layers(id), &e, None, 12, None, None);
    slots.finish();
    let mut reloaded = Slots::compatible(&slots, Some(&old), Some(&new));
    reloaded.begin();
    let selected = reloaded.select(new.layers(id), &e, None, 12, None, None);
    assert_eq!(
        selected.poses[selected.replacement.unwrap()],
        Some(VisualPose::Idle { elapsed_frames: 2 })
    );
}

#[test]
fn house_counter_condition_holds_and_resumes_the_same_frame() {
    use crate::session::SessionHost;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_sim::{Command, HouseId, HouseSetup, ScopeTarget};
    let rules = compile_ini("rules", "[Entity:B]\n[Counter:Supply]\nScope=House\nMin=0\nMax=10\nInitial=10\n[Counter:Demand]\nScope=House\nMin=0\nMax=10\nInitial=5\n").unwrap();
    let ini = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n[Layer:B:Active]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Frames=8\nPause.OwnerCounter=Supply\nPause.OwnerBelow=Demand\n";
    let config = VisualConfig::compile("visuals", ini, &rules.rules, &rules.symbols).unwrap();
    let id = rules.symbols.template("B").unwrap().0;
    let supply = rules.symbols.counter("Supply").unwrap();
    let map = StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        },
    )])
    .unwrap();
    let mut host = SessionHost::new(
        map,
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![],
    )
    .unwrap();
    let e = entity(1, id, 0, 0);
    let mut slots = Slots::default();
    let sample = |slots: &mut Slots, host: &SessionHost, now| {
        slots.begin();
        let pose = slots
            .select(config.layers(id), &e, Some(host), now, None, None)
            .poses[0];
        slots.finish();
        pose
    };
    assert_eq!(
        sample(&mut slots, &host, 0),
        Some(VisualPose::Idle { elapsed_frames: 0 })
    );
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: supply,
        delta: -8,
    }])
    .unwrap();
    assert_eq!(
        sample(&mut slots, &host, 2),
        Some(VisualPose::Idle { elapsed_frames: 2 })
    );
    assert_eq!(
        sample(&mut slots, &host, 6),
        Some(VisualPose::Idle { elapsed_frames: 2 })
    );
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: supply,
        delta: 8,
    }])
    .unwrap();
    assert_eq!(
        sample(&mut slots, &host, 7),
        Some(VisualPose::Idle { elapsed_frames: 2 })
    );
    assert_eq!(
        sample(&mut slots, &host, 8),
        Some(VisualPose::Idle { elapsed_frames: 3 })
    );
}

#[test]
fn water_type_layer_swaps_on_water_and_restores_on_land() {
    use crate::session::SessionHost;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_sim::HouseSetup;
    let rules = compile_ini("rules", "[Entity:B]\n").unwrap();
    let ini = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Frames=3\n\
[Layer:B:Body]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Frames=3\nWhen.WaterType=Land\n\
[Layer:B:WaterHull]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=1\nIdle.Frames=3\nWhen.WaterType=Water\n";
    let config = VisualConfig::compile("visuals", ini, &rules.rules, &rules.symbols).unwrap();
    let id = rules.symbols.template("B").unwrap().0;
    let map = StaticMap::from_cells(vec![
        (
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        ),
        (
            CellCoord { x: 1, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 3,
                height: 0,
                blocked: false,
                edges: 15,
            },
        ),
    ])
    .unwrap();
    let host = SessionHost::new(
        map,
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![],
    )
    .unwrap();
    let layers = config.layers(id);
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0].state.water_type, Some(-1));
    assert_eq!(layers[1].state.water_type, Some(3));
    let mut slots = Slots::default();
    let land = entity(1, id, 0, 0);
    let mut water = entity(2, id, 0, 0);
    water.x = 1 << 32;
    assert_eq!(
        host.map()
            .surface_cell(engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell: CellCoord { x: 1, y: 0 },
            })
            .unwrap()
            .land_type,
        3
    );
    let active = |slots: &mut Slots, entity: &engine_render_proto::Entity, now| {
        slots
            .select(config.layers(id), entity, Some(&host), now, None, None)
            .poses
            .iter()
            .map(Option::is_some)
            .collect::<Vec<_>>()
    };
    slots.begin();
    assert_eq!(active(&mut slots, &land, 0), vec![true, false]);
    assert_eq!(active(&mut slots, &water, 0), vec![false, true]);
    slots.begin();
    assert_eq!(active(&mut slots, &land, 2), vec![true, false]);
}

#[test]
fn more_than_eight_slots_choose_priority_independently() {
    let c = compile_ini("rules", "[Entity:B]\n").unwrap();
    let mut text = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n".to_owned();
    for index in 0..12 {
        for (name, priority, frame) in [("Normal", 0, 1), ("Yellow", 1, 2)] {
            text.push_str(&format!("[Layer:B:{name}{index:02}]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start={frame}\nSlot=Part{index}\nPriority={priority}\n"));
            if name == "Yellow" {
                text.push_str("When.HealthAtMost=50\n");
            }
        }
    }
    let config = VisualConfig::compile("visuals", &text, &c.rules, &c.symbols).unwrap();
    let id = c.symbols.template("B").unwrap().0;
    let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();
    let mut e = entity(1, id, 0, 0);
    e.health = Some(Gauge {
        current: 100,
        maximum: 100,
    });
    scene.update(&packet(1, &[e]), &[], &[]).unwrap();
    assert_eq!(scene.sprites.instances.len(), 13);
    let normal = scene.sprites.instances[1].frame.clone();
    e.health = Some(Gauge {
        current: 50,
        maximum: 100,
    });
    scene.update(&packet(2, &[e]), &[], &[]).unwrap();
    assert_eq!(scene.sprites.instances.len(), 13);
    assert!(!Arc::ptr_eq(&normal, &scene.sprites.instances[1].frame));
    assert!(
        scene.sprites.instances[1..]
            .iter()
            .all(|sprite| Arc::ptr_eq(&sprite.frame, &scene.sprites.instances[1].frame))
    );
}

#[test]
fn reverse_replacement_runs_to_and_holds_its_first_frame() {
    let c = compile_ini("rules", "[Entity:B]\n").unwrap();
    let text = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n[Layer:B:Sell]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=4\nIdle.Frames=4\nPlayback=Reverse\nRole=ReplaceBody\n";
    let config = VisualConfig::compile("visuals", text, &c.rules, &c.symbols).unwrap();
    let id = c.symbols.template("B").unwrap().0;
    let e = entity(1, id, 0, 0);
    let mut slots = Slots::default();
    for (now, expected) in [(10, 3), (12, 1), (20, 0)] {
        slots.begin();
        let selected = slots.select(config.layers(id), &e, None, now, None, None);
        assert_eq!(
            selected.poses[selected.replacement.unwrap()],
            Some(VisualPose::Idle {
                elapsed_frames: expected
            })
        );
        slots.finish();
    }
}

#[test]
fn short_paired_bib_is_omitted_for_tag_selected_deploy_and_long_body_frames() {
    use crate::session::SessionHost;
    use engine_assets::{ArchiveSource, AssetError, SharedBytes};
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_render_proto::Handle;
    use engine_sim::{Command, HouseId, HouseSetup, Position};

    struct ShortBib;
    impl ArchiveSource for ShortBib {
        fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
            if name != "bib.shp" {
                return Practice.read(name, max);
            }
            let mut bytes = Vec::new();
            for value in [0_u16, 1, 1, 4] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            for frame in 0..4_u32 {
                for value in [0_u16, 0, 1, 1] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                bytes.extend_from_slice(&[0; 12]);
                bytes.extend_from_slice(&(104 + frame).to_le_bytes());
            }
            bytes.extend_from_slice(&[1, 2, 3, 4]);
            Ok(Some(Arc::<[u8]>::from(bytes).into()))
        }
    }
    let rules = compile_ini("rules", "[Entity:B]\n").unwrap();
    let id = rules.symbols.template("B").unwrap();
    let ini = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Frames=2\n[Layer:B:Bib]\nKind=SHP\nImage=bib.shp\nPalette=practice.pal\nOrder=Behind\nFrameSync=Body\nShadow=yes\n[Layer:B:Deploy]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=2\nRole=ReplaceBody\nPlayback=Once\nWhen.Tag=B\n";
    let config = VisualConfig::compile("visuals", ini, &rules.rules, &rules.symbols).unwrap();
    let map = StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        },
    )])
    .unwrap();
    let host = SessionHost::new(
        map,
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![Command::Spawn {
            template: id,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }],
    )
    .unwrap();
    let mut e = entity(1, id.0, 0, 0);
    e.handle = Handle(host.sim().entities().next().unwrap().to_wire());
    let mut scene = SceneVisuals::load(config, &ShortBib, None).unwrap();
    scene.update(&packet(0, &[e]), &[], &[]).unwrap();
    assert_eq!(
        scene.sprites.instances.len(),
        3,
        "paired bib and its shadow are drawn for body frame zero"
    );
    let bib_frame_zero = scene.sprites.instances[1].frame.clone();
    scene.update(&packet(1, &[e]), &[], &[]).unwrap();
    assert_eq!(scene.sprites.instances.len(), 3);
    assert!(!Arc::ptr_eq(
        &bib_frame_zero,
        &scene.sprites.instances[1].frame
    ));
    scene
        .update_with_terrain(&packet(2, &[e]), &[], &[], None, Some(&host))
        .unwrap();
    assert_eq!(
        scene.sprites.instances.len(),
        1,
        "frame two is in the shadow half and must not be drawn as a bib"
    );
    assert!(scene.sprites.instances[0].primary);

    let long_body = ini.replace("Idle.Frames=2", "Idle.Start=3\nIdle.Frames=1");
    let config =
        VisualConfig::compile("visuals", &long_body, host.rules(), host.symbols()).unwrap();
    let mut scene = SceneVisuals::load(config, &ShortBib, None).unwrap();
    scene.update(&packet(1, &[e]), &[], &[]).unwrap();
    assert_eq!(
        scene.sprites.instances.len(),
        1,
        "disjoint normal body frame omits the short bib"
    );
}

#[test]
fn points_select_one_variant_per_anchor_and_cycles_include_endpoints() {
    let c = compile_ini("rules", "[Entity:B]").unwrap();
    let cfg = VisualConfig::compile(
        "v",
        r#"[Visual:B]
Kind=SHP
Image=practice.shp
Palette=practice.pal
[VisualPreset:A]
Host=Layer
Kind=SHP
Image=practice.shp
Palette=practice.pal
Anchor=1,1
When.HealthAtMost=50
[VisualPreset:C]
Host=Layer
Kind=SHP
Image=practice.shp
Palette=practice.pal
Anchor=1,1
When.HealthAtMost=50
[LayerSet:B:Flare]
Presets=A,C
Points=-23,4|4,16
[Layer:B:Second]
Kind=SHP
Image=practice.shp
Palette=practice.pal
When.HealthAtMost=25
[Layer:B:Icon]
Kind=SHP
Image=practice.shp
Palette=practice.pal
When.Audience=Allies
Idle.Frames=7
Idle.CycleByRate=4,4,5,7,9,28
"#,
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    let mut slots = Slots::default();
    let mut e = entity(1, 0, 0, 0);
    let layers = cfg.layers(0);
    let icon = layers.iter().position(|l| l.name == "Icon").unwrap();
    for (i, (current, n)) in [(51, 1), (50, 3), (26, 3), (25, 4), (100, 1)]
        .into_iter()
        .enumerate()
    {
        e.health = Some(Gauge {
            current,
            maximum: 100,
        });
        let selected = slots.select(layers, &e, None, i as u64, None, None);
        assert_eq!(selected.poses.iter().flatten().count(), n);
        if i == 4 {
            assert!(matches!(
                selected.poses[icon],
                Some(VisualPose::Idle { elapsed_frames: 6 })
            ));
        }
    }
    let mut p = packet(7, &[e]);
    p.observer = Some(e.identity.known_house().unwrap() + 1);
    slots.observe_cues(Some(&cfg), &p, &[]);
    assert!(slots.select(layers, &e, None, 7, None, None).poses[icon].is_none());
}

#[test]
fn paired_status_icons_use_only_the_observers_visible_members() {
    use crate::session::SessionHost;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_sim::HouseSetup;
    let rules = compile_ini("rules", "[Entity:B]").unwrap();
    let art = "Kind=SHP\nImage=practice.shp\nPalette=practice.pal";
    let text = format!(
        "[Visual:B]\n{art}\n[Layer:B:Friends]\n{art}\nWhen.Audience=Allies\nPairOffset=Marks,-5,-5\n[Layer:B:Private]\n{art}\nWhen.Audience=Owner\nPairOffset=Marks,10,10\n"
    );
    let parse = |s: &str| VisualConfig::compile("v", s, &rules.rules, &rules.symbols);
    let cfg = parse(&text).unwrap();
    for bad in [
        "When.Audience=Other",
        "PairOffset=Marks,2",
        "PairOffset=,2,2",
        "PairOffset=Marks,1025,0",
    ] {
        assert!(
            parse(&text.replace("PairOffset=Marks,10,10", bad)).is_err(),
            "{bad}"
        );
    }
    assert!(parse(&text.replace("When.Audience=Owner", "When.Audience=Enemy")).is_err());
    let map = StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        },
    )])
    .unwrap();
    let host = SessionHost::new(
        map,
        rules,
        [0, 0, 2]
            .into_iter()
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect(),
        vec![],
    )
    .unwrap();
    let e = entity(1, 0, 0, 0);
    let layers = cfg.layers(0);
    let mut slots = Slots::default();
    for (time, (observer, expected)) in [(Some(0), 2), (Some(1), 1), (Some(2), 0), (None, 2)]
        .into_iter()
        .enumerate()
    {
        let mut p = packet(time as u64, &[e]);
        p.observer = observer;
        slots.begin();
        slots.observe_cues(Some(&cfg), &p, &[]);
        let selection = slots.select(layers, &e, Some(&host), time as u64, None, None);
        slots.finish();
        assert_eq!(selection.poses.iter().flatten().count(), expected);
        for (i, layer) in layers.iter().enumerate() {
            if selection.poses[i].is_none() {
                continue;
            }
            let [x, y, z] = selection.origin(layers, i, [0.; 3]);
            let off = if expected == 1 {
                assert_eq!(layer.name, "Friends");
                0.
            } else if layer.name == "Private" {
                10.
            } else {
                -5.
            };
            for value in crate::project(x, y, z) {
                assert!((value - off).abs() < 0.001);
            }
        }
    }
}
