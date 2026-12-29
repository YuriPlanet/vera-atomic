// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Reproducible skirmish-pack views on The Alamo with controlled observer masks.
use super::*;
use crate::{
    app::cncnet,
    window::visuals::{SceneLighting, capture},
};
use engine_assets::ArchiveSource;
use engine_render_proto::{Entity, fog::FogCell};
mod air_death;
mod beams;
mod bridge_retail;
mod bridge_shadow;
mod depot;
mod factory;
mod fields;
mod impacts;
mod lab_airstrike;
mod lasher;
mod motion;
mod mounts;
mod rearm;
mod selection;
mod sensors;
mod showcase;
mod strategic;
mod strike;
mod surfaces;
mod tools;

fn actor(w: &World, id: EntityId) -> Entity {
    *w.frame
        .entities
        .iter()
        .find(|e| e.handle == Handle(id.to_wire()))
        .expect("observer has a real actor")
}

fn layer<'a>(
    w: &'a mut World,
    e: Entity,
    name: &str,
    age: u64,
) -> Option<&'a sprite::SpriteInstance> {
    use crate::visuals::VisualPose;
    let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
    let index = cfg
        .layers(e.template_id)
        .iter()
        .position(|l| l.name == name)
        .unwrap();
    let pose = if cfg.layers(e.template_id)[index].state.sync_body {
        VisualPose::Frame {
            index: age.try_into().unwrap(),
        }
    } else {
        VisualPose::Idle {
            elapsed_frames: age,
        }
    };
    let expected = assets.resolve_layer(cfg, &e, index, pose).unwrap().frame;
    let mut drawn = w
        .visuals
        .sprites
        .instances
        .iter()
        .filter(|s| s.entity == e.handle && std::sync::Arc::ptr_eq(&s.frame, &expected));
    let sprite = drawn.next()?;
    assert!(
        drawn.next().is_none(),
        "duplicate {name} at {}",
        w.frame.frame
    );
    Some(sprite)
}

impl World {
    fn add_display(
        &mut self,
        name: &str,
        local: [f32; 3],
        facing: u16,
        layer: engine_render_proto::Layer,
    ) -> usize {
        let id = self.host.symbols().template(name).unwrap().0;
        let i = self.frame.entities.len();
        let x = self.anchor.x as f32 + local[0];
        let y = self.anchor.y as f32 + local[1];
        let z = self.index.ground_height([x, y]).unwrap() + local[2];
        let raw = |a: f32| (a as f64 * crate::Q32) as i64;
        self.frame.entities.push(engine_render_proto::Entity {
            handle: Handle(u64::MAX - i as u64),
            x: raw(x),
            y: raw(y),
            z: raw(z),
            layer,
            surface_id: 0,
            facing,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: id,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: Some(0),
        });
        i
    }
}

struct World {
    gpu: crate::gpu::TestRenderer,
    host: SessionHost,
    frame: RenderFramePacket,
    yard: Handle,
    anchor: CellCoord,
    visuals: SceneVisuals,
    index: TerrainIndex,
    terrain: StaticGeometry,
    lighting: SceneLighting,
    camera: Camera,
    vxl_fxaa: bool,
}

impl World {
    fn alamo() -> Self {
        Self::match_view(
            "[Settings]\nSide=8\nBases=Yes\nUnitCount=0\n",
            "SMCV",
            "SMCV_Deploy",
            "NACNST",
        )
    }
    fn fog_match() -> Self {
        let w = Self::match_view(
            "[Settings]\nSide=8\nBases=Yes\nUnitCount=0\nFogOfWar=Yes\n",
            "SMCV",
            "SMCV_Deploy",
            "NACNST",
        );
        assert_eq!(
            w.frame.fog.as_ref().unwrap().mode,
            engine_render_proto::fog::FogMode::ShroudAndFog
        );
        w
    }

    fn match_view(settings: &str, mobile: &str, deploy: &str, yard: &str) -> Self {
        Self::with_visuals(settings, mobile, deploy, yard, |_| {})
    }

    fn with_visuals(
        settings: &str,
        mobile: &str,
        deploy: &str,
        yard: &str,
        edit: impl FnOnce(&mut String),
    ) -> Self {
        Self::map_view("xmp29u2.map", settings, mobile, deploy, yard, edit)
    }

    fn map_view(
        entry: &str,
        settings: &str,
        mobile: &str,
        deploy: &str,
        yard: &str,
        edit: impl FnOnce(&mut String),
    ) -> Self {
        let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
        let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
        let map = retail::open_visual_sources(&root)
            .unwrap()
            .read("multimd.mix", 1024 * 1024 * 1024)
            .unwrap()
            .unwrap();
        let map = engine_assets::mix_archive::MixArchive::from_shared(map)
            .unwrap()
            .read(entry, 16 * 1024 * 1024)
            .unwrap()
            .unwrap();
        // Pixel probes rely on fixed map geometry, object handles and shot timing.
        // Request explicit waypoints and no random crate spawners; the launcher's
        // automatic start allocation is tested separately by the pack sessions.
        let mut config = cncnet::parse(settings, "").unwrap();
        for player in &mut config.players {
            player.start = Some(player.slot);
        }
        config.switches.push(("crates".into(), false));
        let mode = config.mode;
        let (config, session, art) =
            cncnet::load_session_with_art_from_inputs(&root, config, &map, Some(&pack)).unwrap();
        let colors: Vec<_> = config.players.iter().map(|p| p.color).collect();
        crate::sidebar::bitmap::install_font(Some(art.source()));
        let mut host = session.host;
        let mcv = one(&host, PLAYER, mobile);
        host.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: mcv.into(),
            ability: host.symbols().ability(deploy).unwrap(),
        }])
        .unwrap();
        while host.sim().frame() < 90 {
            host.step(&[]).unwrap();
        }
        let yard = one(&host, PLAYER, yard);
        let anchor = host.sim().position(yard).unwrap().cell_floor();
        let frame = host.snapshot_for(PLAYER, None);
        let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
        let layout = crate::ini::read_bundle(&pack.join("ui-layout.ini"), 1024 * 1024).unwrap();
        let canvas =
            crate::ui_canvas::CanvasConfig::compile("ui-layout.ini", &layout, host.symbols())
                .unwrap();
        let mut visual_ini = VisualConfig::read(pack.join("visuals.ini")).unwrap();
        visual_ini.push('\n');
        let original = visual_ini.clone();
        edit(&mut visual_ini);
        // The Allied canvas test already runs the isolated airfield pad probes.
        let (terrain, mut visuals, _) =
            super::canvas_world::scene(&host, &frame, &art, &index, &visual_ini, &colors);
        if visual_ini == original {
            visuals.audit =
                crate::visuals::audit::Recorder::open(mode, &art.theater, entry, host.symbols());
        }
        let lighting = SceneLighting::from_map(visuals.config(), art.lighting);
        let camera = Camera {
            center: project_cell(anchor.x + 1, anchor.y + 1, index.height(anchor.x, anchor.y)),
            size: [560., 340.],
            zoom: 1.5,
        };
        Self {
            gpu: crate::gpu::TestRenderer::new(),
            host,
            frame,
            yard: Handle(yard.to_wire()),
            anchor,
            visuals,
            index,
            terrain,
            lighting,
            camera,
            vxl_fxaa: canvas.display.vxl_fxaa,
        }
    }

    fn draw(&mut self, group: &str, name: &str) -> Vec<u8> {
        self.draw_sample(group, name, true).unwrap()
    }

    // Advance the presentation on every frame, including frames between pixel probes.
    fn draw_sample(&mut self, group: &str, name: &str, keyframe: bool) -> Option<Vec<u8>> {
        self.visuals
            .update_with_terrain(
                &self.frame,
                &self.frame.transient_fx.cues,
                &[],
                Some(&self.index),
                Some(&self.host),
            )
            .unwrap();
        if !keyframe && std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_none() {
            self.observe_view();
            return None;
        }
        let pixels = self.render_scene();
        capture::png(group, name, self.camera.size.map(|v| v as u32), &pixels);
        Some(pixels)
    }

    fn render_scene(&mut self) -> Vec<u8> {
        self.render_with_lights(true)
    }
    fn render_with_lights(&mut self, show_lights: bool) -> Vec<u8> {
        self.render_focus(show_lights, None)
    }
    fn render_focus(&mut self, show_lights: bool, focus: Option<selection::Focus<'_>>) -> Vec<u8> {
        self.render_view(show_lights, focus, None)
    }

    fn observe_view(&mut self) {
        let Self {
            host,
            frame,
            visuals,
            terrain,
            lighting,
            ..
        } = self;
        lighting.set_scene(visuals.config().and_then(|cfg| {
            let base = cfg
                .explicit_lighting()
                .unwrap_or_else(|| lighting.base_lighting());
            cfg.scene_override_over(host.sim(), base)
                .or_else(|| cfg.explicit_lighting())
        }));
        lighting.update(frame, visuals.config());
        lighting.relight(terrain, host.terrain());
        visuals.observe_cloak(frame, host);
    }

    fn render_view(
        &mut self,
        show_lights: bool,
        focus: Option<selection::Focus<'_>>,
        pointer: Option<(crate::visuals::CursorState, std::time::Instant)>,
    ) -> Vec<u8> {
        self.observe_view();
        let Self {
            host,
            frame,
            visuals,
            index,
            terrain,
            lighting,
            camera,
            ..
        } = self;
        let mut sprites = visuals.sprites.clone();
        lighting.apply(index, &mut sprites);
        visuals.apply_cloak(&mut sprites, frame.frame, 1.0);
        let empty = BTreeSet::new();
        let selected = focus.as_ref().map_or(&empty, |o| o.selected);
        visuals.apply_flashes(frame, selected, false, &mut sprites);
        let fallback = visuals.fallback_selection(frame, selected);
        let mut geom = geometry::build_with_sprites_and_hidden(
            camera,
            index,
            terrain,
            (frame, &[], &sprites, visuals.hidden_entities()),
            &fallback,
            None,
            &[],
        );
        geom.vxl_fxaa = self.vxl_fxaa;
        let style = visuals.config().unwrap().fog_visual();
        if let Some(view) = frame.fog.as_ref() {
            geom.set_fog(Some(geometry::FogRender {
                view: view.clone(),
                smooth_edges: style.smooth_edges,
                shroud_color: style.shroud_color,
                fog_opacity: style.fog_opacity,
                shroud_mask: visuals.shroud_mask().cloned(),
                fog_mask: visuals.fog_mask().cloned(),
            }));
        }
        let recording = visuals
            .audit
            .as_ref()
            .is_some_and(|audit| audit.recording(frame));
        if recording {
            geom.audit_effects(camera);
        }
        if show_lights {
            visuals.append_light_stamps(&mut geom, camera, frame, Some(host));
            visuals.append_environment(&mut geom, camera, frame, index);
        }
        crate::window::visuals::append_effects_interpolated(
            &mut geom,
            camera,
            index,
            visuals,
            frame.frame,
            1.,
        );
        visuals.append_trails(&mut geom, frame.frame);
        if let Some(focus) = focus {
            focus.append(&mut geom, camera, frame, visuals, (host, index), &sprites);
        }
        if let Some((state, now)) = pointer {
            assert!(visuals.append_pointer(
                &mut geom,
                camera,
                camera.size.map(|x| x * 0.5),
                Some(state),
                1.,
                now
            ));
        }
        let result = self.gpu.render_cycle_profile(
            camera,
            terrain,
            &geom,
            visuals.surface_cycle(frame.frame),
        );
        if let Some(audit) = visuals.audit.as_mut().filter(|_| recording) {
            for (stage, count) in result.scene_refusals(&geom) {
                audit.refused_stage(stage, count);
            }
        }
        result.rgba
    }

    fn mask(&mut self, left: FogCell, right: FogCell) {
        self.boundary(left, right, 1);
    }
    fn boundary(&mut self, left: FogCell, right: FogCell, offset: i32) {
        let view = self.frame.fog.as_mut().unwrap();
        let cut = self.anchor.x - self.anchor.y + offset;
        let width = view.width as i32;
        for (i, cell) in std::sync::Arc::make_mut(&mut view.cells)
            .iter_mut()
            .enumerate()
        {
            let x = view.min[0] + i as i32 % width;
            let y = view.min[1] + i as i32 / width;
            *cell = if x - y >= cut { right } else { left } as u8;
        }
    }
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_fog_sweep() {
    use FogCell::{Fog, Unexplored, Visible};
    let mut w = World::fog_match();
    w.frame
        .entities
        .iter_mut()
        .find(|e| e.handle == w.yard)
        .unwrap()
        .identity = engine_render_proto::Identity::trusted(1);
    let record = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    let mut darkest = usize::MAX;
    let mut last_fog = None;
    // Reveal the yard, then withdraw live vision. Only move the observer mask.
    for i in 0..=32 {
        if !record && ![0, 8, 16, 24, 32].contains(&i) {
            continue;
        }
        w.frame.frame += 1;
        let (hidden, offset) = if i <= 16 {
            (Unexplored, i - 8)
        } else {
            (Fog, 24 - i)
        };
        w.boundary(Visible, hidden, offset);
        let pixels = w.draw("sweep", &format!("{i:02}"));
        let black = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[..3] == [0; 3])
            .count();
        if i <= 16 {
            assert!(black <= darkest);
            darkest = black;
        } else {
            assert!(black < 560 * 340 / 4);
            last_fog = Some(pixels);
        }
    }
    assert!(darkest < 560 * 340 / 4);
    assert!(last_fog.is_some());
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_world_two_visibility_boundaries() {
    use FogCell::{Fog, Unexplored, Visible};
    let mut w = World::fog_match();
    // The deployed yard is real. Change only the display packet to test a
    // foreign yard straddling two different boundaries on the same frame.
    let yard = w
        .frame
        .entities
        .iter_mut()
        .find(|e| e.handle == w.yard)
        .unwrap();
    yard.identity = engine_render_proto::Identity::trusted(1);

    w.mask(Visible, Visible);
    let seen = w.draw("fog", "01-clear");
    // Whole-pixel camera translation cuts through the factory. The source
    // rows and depth profile of every surviving pixel must stay aligned.
    w.camera.center[0] += 152.;
    let crop = w.draw("fog", "left-clip");
    w.camera.center[0] -= 152.;
    let mut drift = 0;
    for y in 70..260 {
        for x in 0..197 {
            let i = (y * 560 + x) * 4;
            drift += usize::from(seen[i + 228 * 4..i + 229 * 4] != crop[i..i + 4]);
        }
    }
    assert_eq!(drift, 0, "left clip moved {drift} samples");
    w.mask(Visible, Unexplored);
    let black = w.draw("fog", "02-unexplored");
    w.mask(Visible, Fog);
    let dark = w.draw("fog", "03-explored");
    let mut samples = 0;
    for y in 65..255 {
        for x in 140..200 {
            let at = (y * 560 + x) * 4;
            assert_eq!(seen[at..at + 3], black[at..at + 3]);
            assert_eq!(seen[at..at + 3], dark[at..at + 3]);
        }
        for x in 380..425 {
            let at = (y * 560 + x) * 4;
            assert_eq!(black[at..at + 3], [0; 3], "shroud leak at {x},{y}");
            let luma = |img: &[u8]| img[at..at + 3].iter().map(|&c| u32::from(c)).sum::<u32>();
            samples += usize::from(luma(&dark) > 0 && luma(&dark) < luma(&seen));
        }
    }
    assert!(samples > 4000, "{samples} dimmed pixels");
    // Far shoulder of the feather, previously a periodic row of
    // highlighted teeth. Include the roof, road and grass, not just a tile.
    for row in black.as_chunks::<{ 560 * 4 }>().0.iter() {
        assert!(
            row[(560 / 2 + 12) * 4..]
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3] == [0; 3])
        );
    }
    w.mask(Fog, Fog);
    w.frame.entities.retain(|e| e.handle != w.yard);
    w.frame.frame += 1;
    let ghost = w.draw("fog", "04-remembered");
    // The last bilinear tap lands at column 292. It may round the result
    // by one sRGB step. Every interior channel beyond it must be identical.
    for (i, (a, b)) in dark
        .as_chunks::<4>()
        .0
        .iter()
        .zip(ghost.as_chunks::<4>().0.iter())
        .enumerate()
    {
        let x = i % 560;
        if x >= 292 {
            let max = a[..3]
                .iter()
                .zip(b)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap();
            assert!(
                max <= u8::from(x == 292),
                "bright seam at ({x},{}) delta {max}",
                i / 560
            );
        }
    }
    assert!(
        w.visuals
            .fog_memory
            .buildings()
            .any(|b| b.cell == [w.anchor.x, w.anchor.y])
    );
    w.frame.frame += 10;
    assert!(
        w.draw("fog", "04-remembered") == ghost,
        "fog must freeze all layers"
    );
    w.mask(Visible, Visible);
    let gone = w.draw("fog", "05-cleared");
    assert!(
        w.visuals
            .fog_memory
            .buildings()
            .all(|b| b.cell != [w.anchor.x, w.anchor.y])
    );
    assert!(
        ghost
            .as_chunks::<4>()
            .0
            .iter()
            .zip(gone.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a != b)
            .count()
            > 10000
    );
}
