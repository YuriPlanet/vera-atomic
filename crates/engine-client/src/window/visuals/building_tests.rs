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
fn replacement_animation_requires_a_consecutive_unambiguous_observation() {
    let c = compile_ini("rules", "[Entity:A]\n[Entity:B]\n").unwrap();
    let text = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n\
[Layer:B:Build]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=6\nIdle.Frames=4\nRole=ReplaceBody\nPlayback=OnceThenHide\nWhen.Replaces=A\n";
    let config = VisualConfig::compile("visuals", text, &c.rules, &c.symbols).unwrap();
    let old = c.symbols.template("A").unwrap().0;
    let target = c.symbols.template("B").unwrap().0;
    let source = entity(1, old, 0, 0);
    let preplaced = entity(2, target, 4 << 32, 0);
    let transformed = entity((1_u64 << 32) | 1, target, 0, 0);
    let mut slots = Slots::default();
    slots.begin();
    slots.observe(Some(&config), &packet(1, &[source, preplaced]));
    assert_eq!(
        slots
            .select(config.layers(target), &preplaced, None, 1, None, None)
            .replacement,
        None
    );
    slots.finish();
    slots.begin();
    slots.observe(Some(&config), &packet(2, &[transformed, preplaced]));
    let first = slots.select(config.layers(target), &transformed, None, 2, None, None);
    assert_eq!(
        first.poses[first.replacement.unwrap()],
        Some(VisualPose::Idle { elapsed_frames: 0 })
    );
    slots.finish();
    slots.begin();
    slots.observe(Some(&config), &packet(3, &[transformed, preplaced]));
    let middle = slots.select(config.layers(target), &transformed, None, 3, None, None);
    assert_eq!(
        middle.poses[middle.replacement.unwrap()],
        Some(VisualPose::Idle { elapsed_frames: 1 })
    );
    slots.finish();
    let mut reloaded = Slots::compatible(&slots, Some(&config), Some(&config));
    reloaded.begin();
    reloaded.observe(Some(&config), &packet(3, &[transformed, preplaced]));
    let same_frame = reloaded.select(config.layers(target), &transformed, None, 3, None, None);
    assert_eq!(
        same_frame.poses[same_frame.replacement.unwrap()],
        Some(VisualPose::Idle { elapsed_frames: 1 })
    );
    reloaded.finish();
    let changed = VisualConfig::compile(
        "visuals",
        &text.replace("Idle.Frames=4", "Idle.Frames=3"),
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    let mut modified = Slots::compatible(&slots, Some(&config), Some(&changed));
    modified.begin();
    modified.observe(Some(&changed), &packet(3, &[transformed, preplaced]));
    assert_eq!(
        modified
            .select(changed.layers(target), &transformed, None, 3, None, None)
            .replacement,
        None
    );
    modified.finish();
    for n in 4..=6 {
        reloaded.begin();
        reloaded.observe(Some(&config), &packet(n, &[transformed, preplaced]));
        let selection = reloaded.select(config.layers(target), &transformed, None, n, None, None);
        if n == 6 {
            assert_eq!(selection.replacement, None);
        }
        reloaded.finish();
    }
    assert_eq!(
        reloaded.clock_count(),
        0,
        "completed one-shot clock is released"
    );
    reloaded.begin();
    reloaded.observe(Some(&config), &packet(6, &[transformed, preplaced]));
    assert_eq!(
        reloaded
            .select(config.layers(target), &transformed, None, 6, None, None)
            .replacement,
        None,
        "reobserving the completed frame cannot restart the one-shot"
    );
    reloaded.finish();
    reloaded.begin();
    reloaded.observe(Some(&config), &packet(7, &[preplaced]));
    reloaded.finish();
    reloaded.begin();
    reloaded.observe(Some(&config), &packet(8, &[transformed, preplaced]));
    assert_eq!(
        reloaded
            .select(config.layers(target), &transformed, None, 8, None, None)
            .replacement,
        None
    );
    reloaded.finish();
    let unrelated = entity(3, target, 8 << 32, 0);
    reloaded.begin();
    reloaded.observe(
        Some(&config),
        &packet(9, &[transformed, preplaced, unrelated]),
    );
    assert_eq!(
        reloaded
            .select(config.layers(target), &unrelated, None, 9, None, None)
            .replacement,
        None
    );
}
#[test]
fn replacement_rebind_tracks_sources_added_by_reload() {
    let c = compile_ini("rules", "[Entity:A]\n[Entity:B]\n[Entity:C]\n").unwrap();
    let text = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n\
[Layer:B:Build]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nRole=ReplaceBody\nPlayback=OnceThenHide\nWhen.Replaces=A\n";
    let old = VisualConfig::compile("v", text, &c.rules, &c.symbols).unwrap();
    let new = VisualConfig::compile(
        "v",
        &text.replace("When.Replaces=A", "When.Replaces=C"),
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    let source = entity(1, c.symbols.template("C").unwrap().0, 0, 0);
    let target_id = c.symbols.template("B").unwrap().0;
    let target = entity(2, target_id, 0, 0);
    let mut initial = Slots::default();
    initial.observe(Some(&old), &packet(1, &[]));
    let mut reloaded = Slots::compatible(&initial, Some(&old), Some(&new));
    reloaded.begin();
    reloaded.observe(Some(&new), &packet(2, &[source]));
    reloaded.finish();
    reloaded.begin();
    reloaded.observe(Some(&new), &packet(3, &[target]));
    assert!(
        reloaded
            .select(new.layers(target_id), &target, None, 3, None, None)
            .replacement
            .is_some()
    );
}

#[test]
fn replacement_pairing_is_unique_per_handle_and_checks_view_and_surface() {
    let c = compile_ini("rules", "[Entity:A]\n[Entity:B]\n").unwrap();
    let text = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n\
[Layer:B:Low]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nRole=ReplaceBody\nPlayback=OnceThenHide\nWhen.Replaces=A\n\
[Layer:B:High]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nRole=ReplaceBody\nPlayback=OnceThenHide\nWhen.Replaces=A\nPriority=2\n";
    let config = VisualConfig::compile("v", text, &c.rules, &c.symbols).unwrap();
    let source_id = c.symbols.template("A").unwrap().0;
    let target_id = c.symbols.template("B").unwrap().0;
    let high = config
        .layers(target_id)
        .iter()
        .position(|layer| layer.name == "High")
        .expect("high-priority replacement layer");
    let source = entity(1, source_id, 0, 0);
    let still_present = entity(2, source_id, 0, 0);
    let target = entity(3, target_id, 0, 0);
    let select = |before: &[engine_render_proto::Entity],
                  after: &[engine_render_proto::Entity],
                  observer: Option<u32>,
                  next_observer: Option<u32>,
                  next_frame: u64| {
        let mut slots = Slots::default();
        let mut old = packet(1, before);
        old.observer = observer;
        let mut new = packet(next_frame, after);
        new.observer = next_observer;
        slots.begin();
        slots.observe(Some(&config), &old);
        slots.finish();
        slots.begin();
        slots.observe(Some(&config), &new);
        slots
            .select(
                config.layers(target_id),
                &target,
                None,
                next_frame,
                None,
                None,
            )
            .replacement
    };
    assert_eq!(
        select(
            &[source, still_present],
            &[still_present, target],
            Some(0),
            Some(0),
            2
        ),
        Some(high),
        "two layers on one target preserve priority"
    );
    assert_eq!(
        select(&[source, still_present], &[target], Some(0), Some(0), 2),
        None,
        "two missing sources are ambiguous"
    );
    assert_eq!(
        select(
            &[source],
            &[target, entity(4, target_id, 0, 0)],
            Some(0),
            Some(0),
            2
        ),
        None,
        "two new targets are ambiguous"
    );
    assert_eq!(select(&[source], &[target], Some(0), Some(1), 2), None);
    assert_eq!(select(&[source], &[target], Some(0), Some(0), 3), None);
    let mut other_surface = source;
    other_surface.surface_id = 1;
    assert_eq!(
        select(&[other_surface], &[target], Some(0), Some(0), 2),
        None
    );
    let mut other_house = source;
    other_house.house = 1;
    assert_eq!(select(&[other_house], &[target], Some(0), Some(0), 2), None);
    let mut active = Slots::default();
    let mut first = packet(1, &[source]);
    first.observer = Some(0);
    let mut second = packet(2, &[target]);
    second.observer = Some(0);
    active.begin();
    active.observe(Some(&config), &first);
    active.finish();
    active.begin();
    active.observe(Some(&config), &second);
    assert_eq!(
        active
            .select(config.layers(target_id), &target, None, 2, None, None)
            .replacement,
        Some(high)
    );
    active.finish();
    let mut changed_view = active.clone();
    let mut other = packet(3, &[target]);
    other.observer = Some(1);
    changed_view.begin();
    changed_view.observe(Some(&config), &other);
    assert_eq!(
        changed_view
            .select(config.layers(target_id), &target, None, 3, None, None)
            .replacement,
        None
    );
    let mut malformed = packet(3, &[target]);
    malformed.observer = Some(0);
    malformed.fog = Some(engine_render_proto::fog::FogView {
        observer: 1,
        allied_houses: 1,
        mode: engine_render_proto::fog::FogMode::ShroudAndFog,
        min: [0, 0],
        width: 1,
        height: 1,
        cells: vec![2].into(),
    });
    active.begin();
    active.observe(Some(&config), &malformed);
    assert_eq!(
        active
            .select(config.layers(target_id), &target, None, 3, None, None)
            .replacement,
        None
    );
    assert!(
        VisualConfig::compile(
            "v",
            &text.replace("When.Replaces=A", "When.Replaces=Missing"),
            &c.rules,
            &c.symbols
        )
        .unwrap_err()
        .to_string()
        .contains("unknown When.Replaces template")
    );
    assert!(
        VisualConfig::compile(
            "v",
            &text.replace("When.Replaces=A\n", ""),
            &c.rules,
            &c.symbols
        )
        .is_err()
    );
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
