// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise the same observation, status and command overlay paths as a window redraw.
use super::*;
use crate::{
    geometry::{CacheStats, StaticGeometry},
    session::SessionHost,
    window::{controls::append_rally_points, sidebar::LOCAL_HOUSE},
};
use engine_map::{StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::{
    TerrainPacket,
    fog::{FogCell, FogMode, FogView},
};
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position};
use runtime_tests::Practice;
use std::sync::Arc;

const RULES: &str = r"
[Counter:Load]
Scope=Entity
Min=0
Max=10
Initial=4
[Tag:Rank]
[Entity:Depot]
Abilities=Make
[Entity:Cart]
Locomotor=Drive
Tags=Rank
Counters=Load
Vitality.MaxHP=80
[Locomotor:Drive]
Mode=Ground
SpeedPerTick=0.0625
[QueueManager:Production]
Capacity=1
ExitOffsets=Offset(1,0)
RallyOffset=Offset(3,0)
[Ability:Make]
TriggerMode=Active
QueueManager=Production
ChargeTime=1
ProduceEntity=Cart
EjectEffect=Eff_MoveTo(Child,RallyPoint)
";
const VISUAL: &str = r"
[Badge:Stripe]
When.Tag=Rank
Image=practice.shp
Palette=practice.pal
Frame=1
Offset=18,0
[Pips:Cart]
Counter=Load
Image=practice.shp
Palette=practice.pal
Slots=5
Columns=3
EmptyFrame=2
FullFrames=3
Offset=-12,12
Spacing=12,12
[RallyLine]
Color=#00FF00
DashLength=5
GapLength=3
";

mod feedback;
mod seat;

fn fixture() -> (SessionHost, SceneVisuals, Camera) {
    fixture_with(RULES, VISUAL)
}

fn fixture_with(rules: &str, visual: &str) -> (SessionHost, SceneVisuals, Camera) {
    let rules = compile_ini("r", rules).unwrap();
    let config = VisualConfig::compile("v", visual, &rules.rules, &rules.symbols).unwrap();
    let scene = SceneVisuals::load(config, &Practice, None).unwrap();
    let map = StaticMap::from_cells(
        (0..8)
            .flat_map(|y| {
                (0..8).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            height: 0,
                            ramp: 0,
                            edges: 15,
                            land_type: 0,
                            blocked: false,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let pos = |x: i64| SimFixed::from_bits((x << 32) + (1 << 31));
    let spawn = |name, x, y, house| Command::Spawn {
        template: rules.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: pos(x),
            y: pos(y),
        },
    };
    let commands = vec![
        spawn("Depot", 2, 2, 0),
        spawn("Cart", 3, 3, 0),
        spawn("Depot", 1, 1, 1),
    ];
    let host = SessionHost::new(
        map,
        rules,
        (0..2)
            .map(|i| HouseSetup {
                side: 0,
                alliance: i,
            })
            .collect(),
        commands,
    )
    .unwrap();
    let camera = Camera {
        center: crate::project_cell(3, 3, 0),
        zoom: 1.,
        size: [384., 224.],
    };
    (host, scene, camera)
}
fn id(host: &SessionHost, name: &str, owner: u32) -> EntityId {
    host.sim()
        .entities()
        .find(|&id| {
            host.sim().template(id) == host.symbols().template(name)
                && host.sim().owner(id) == Some(HouseId(owner))
        })
        .unwrap()
}
fn hide(frame: &mut RenderFramePacket, x: usize, y: usize) {
    let mut cells = vec![FogCell::Visible as u8; 64];
    cells[x + 8 * y] = FogCell::Fog as u8;
    frame.fog = Some(FogView {
        observer: 0,
        allied_houses: 1,
        mode: FogMode::ShroudAndFog,
        min: [0; 2],
        width: 8,
        height: 8,
        cells: cells.into(),
    });
}
#[test]
fn factory_line_retargets_and_clears_immediately() {
    let (mut host, scene, camera) = fixture();
    let terrain = TerrainIndex::new(host.terrain());
    let factory = id(&host, "Depot", 0);
    let selected = |id: EntityId| BTreeSet::from([Handle(id.to_wire())]);
    let draw = |host: &SessionHost, frame: &RenderFramePacket, selection: &BTreeSet<Handle>| {
        let mut geo = Geometry::empty(&scene.sprites);
        append_rally_points(
            &mut geo,
            &camera,
            host,
            &terrain,
            selection,
            frame,
            scene.config(),
        );
        geo.vertices
    };
    let frame = host.snapshot_for(LOCAL_HOUSE, None);
    let selection = selected(factory);
    let original = draw(&host, &frame, &selection);
    assert!(original.len() > 24);
    assert!(draw(&host, &frame, &BTreeSet::new()).is_empty());
    assert!(draw(&host, &frame, &selected(id(&host, "Depot", 1))).is_empty());
    for (x, y) in [(2, 6), (5, 4)] {
        host.step(&[Command::SetRallyPoint {
            house: LOCAL_HOUSE,
            factories: vec![factory],
            target: CellCoord { x, y },
        }])
        .unwrap();
        let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
        let vertices = draw(&host, &frame, &selection);
        let p = crate::project_cell(x, y, 0);
        assert_eq!(vertices[0].position, [p[0] - 1., p[1] - 12.]);
        assert_ne!(vertices[0].position, original[0].position);
        hide(&mut frame, x as usize, y as usize);
        assert!(draw(&host, &frame, &selection).is_empty());
    }
    host.step(&[Command::Despawn { entity: factory }]).unwrap();
    assert!(draw(&host, &frame, &selection).is_empty());
}

#[test]
fn badge_and_meter_follow_selection_fog_and_cloak() {
    let (host, scene, camera) = fixture();
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    let selected = BTreeSet::from([Handle(id(&host, "Cart", 0).to_wire())]);
    let draw =
        |frame: &RenderFramePacket, selection: &BTreeSet<Handle>, hidden: &BTreeSet<Handle>| {
            let mut geometry = Geometry::empty(&scene.sprites);
            append_meters_excluding(
                &mut geometry,
                &camera,
                frame,
                &scene.sprites,
                (hidden, Some((&scene, &host))),
                &[],
                (selection, None, None),
            );
            geometry.textures
        };
    let empty = BTreeSet::new();
    assert_eq!(draw(&frame, &empty, &empty).len(), 1);
    let art = draw(&frame, &selected, &empty);
    assert_eq!(art.len(), 6);
    let p = scene
        .config()
        .unwrap()
        .insignia
        .pips
        .values()
        .next()
        .unwrap();
    for (index, count) in [(2, 3), (3, 2)] {
        let texture = scene.overlay_frame(&p.art, index).unwrap();
        assert_eq!(
            art.iter()
                .filter(|t| Arc::ptr_eq(texture, &t.frame))
                .count(),
            count
        );
    }
    assert!(draw(&frame, &selected, &selected).is_empty());
    hide(&mut frame, 3, 3);
    assert!(draw(&frame, &selected, &empty).is_empty());
}

#[test]
fn pip_rows_require_current_hover_visibility_and_permission() {
    let authored = r"
[VisualPreset:Loads]
Host=Pips
Counter=Load
Image=practice.shp
Palette=practice.pal
Slots=3
EmptyFrame=2
FullFrames=3
Offset=-4,10
Spacing=4,5
ShowOnHover=yes
IncludeAllies=yes
[Pips:Cart]
@Preset=Loads
[HealthBar:Cart]
Templates=Cart
Image=practice.shp
Palette=practice.pal
Offset=-15,-54
Spacing=2,0

GreenFrame=1
YellowFrame=4
RedFrame=0
";
    let (mut host, scene, camera) = fixture_with(RULES, authored);
    let handle = Handle(id(&host, "Cart", 0).to_wire());
    let other = host.symbols().template("Cart").unwrap();
    let binding = &scene.config().unwrap().insignia.pips[&other.0];
    assert!(binding.show_on_hover && binding.include_allies);
    let draw = |host: &SessionHost, frame: &RenderFramePacket, member| {
        let mut geo = Geometry::empty(&scene.sprites);
        append_meters_excluding(
            &mut geo,
            &camera,
            frame,
            &scene.sprites,
            (scene.hidden_entities(), Some((&scene, host))),
            &[],
            (&BTreeSet::new(), Some(member), None),
        );
        geo.textures
            .into_iter()
            .filter(|t| {
                [2, 3].into_iter().any(|idx| {
                    Arc::ptr_eq(&t.frame, scene.overlay_frame(&binding.art, idx).unwrap())
                })
            })
            .count()
    };
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    assert_eq!(draw(&host, &frame, handle), 3);
    frame.observer = Some(1);
    assert_eq!(draw(&host, &frame, handle), 0);
    frame.observer = Some(0);
    hide(&mut frame, 3, 3);
    assert_eq!(draw(&host, &frame, handle), 0);
    let pos = SimFixed::from_bits((4 << 32) + (1 << 31));
    host.step(&[Command::Spawn {
        house: HouseId(1),
        template: other,
        position: Position { x: pos, y: pos },
    }])
    .unwrap();
    let guest = Handle(id(&host, "Cart", 1).to_wire());
    assert_eq!(draw(&host, &host.snapshot_for(LOCAL_HOUSE, None), guest), 0);
    for (alliance, want) in [(0, 3), (1, 0)] {
        host.step(&[Command::SetAlliance {
            house: HouseId(1),
            alliance,
        }])
        .unwrap();
        assert_eq!(
            draw(&host, &host.snapshot_for(LOCAL_HOUSE, None), guest),
            want
        );
    }
    let rules = compile_ini("r", RULES).unwrap();
    for key in ["IncludeAllies", "ShowOnHover"] {
        let invalid = authored.replace(&format!("{key}=yes"), &format!("{key}=sometimes"));
        assert!(VisualConfig::compile("v", &invalid, &rules.rules, &rules.symbols).is_err());
    }
}

#[test]
fn invalid_badges_and_cargo_are_diagnosed() {
    let c = compile_ini("r", RULES).unwrap();
    for (a, b) in [
        ("Tag=Rank", "Tag=Missing"),
        ("Counter=Load", "Counter=Missing"),
        ("Columns=3", "Columns=6"),
        ("FullFrames=3", "FullFrames=3,5"),
        ("Slots=5", "Slots=65"),
        ("12,12", "0,12\nExtra=0"),
    ] {
        assert!(
            VisualConfig::compile("v", &VISUAL.replace(a, b), &c.rules, &c.symbols).is_err(),
            "{b}"
        );
    }
}

#[test]
#[ignore = "requires a GPU adapter"]
fn gpu_tactical_synthetic_pixels_and_rally_clip() {
    let (host, scene, camera) = fixture();
    let frame = host.snapshot_for(LOCAL_HOUSE, None);
    let selected = frame.entities.iter().map(|e| e.handle).collect();
    let mut geometry = Geometry::empty(&scene.sprites);
    append_meters_excluding(
        &mut geometry,
        &camera,
        &frame,
        &scene.sprites,
        (&BTreeSet::new(), Some((&scene, &host))),
        &[],
        (&selected, None, None),
    );
    append_rally_points(
        &mut geometry,
        &camera,
        &host,
        &TerrainIndex::new(host.terrain()),
        &selected,
        &frame,
        scene.config(),
    );
    geometry.set_world_clip([0., 0., 248., 224.]);
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let pixels =
        pollster::block_on(crate::gpu::render_offscreen(&camera, &terrain, &geometry)).unwrap();
    let rgb = |x: usize, y: usize| &pixels[(y * 384 + x) * 4..(y * 384 + x) * 4 + 3];
    for item in &geometry.textures {
        let [x, y] = camera.screen([item.rect[0], item.rect[1]]);
        assert_eq!(
            rgb(x as usize + 5, y as usize + 5),
            &item.frame.rgba()[(5 * 11 + 5) * 4..(5 * 11 + 5) * 4 + 3]
        );
    }
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[1] > 200 && p[0] < 8 && p[2] < 8)
    );
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .all(|(i, p)| i % 384 < 248 || p[..3] == [0, 0, 0])
    );
}

#[test]
#[ignore = "requires a GPU adapter and installed retail assets"]
fn retail_tactical_cursor_and_status_sheet() {
    use engine_schema::{RuleSources, compile_layers};
    let root = std::env::var_os("VERA_ASSET_ROOT").unwrap();
    let source = crate::app::retail::open_visual_sources(std::path::Path::new(&root)).unwrap();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&path.join("rules.ini")).unwrap();
    let rules = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let config = VisualConfig::compile_for_theater(
        "visuals.ini",
        &crate::visuals::VisualConfig::read(path.join("visuals.ini")).unwrap(),
        &rules.rules,
        &rules.symbols,
        Some("URBAN"),
    )
    .unwrap();
    let keys = config.cursors.clips.keys().copied().collect::<Vec<_>>();
    let mut scene = SceneVisuals::load(config, &source, None).unwrap();
    let height = (keys.len().div_ceil(6) + 1) as f32 * 96.;
    let half = height * 0.5;
    let camera = Camera {
        center: [0.; 2],
        size: [768., height],
        zoom: 1.,
    };
    let sprites = SpriteScene::default();
    let mut geo = Geometry::empty(&sprites);
    let now = std::time::Instant::now();
    geo.set_world_clip([0., 0., 768., height]);
    // The retail empty Pip is black. Check against a non-black backdrop.
    geo.append_overlay(
        &[
            [-384., -half],
            [384., -half],
            [-384., half],
            [-384., half],
            [384., -half],
            [384., half],
        ]
        .map(|position| crate::geometry::Vertex {
            position,
            color: [0.06, 0.08, 0.10, 1.],
            depth: 0.,
        }),
    );
    for (i, state) in keys.into_iter().enumerate() {
        let clip = &scene.config().unwrap().cursors.clips[&state];
        let image = scene.overlay_frame(&clip.art, clip.start).unwrap();
        let [w, h] = [image.width, image.height];
        let [dx, dy] = clip.hotspot([w, h]).unwrap();
        let point = [
            (i % 6) as f32 * 128. + 64. - (w / 2) as f32 + dx,
            (i / 6) as f32 * 96. + 48. - (h / 2) as f32 + dy,
        ];
        assert!(scene.append_pointer(&mut geo, &camera, point, Some(state), 1., now));
    }
    let config = scene.config().unwrap();
    let layout = &config.insignia;
    let p = layout.pips.values().next().unwrap();
    for (i, (art, index)) in layout
        .badges
        .iter()
        .map(|b| (&b.art, b.frame))
        .chain([(&p.art, 0), (&p.art, 2), (&p.art, 5)])
        .enumerate()
    {
        let frame = scene.overlay_frame(art, index).unwrap().clone();
        let x = -60. + i as f32 * 80.;
        let y = half - 48.;
        let (w, h) = (frame.width as f32, frame.height as f32);
        geo.append_texture(crate::geometry::OverlayTexture {
            frame,
            rect: [x - w, y - h, x + w, y + h],
            uv: [0., 0., 1., 1.],
        });
    }
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let pixels = pollster::block_on(crate::gpu::render_offscreen(&camera, &terrain, &geo)).unwrap();
    for texture in &geo.textures {
        let [l, t, r, b] = texture.rect;
        let [x, y] = camera.screen([l, t]);
        let [end, bottom] = camera.screen([r, b]);
        assert!(x >= 0. && y >= 0. && end <= 768. && bottom <= height);
        assert!(
            (y as usize..bottom as usize).any(|row| (x as usize..end as usize).any(|col| {
                let start = (row * 768 + col) * 4;
                pixels[start..start + 3] != pixels[..3]
            })),
            "empty overlay at {x},{y}"
        );
    }
    if let Some(path) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        let file = std::fs::File::create(std::path::Path::new(&path).join("tactical-feedback.png"))
            .unwrap();
        let mut encoder = png::Encoder::new(file, 768, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
}
