// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    building::Slots,
    runtime_tests::{entity, packet},
};
use crate::visuals::{VisualConfig, VisualPose};
use engine_render_proto::{
    Handle, Layer,
    fx::{Cue, CueKind, Point, Pose},
};
use engine_schema::compile_ini;

const VISUAL: &str = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n\
[Layer:B:Attachment]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n\
[Layer:B:Build]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=6\nIdle.Frames=3\nRole=ReplaceBody\nPlayback=OnceThenHide\nWhen.Event=BlueprintPlaced\n";

fn placement(frame: u64, id: u64, template: u32) -> Cue {
    Cue {
        frame,
        sequence: 0,
        kind: CueKind::BlueprintPlaced {
            entity: Handle(id),
            template,
            pose: Pose {
                position: Point { x: 0, y: 0, z: 0 },
                layer: Layer::Ground,
                surface_id: 0,
            },
        },
    }
}

#[test]
fn factory_handoff_uses_visible_birth_once_and_expires() {
    let compiled = compile_ini("rules", "[Entity:B]\n[Entity:A]\n").unwrap();
    let text = "[Visual:B]\nFactoryExit=256,128,6\nKind=SHP\nImage=b.shp\nPalette=a.pal\n\
    [Layer:B:Door]\nKind=SHP\nImage=d.shp\nPalette=a.pal\nWhen.Unloading=yes\nRole=ReplaceBody\n\
    [Layer:B:Crane]\nKind=SHP\nImage=c.shp\nPalette=a.pal\nIdle.Frames=3\nIdle.Ticks=4\nIdle.TicksByRate=3,4,4,4,5,7\nPlayback=Once\n";
    let compile =
        |text: &str| VisualConfig::compile("visual", text, &compiled.rules, &compiled.symbols);
    for invalid in [
        text.replace("128,6", "128,0"),
        text.replace("FactoryExit=256,128,6", "FactoryExitDepthBias=1"),
        text.replace("FactoryExit=256,128,6", "FactoryDoorTicks=1"),
        text.replace("128,6", "128,6\nFactoryDoorTicks=0"),
        text.replace("128,6", "128,6\nFactoryExitDepthBias=129"),
        text.replace("When.Unloading=yes", "When.Unloading=bad"),
        text.replace("5,7", "5,0"),
        text.replace("FactoryExit=256,128,6", ""),
    ] {
        assert!(compile(&invalid).is_err());
    }
    let config = compile(text).unwrap();
    let id = compiled.symbols.template("B").unwrap().0;
    let a = compiled.symbols.template("A").unwrap().0;
    let producer = entity(1, id, 0, 0);
    let product = entity(2, a, 3 << 32, 1 << 32);
    let mut slots = Slots::default();
    slots.rate = Some(crate::presentation::timing::RATES.len() - 1);
    let cue = Cue {
        frame: 5,
        sequence: 0,
        kind: CueKind::UnitProduced {
            entity: product.handle,
            template: a,
            factory: producer.handle,
            pose: Pose {
                position: Point {
                    x: product.x,
                    y: product.y,
                    z: 0,
                },
                layer: Layer::Ground,
                surface_id: 0,
            },
        },
    };
    let layers = config.layers(id);
    let door = layers
        .iter()
        .position(|layer| layer.name == "Door")
        .unwrap();
    let crane = layers
        .iter()
        .position(|layer| layer.name == "Crane")
        .unwrap();
    for now in [4, 5, 5, 8, 11, 18, 100] {
        let frame = packet(now, &[producer, product]);
        slots.begin();
        slots.observe_cues(Some(&config), &frame, std::slice::from_ref(&cue));
        let selected = slots.select(layers, &producer, None, now, None, None);
        assert_eq!(selected.replacement, (5..11).contains(&now).then_some(door));
        let pose = slots.exit_pose(&product, now);
        assert_eq!(
            pose.map(|unit| unit.x),
            match now {
                5 => Some(1 << 32),
                8 => Some(2 << 32),
                _ => None,
            }
        );
        let Some(VisualPose::Idle { elapsed_frames }) = selected.poses[crane] else {
            panic!()
        };
        assert_eq!(elapsed_frames, ((now - 4) / 7).min(2) * 4);
        slots.finish();
    }
    assert_eq!(product.x, 3 << 32);
}

#[test]
fn blueprint_event_starts_only_its_observed_handle_once() {
    let compiled = compile_ini("rules", "[Entity:A]\n[Entity:B]\n").unwrap();
    let config =
        VisualConfig::compile("visual", VISUAL, &compiled.rules, &compiled.symbols).unwrap();
    let id = compiled.symbols.template("B").unwrap().0;
    let other_template = compiled.symbols.template("A").unwrap().0;
    let first = entity(1, id, 0, 0);
    let second = entity(2, id, 1_i64 << 32, 0);
    let mut slots = Slots::default();
    let frame = packet(5, &[first, second]);
    slots.begin();
    slots.observe(Some(&config), &frame);
    slots.observe_cues(
        Some(&config),
        &frame,
        &[
            placement(5, 1, id),
            placement(5, 2, other_template),
            placement(5, 8, id),
        ],
    );
    let selected = slots.select(config.layers(id), &first, None, 5, None, None);
    let index = selected.replacement.expect("placed entity starts");
    assert_eq!(
        selected.poses[index],
        Some(VisualPose::Idle { elapsed_frames: 0 })
    );
    assert_eq!(
        selected.poses.iter().flatten().count(),
        1,
        "ordinary attachments stay hidden during construction"
    );
    assert_eq!(
        slots
            .select(config.layers(id), &second, None, 5, None, None)
            .replacement,
        None
    );
    slots.finish();
    for n in 6..=8 {
        let frame = packet(n, &[first, second]);
        slots.begin();
        slots.observe(Some(&config), &frame);
        slots.observe_cues(Some(&config), &frame, &[]);
        let selection = slots.select(config.layers(id), &first, None, n, None, None);
        assert_eq!(selection.replacement.is_some(), n < 8);
        slots.finish();
    }
    let repeated = packet(8, &[first, second]);
    slots.begin();
    slots.observe(Some(&config), &repeated);
    slots.observe_cues(Some(&config), &repeated, &[placement(8, 1, id)]);
    assert_eq!(
        slots
            .select(config.layers(id), &first, None, 8, None, None)
            .replacement,
        None
    );
    slots.finish();
    let invisible = packet(9, &[]);
    slots.begin();
    slots.observe(Some(&config), &invisible);
    slots.observe_cues(Some(&config), &invisible, &[]);
    slots.finish();
    let visible = packet(10, &[first]);
    slots.begin();
    slots.observe(Some(&config), &visible);
    slots.observe_cues(Some(&config), &visible, &[]);
    assert_eq!(
        slots
            .select(config.layers(id), &first, None, 10, None, None)
            .replacement,
        None
    );
}

#[test]
fn event_only_clocks_reset_on_observer_rewind_and_mismatched_fog() {
    use engine_render_proto::fog::{FogMode, FogView};

    let compiled = compile_ini("rules", "[Entity:B]\n").unwrap();
    let config =
        VisualConfig::compile("visual", VISUAL, &compiled.rules, &compiled.symbols).unwrap();
    let id = compiled.symbols.template("B").unwrap().0;
    let building = entity(1, id, 0, 0);
    for case in 0..3 {
        let mut slots = Slots::default();
        let mut first = packet(5, &[building]);
        first.observer = Some(1);
        slots.begin();
        slots.observe(Some(&config), &first);
        slots.observe_cues(Some(&config), &first, &[placement(5, 1, id)]);
        assert!(
            slots
                .select(config.layers(id), &building, None, 5, None, None)
                .replacement
                .is_some()
        );
        slots.finish();

        // Repeated snapshots retain a running clock, but never replay the cue.
        slots.begin();
        slots.observe(Some(&config), &first);
        slots.observe_cues(Some(&config), &first, &[placement(5, 1, id)]);
        assert!(
            slots
                .select(config.layers(id), &building, None, 5, None, None)
                .replacement
                .is_some()
        );
        slots.finish();

        let mut next = packet(if case == 1 { 4 } else { 6 }, &[building]);
        next.observer = Some(if case == 0 { 2 } else { 1 });
        if case == 2 {
            next.fog = Some(FogView {
                observer: 2,
                allied_houses: 0,
                mode: FogMode::ShroudAndFog,
                min: [0, 0],
                width: 1,
                height: 1,
                cells: vec![2].into(),
            });
        }
        slots.begin();
        slots.observe(Some(&config), &next);
        slots.observe_cues(Some(&config), &next, &[]);
        assert_eq!(
            slots
                .select(config.layers(id), &building, None, next.frame, None, None)
                .replacement,
            None,
            "case {case}"
        );
        slots.finish();
        if case == 2 {
            next.fog = None;
            slots.begin();
            slots.observe(Some(&config), &next);
            slots.observe_cues(Some(&config), &next, &[placement(next.frame, 1, id)]);
            assert_eq!(
                slots
                    .select(config.layers(id), &building, None, next.frame, None, None)
                    .replacement,
                None,
                "correcting fog on the same snapshot must not replay a cue"
            );
            slots.finish();
        }
    }
}

#[test]
fn blueprint_event_requires_a_single_valid_once_then_hide_trigger() {
    let compiled = compile_ini("rules", "[Entity:A]\n[Entity:B]\n").unwrap();
    for invalid in [
        VISUAL.replace("When.Event=BlueprintPlaced", "When.Event=EntityDestroyed"),
        VISUAL.replace(
            "When.Event=BlueprintPlaced",
            "When.Event=BlueprintPlaced\nWhen.Replaces=A",
        ),
        VISUAL.replace("Playback=OnceThenHide", "Playback=Loop"),
    ] {
        assert!(
            VisualConfig::compile("visual", &invalid, &compiled.rules, &compiled.symbols).is_err()
        );
    }
}

fn placed_building(
    name: &str,
    yard: &str,
    side: u32,
) -> (
    crate::session::SessionHost,
    VisualConfig,
    engine_sim::EntityId,
) {
    use crate::session::SessionHost;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_schema::{RuleSources, compile_layers};
    use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position};

    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let text = crate::visuals::VisualConfig::read(pack.join("visuals.ini")).unwrap();
    let config = VisualConfig::compile("pack", &text, &compiled.rules, &compiled.symbols).unwrap();
    let yard = compiled.symbols.template(yard).unwrap();
    let building = compiled.symbols.template(name).unwrap();
    let ability = compiled.symbols.ability("PlaceBuilding").unwrap();
    let cell = TerrainCell {
        height: 0,
        ramp: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map = StaticMap::from_cells(
        (0..32)
            .flat_map(|y| (0..32).map(move |x| (CellCoord { x, y }, cell)))
            .collect(),
    )
    .unwrap();
    let at = |x: i64, y: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    };
    let setup = vec![
        Command::Spawn {
            template: yard,
            house: HouseId(0),
            position: at(5, 5),
        },
        Command::Spawn {
            template: building,
            house: HouseId(0),
            position: at(0, 0),
        },
    ];
    let mut host =
        SessionHost::new(map, compiled, vec![HouseSetup { side, alliance: 0 }], setup).unwrap();
    host.enable_presentation();
    let blueprint = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(building))
        .unwrap();
    host.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: blueprint,
        ability,
    }])
    .unwrap();
    let cast = host
        .sim()
        .cast_sessions(blueprint)
        .first()
        .expect("placement target")
        .id;
    host.step(&[Command::SelectAbilityTarget {
        house: HouseId(0),
        caster: blueprint,
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 10, y: 5 }),
    }])
    .unwrap();
    (host, config, blueprint)
}

#[test]
fn skirmish_pack_first_load_uses_the_ramp_then_the_unloading_body_and_lights() {
    use engine_sim::{Command, ScopeTarget};
    for (name, yard, side, truck, counter, amount) in [
        ("GAREFN", "GACNST", 0, "CMIN", "ChronoOre", 20),
        ("NAREFN", "NACNST", 1, "HARV", "WarOre", 40),
    ] {
        let (mut host, config, depot) = placed_building(name, yard, side);
        for _ in 0..80 {
            host.step(&[]).unwrap();
        }
        let worker = host
            .sim()
            .entities()
            .find(|&id| host.sim().template(id) == host.symbols().template(truck))
            .unwrap();
        let target = ScopeTarget::Entity(worker);
        let counter = host.symbols().counter(counter).unwrap();
        host.step(&[Command::AddCounter {
            target,
            counter,
            delta: amount,
        }])
        .unwrap();
        let mut slots = Slots::default();
        let mut elapsed = Vec::new();
        for _ in 0..180 {
            host.step(&[]).unwrap();
            let frame = host.snapshot();
            slots.begin();
            slots.index_deliveries(Some(&host), &frame, Some(&config));
            let age = host.sim().route_service_ticks(worker);
            let unloading = age.is_some_and(|t| t >= 10);
            for id in [worker, depot] {
                let actor = frame
                    .entities
                    .iter()
                    .find(|a| a.handle == Handle(id.to_wire()))
                    .unwrap();
                let layers = config.layers(actor.template_id);
                assert!(config.has_stateful_layers(actor.template_id));
                let view = slots.select(layers, actor, Some(&host), frame.frame, None, None);
                if id == worker {
                    assert_eq!(view.replacement.is_some(), unloading);
                    if let Some(age) = age {
                        let shifted = slots.exit_pose(actor, frame.frame).unwrap();
                        assert_eq!(shifted.x, actor.x - ((age.min(10) as i64) << 32) / 10);
                        assert_eq!(shifted.facing, 0);
                    }
                } else {
                    let pose = |name: &str| {
                        view.poses[layers.iter().position(|l| l.name == name).unwrap()]
                    };
                    assert!(pose("Lights").is_some());
                    assert_eq!(pose("Unload").is_some(), unloading);
                    if let Some(VisualPose::Idle { elapsed_frames }) = pose("Unload") {
                        elapsed.push(elapsed_frames);
                    }
                }
            }
            slots.finish();
            if age.is_none() && !elapsed.is_empty() {
                break;
            }
        }
        // The last image remains visible through the settlement tick.
        assert_eq!(elapsed, (0..19).chain([18]).collect::<Vec<_>>());
        assert_eq!(host.sim().counter(target, counter), Some(0));
    }
}

#[test]
fn skirmish_pack_blueprint_placement_starts_its_buildup() {
    let (host, config, blueprint) = placed_building("GAPOWR", "GACNST", 0);
    let building = host.sim().template(blueprint).unwrap();
    let frame = host.snapshot();
    assert!(frame.transient_fx.cues.iter().any(|cue| matches!(cue.kind, CueKind::BlueprintPlaced { entity, template, .. } if entity == Handle(blueprint.to_wire()) && template == building.0)));
    let entity = frame
        .entities
        .iter()
        .find(|entry| entry.handle == Handle(blueprint.to_wire()))
        .unwrap();
    let mut slots = Slots::default();
    slots.begin();
    slots.observe(Some(&config), &frame);
    slots.observe_cues(Some(&config), &frame, &frame.transient_fx.cues);
    assert!(
        slots
            .select(
                config.layers(building.0),
                entity,
                None,
                frame.frame,
                None,
                None
            )
            .replacement
            .is_some()
    );
}

#[test]
fn skirmish_pack_factory_door_leads_the_exit_and_closes_after_clearance() {
    use engine_sim::{Command, HouseId, ScopeTarget};
    for (building, yard, side, train) in [
        ("GAWEAP", "GACNST", 0, "TrainGTNK"),
        ("NAWEAP", "NACNST", 5, "TrainHTNK"),
    ] {
        let (mut host, config, factory) = placed_building(building, yard, side);
        let house = HouseId(0);
        let credit = |name: &str| Command::AddCounter {
            target: ScopeTarget::House(house),
            counter: host.symbols().counter(name).unwrap(),
            delta: 10000,
        };
        host.step(&[credit("Money"), credit("PowerSupply")])
            .unwrap();
        host.step(&[Command::RequestAbility {
            house,
            caster: factory,
            ability: host.symbols().ability(train).unwrap(),
        }])
        .unwrap();
        let mut slots = Slots::default();
        let mut ticks = Vec::new();
        let mut born = None;
        for _ in 0..1200 {
            host.step(&[]).unwrap();
            let frame = host.snapshot();
            let producer = frame
                .entities
                .iter()
                .find(|x| x.template_id == host.symbols().template(building).unwrap().0)
                .unwrap();
            slots.begin();
            slots.observe_cues(Some(&config), &frame, &frame.transient_fx.cues);
            slots.index_deliveries(Some(&host), &frame, Some(&config));
            for cue in &frame.transient_fx.cues {
                if let CueKind::UnitProduced { factory, .. } = cue.kind
                    && factory == producer.handle
                {
                    born = Some(frame.frame);
                }
            }
            let selection = slots.select(
                config.layers(producer.template_id),
                producer,
                Some(&host),
                frame.frame,
                None,
                None,
            );
            if selection.replacement.is_some() {
                ticks.push(frame.frame);
            }
            slots.finish();
            if born.is_some_and(|b| frame.frame > b + 80) {
                break;
            }
        }
        let b = born.unwrap();
        assert_eq!(
            ticks,
            (b - 39..b + 39 + 39).collect::<Vec<_>>(),
            "{building}"
        );
    }
}

#[test]
#[ignore = "requires the installed retail art and a GPU adapter"]
fn retail_barracks_exits_preserve_infantry_visibility() {
    use crate::{
        Camera,
        app::retail,
        geometry::{self, CacheStats, StaticGeometry},
        sprite,
        terrain::TerrainIndex,
    };
    use engine_render_proto::{TerrainPacket, terrain_art::TerrainArt};
    use engine_sim::{Command, HouseId, ScopeTarget};
    let root = std::path::PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let source = retail::open_visual_sources(&root).unwrap();
    let terrain = TerrainPacket::default();
    let art = TerrainArt::default();
    let index = TerrainIndex::with_art(&terrain, &art).unwrap();
    let cached = StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap();
    let camera = Camera {
        center: crate::project(11.5, 7., 0.),
        zoom: 1.,
        size: [160.; 2],
    };
    for (building, yard, side, train) in [
        ("GAPILE", "GACNST", 0, "TrainGI"),
        ("NAHAND", "NACNST", 5, "TrainE2"),
    ] {
        let (mut host, config, factory) = placed_building(building, yard, side);
        let mut visuals = super::SceneVisuals::load(config, &source, host.map().bounds()).unwrap();
        let house = HouseId(0);
        let credit = |name: &str| Command::AddCounter {
            target: ScopeTarget::House(house),
            counter: host.symbols().counter(name).unwrap(),
            delta: 10000,
        };
        host.step(&[credit("Money"), credit("PowerSupply")])
            .unwrap();
        host.step(&[Command::RequestAbility {
            house,
            caster: factory,
            ability: host.symbols().ability(train).unwrap(),
        }])
        .unwrap();
        let mut age = 0;
        for _ in 0..700 {
            host.step(&[]).unwrap();
            let mut frame = host.snapshot();
            let Some(child) = frame
                .entities
                .iter()
                .find(|e| {
                    e.template_id
                        == host
                            .symbols()
                            .template(if side == 0 { "GI" } else { "E2" })
                            .unwrap()
                            .0
                })
                .map(|e| e.handle)
            else {
                continue;
            };
            frame
                .entities
                .retain(|e| e.handle == child || e.handle == Handle(factory.to_wire()));
            visuals
                .update_with_terrain(
                    &frame,
                    &frame.transient_fx.cues,
                    &[],
                    Some(&index),
                    Some(&host),
                )
                .unwrap();
            let scene = &visuals.sprites;
            let mut alone = scene.clone();
            alone
                .instances
                .retain(|i| i.entity == child && !i.frame.darken());
            let body = alone.instances.iter().find(|i| i.primary).unwrap();
            let point = camera.screen(crate::project(
                body.position[0],
                body.position[1],
                body.position[2],
            ));
            let mut total = 0;
            let mut visible = 0;
            for (i, rgba) in body.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
                if rgba[3] == 0 {
                    continue;
                }
                total += 1;
                let x = point[0]
                    + body.frame.offset_x as f32
                    + (i % body.frame.width as usize) as f32
                    + 0.5;
                let y = point[1]
                    + body.frame.offset_y as f32
                    + (i / body.frame.width as usize) as f32
                    + 0.5;
                visible += usize::from(sprite::pick(&camera, &index, scene, [x, y]) == Some(child));
            }
            assert!(
                total > 0 && visible == total,
                "{building} age={age} visible {visible}/{total}"
            );
            if age == 0 {
                // A separate infantryman behind the producer still fails depth.
                let mut behind = scene.clone();
                for part in behind.instances.iter_mut().filter(|i| i.entity == child) {
                    part.depth_offset = 0.;
                    part.position = [9.5, 4.5, 0.];
                }
                let center = camera.screen(crate::project(9.5, 4.5, 0.));
                let rear_hidden =
                    body.frame
                        .rgba()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .enumerate()
                        .any(|(i, p)| {
                            let x = center[0]
                                + body.frame.offset_x as f32
                                + (i % body.frame.width as usize) as f32
                                + 0.5;
                            let y = center[1]
                                + body.frame.offset_y as f32
                                + (i / body.frame.width as usize) as f32
                                + 0.5;
                            p[3] > 0
                                && sprite::pick(&camera, &index, &behind, [x, y])
                                    == Some(Handle(factory.to_wire()))
                        });
                assert!(rear_hidden, "{building} did not occlude rear pixels");
                let render = |sprites: &sprite::SpriteScene| {
                    let selection = std::collections::BTreeSet::new();
                    let geom = geometry::build_with_sprites(
                        &camera,
                        &index,
                        &cached,
                        (
                            &engine_render_proto::RenderFramePacket::default(),
                            &[],
                            sprites,
                        ),
                        &selection,
                        None,
                        &[],
                    );
                    pollster::block_on(crate::gpu::render_offscreen(&camera, &cached, &geom))
                        .unwrap()
                };
                let expected = render(&alone);
                let actual = render(scene);
                let hidden = expected
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(actual.as_chunks::<4>().0)
                    .filter(|(a, b)| a[..3] != [0, 0, 0] && a != b)
                    .count();
                assert_eq!(hidden, 0, "{building} at door");
            }
            age += 1;
            if age == 12 {
                break;
            }
        }
        assert_eq!(age, 12);
    }
}
