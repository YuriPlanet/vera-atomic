// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Reproducible skirmish-pack views on The Alamo with controlled observer masks.
use super::*;
use crate::{
    app::cncnet,
    window::visuals::{SceneLighting, capture},
};
use engine_assets::ArchiveSource;
use engine_render_proto::fog::FogCell;
mod motion;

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
            house: 0,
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
}

impl World {
    fn alamo() -> Self {
        let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
        let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
        let map = retail::open_visual_sources(&root)
            .unwrap()
            .read("multimd.mix", 1024 * 1024 * 1024)
            .unwrap()
            .unwrap();
        let map = engine_assets::mix_archive::MixArchive::from_shared(map)
            .unwrap()
            .read("xmp29u2.map", 16 * 1024 * 1024)
            .unwrap()
            .unwrap();
        let config = cncnet::parse("[Settings]\nSide=8\nBases=Yes\nUnitCount=0\n", "").unwrap();
        let (_, session, art) =
            cncnet::load_session_with_art_from_inputs(&root, config, &map, Some(&pack)).unwrap();
        let mut host = session.host;
        let mcv = one(&host, PLAYER, "SMCV");
        host.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: mcv,
            ability: host.symbols().ability("DeploySoviet").unwrap(),
        }])
        .unwrap();
        while host.sim().frame() < 90 {
            host.step(&[]).unwrap();
        }
        let yard = one(&host, PLAYER, "NACNST");
        let anchor = host.sim().position(yard).unwrap().cell_floor();
        let frame = host.snapshot_for(PLAYER, None);
        let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
        let visual_ini = VisualConfig::read(pack.join("visuals.ini")).unwrap();
        let (terrain, visuals, _) =
            super::canvas_world::prepare(&host, &frame, &art, &index, &visual_ini);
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
        }
    }

    fn draw(&mut self, group: &str, name: &str) -> Vec<u8> {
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
        visuals
            .update_with_terrain(
                frame,
                &frame.transient_fx.cues,
                &[],
                Some(index),
                Some(host),
            )
            .unwrap();
        let mut sprites = visuals.sprites.clone();
        lighting.update(frame, visuals.config());
        lighting.relight(terrain, host.terrain());
        lighting.apply(index, &mut sprites);
        let mut geom = geometry::build_with_sprites(
            camera,
            index,
            terrain,
            (frame, &[], &sprites),
            &BTreeSet::new(),
            None,
            &[],
        );
        let style = visuals.config().unwrap().fog_visual();
        if let Some(view) = frame.fog.as_ref() {
            geom.set_fog(Some(geometry::FogRender {
                view: view.clone(),
                shroud_color: style.shroud_color,
                fog_opacity: style.fog_opacity,
                shroud_mask: visuals.shroud_mask().cloned(),
                fog_mask: visuals.fog_mask().cloned(),
            }));
        }
        let pixels = self.gpu.render(camera, terrain, &geom);
        capture::png(group, name, camera.size.map(|v| v as u32), &pixels);
        pixels
    }

    fn mask(&mut self, left: FogCell, right: FogCell) {
        let view = self.frame.fog.as_mut().unwrap();
        let cut = self.anchor.x - self.anchor.y + 1;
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
fn retail_skirmish_world_two_visibility_boundaries() {
    use FogCell::{Fog, Unexplored, Visible};
    let mut w = World::alamo();
    // The deployed yard is real. Change only the display packet to test a
    // foreign yard straddling two different boundaries on the same frame.
    let yard = w
        .frame
        .entities
        .iter_mut()
        .find(|e| e.handle == w.yard)
        .unwrap();
    yard.house = 1;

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
