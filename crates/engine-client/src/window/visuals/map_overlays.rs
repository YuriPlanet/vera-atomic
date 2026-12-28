// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Map overlays and observer-local section artwork. Never change passability.
mod deck;
use crate::{
    sprite::{SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
    visuals::{VisualAssets, VisualConfig, VisualError},
};
use engine_map::retail::OverlayRecord;
use engine_render_proto::Handle;

pub(super) struct Cached {
    #[cfg(test)]
    name: String,
    body: SpriteInstance,
    shadow: Option<SpriteInstance>,
    switch: Option<engine_map::SurfaceNode>,
    visible: bool,
}

#[derive(Default)]
pub(super) struct Cache {
    items: Vec<Cached>,
    decks: deck::Decks,
    // Index only the depth-writing bodies for the requested surface.
    spans: std::collections::HashMap<u16, Vec<usize>>,
}

pub(super) struct History {
    decks: deck::History,
    switches: std::collections::HashMap<engine_map::SurfaceNode, bool>,
}

impl Cache {
    pub(super) fn history(&self) -> History {
        History {
            decks: self.decks.history(),
            switches: self
                .items
                .iter()
                .filter_map(|i| Some((i.switch?, i.visible)))
                .collect(),
        }
    }

    pub(super) fn restore(&mut self, history: History) {
        self.decks.restore(&mut self.items, &history.decks);
        for item in &mut self.items {
            if let Some(node) = item.switch
                && let Some(&visible) = history.switches.get(&node)
            {
                item.visible = visible;
            }
        }
    }
}

impl super::SceneVisuals {
    pub(in crate::window) fn deck_depth(
        &self,
        node: engine_map::SurfaceNode,
        point: [f32; 2],
        terrain: &TerrainIndex,
        fallback: f32,
    ) -> Option<f32> {
        let Some(cache) = &self.map_overlay_cache else {
            return Some(fallback);
        };
        let Some(indices) = cache.spans.get(&node.surface.0) else {
            return Some(fallback);
        };
        indices
            .iter()
            .filter_map(|&i| {
                let item = &cache.items[i];
                item.visible.then_some(())?;
                item.body.static_pixel(point, terrain.depth_mode())
            })
            .max_by(f32::total_cmp)
    }
}

pub(super) fn build(
    records: &[OverlayRecord],
    assets: Option<&mut (VisualConfig, VisualAssets)>,
    terrain: &TerrainIndex,
    host: Option<&crate::session::SessionHost>,
) -> Result<Cache, VisualError> {
    let Some((config, assets)) = assets else {
        return Ok(Cache::default());
    };
    let mut cache = Cache::default();
    let mut layout = deck::Layout::new(host);
    for record in records {
        if record.tiberium || record.entity_selected.is_some() {
            continue;
        }
        let Some(name) = record.name.as_deref() else {
            continue;
        };
        let cell = record.cell;
        let data = record.data.unwrap_or(0);
        let style = config.decks.find(name, data);
        let section = layout.section(cell);
        // A full-width strip can store its ink in a different lane in each
        // profile. Resolve all lanes at the same anchor as depth and fog.
        let anchor = section
            .filter(|_| style.is_some_and(|s| s.center_lanes))
            .map_or(cell, |s| s.center());
        let region = config.region_index.get(&anchor).copied();
        let (config, mut assets) = assets.at(config, anchor.x, anchor.y);
        // Only a registered section or a native deck image belongs to a
        // switch. A rock, wall or other overlay underneath stays on the map.
        let node = section
            .filter(|s| style.is_some() || (s.center() == cell && record.id == u8::MAX))
            .map(|s| engine_map::SurfaceNode {
                surface: s.surface,
                cell,
            });
        let mut switch = node;
        let mut visible = true;
        if let (Some(style), Some(section)) = (style, section) {
            let strip = layout.load(&mut cache.decks, region, style, config, &mut assets)?;
            cache
                .decks
                .bind(section, strip, style, record, cache.items.len());
            switch = None;
            visible = false;
        }
        let Some(visual) = assets.resolve_map_overlay(config, name, data)? else {
            if style.is_some() {
                return Err(VisualError {
                    source: name.into(),
                    section: format!("MapOverlayVisual:{name}"),
                    line: 0,
                    message: format!("missing deck frame {data} at {},{}", cell.x, cell.y),
                });
            }
            continue;
        };
        let position = [
            anchor.x as f32 + 0.5,
            anchor.y as f32 + 0.5,
            f32::from(terrain.height(anchor.x, anchor.y)) * (13.0 / 32.0),
        ];
        let body = SpriteInstance {
            entity: Handle(u64::MAX),
            pick_through: !visual.frame.depth_only,
            frame: visual.frame,
            position,
            opacity: visual.opacity,
            tint: [1.0; 3],
            lighting: [1.0; 4],
            primary: false,
            pickable: false,
            band: Default::default(),
            depth_offset: 0.0,
            color_mask: [0; 3],
            ignore_fog: false,
        };
        let shadow = visual.shadow.map(|frame| SpriteInstance {
            frame,
            ..body.clone()
        });
        if let Some(node) = node
            && body.frame.writes_depth()
            && !body.frame.depth_only
        {
            cache
                .spans
                .entry(node.surface.0)
                .or_default()
                .push(cache.items.len());
        }
        cache.items.push(Cached {
            #[cfg(test)]
            name: name.to_owned(),
            body,
            shadow,
            switch,
            visible,
        });
    }
    cache.decks.finish(host);
    Ok(cache)
}

pub(super) fn append(
    cached: Option<&mut Cache>,
    frame: &engine_render_proto::RenderFramePacket,
    scene: &mut SpriteScene,
    host: Option<&crate::session::SessionHost>,
    #[cfg(test)] mut audit: Option<(&VisualConfig, &mut crate::visuals::audit::Recorder)>,
) {
    use engine_render_proto::fog::FogCell;
    let Some(cache) = cached else { return };
    cache.decks.update(&mut cache.items, frame, host);
    let fog = frame.fog.as_ref();
    for item in &mut cache.items {
        let [x, y, _] = item.body.position;
        let state = fog.map_or(FogCell::Visible, |f| {
            f.get(x.floor() as i32, y.floor() as i32)
        });
        if state == FogCell::Unexplored {
            continue;
        }
        if state == FogCell::Visible
            && let (Some(h), Some(n)) = (host, item.switch)
        {
            item.visible = h.sim().surface_enabled(n);
        }
        if item.visible {
            scene.instances.extend(item.shadow.iter().cloned());
            scene.instances.push(item.body.clone());
            #[cfg(test)]
            if state == FogCell::Visible
                && let Some((config, audit)) = &mut audit
            {
                audit.overlay(config, &item.name, &item.body);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::visuals::SceneVisuals;
    use engine_assets::{ArchiveSource, AssetError, SharedBytes};
    use engine_map::{
        CellCoord,
        retail::{OverlayEntityKind, OverlayRecord},
    };
    use engine_render_proto::{Cell, RenderFramePacket, TerrainPacket};
    use std::sync::Arc;

    struct Source;
    impl ArchiveSource for Source {
        fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
            if name == "overlay.pal" {
                let mut palette = vec![0; 768];
                palette[3] = 63;
                palette[7] = 63;
                return Ok(Some(Arc::<[u8]>::from(palette).into()));
            }
            if name != "overlay.shp" {
                return Ok(None);
            }
            let mut bytes = Vec::new();
            for word in [0_u16, 1, 1, 2] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            for offset in [56_u32, 57] {
                for word in [0_u16, 0, 1, 1] {
                    bytes.extend_from_slice(&word.to_le_bytes());
                }
                bytes.extend_from_slice(&[0; 12]);
                bytes.extend_from_slice(&offset.to_le_bytes());
            }
            bytes.extend_from_slice(&[1, 2]);
            Ok(Some(Arc::<[u8]>::from(bytes).into()))
        }
    }
    fn record(data: u8) -> OverlayRecord {
        OverlayRecord {
            cell: CellCoord { x: 0, y: 0 },
            id: 241,
            name: Some("Fence".into()),
            data: Some(data),
            wall: true,
            tiberium: false,
            crate_type: false,
            entity_selected: None,
        }
    }

    #[test]
    fn configured_overlay_uses_data_frame_without_creating_entities() {
        let rules = engine_schema::compile_ini("r", "[Entity:Marker]\n").unwrap();
        assert!(
            VisualConfig::compile(
                "v",
                "[MapOverlayVisual:FENCE]\nImage=overlay.shp\nPalette=overlay.pal\nShadow=invalid\n",
                &rules.rules,
                &rules.symbols
            )
            .is_err()
        );
        let config = VisualConfig::compile("v", "[MapOverlayVisual:FENCE]\nImage=overlay.shp\nPalette=overlay.pal\nFrames=2\nDepthMode=Vertical\n", &rules.rules, &rules.symbols).unwrap();
        let mut visuals = SceneVisuals::load(config, &Source, None).unwrap();
        let mut selected = record(0);
        selected.entity_selected = Some(OverlayEntityKind::Wall);
        let mut resource = record(0);
        resource.tiberium = true;
        let mut crate_record = record(1);
        crate_record.crate_type = true;
        visuals.set_map_overlays(Arc::from(vec![
            record(1),
            record(9),
            selected,
            resource,
            crate_record,
        ]));
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 2,
                blocked: false,
            }],
        };
        let index = TerrainIndex::new(&terrain);
        visuals
            .update_with_terrain(&RenderFramePacket::default(), &[], &[], Some(&index), None)
            .unwrap();
        assert_eq!(visuals.sprites.instances.len(), 2);
        let sprite = &visuals.sprites.instances[0];
        assert_eq!(sprite.position, [0.5, 0.5, 26.0 / 32.0]);
        assert_eq!(&sprite.frame.rgba()[..3], &[0, 252, 0]);
        assert_eq!(
            &visuals.sprites.instances[1].frame.rgba()[..3],
            &[0, 252, 0]
        );
        assert!(!sprite.pickable && sprite.pick_through && !sprite.primary);
        let mut reloaded =
            SceneVisuals::load(visuals.config().unwrap().clone(), &Source, None).unwrap();
        reloaded.copy_map_overlays(&visuals);
        reloaded
            .update_with_terrain(&RenderFramePacket::default(), &[], &[], Some(&index), None)
            .unwrap();
        assert_eq!(reloaded.sprites.instances.len(), 2);
        assert_eq!(
            reloaded.sprites.instances[0].frame.rgba(),
            sprite.frame.rgba()
        );
    }
    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn gpu_configured_overlay_obeys_world_depth_on_gpu() {
        use crate::{
            Camera,
            geometry::{self, CacheStats, StaticGeometry},
            gpu::render_offscreen,
            sprite::SpriteFrame,
        };
        let rules = engine_schema::compile_ini("r", "[Entity:Marker]\n").unwrap();
        let config = VisualConfig::compile("v", "[MapOverlayVisual:FENCE]\nImage=overlay.shp\nPalette=overlay.pal\nFrames=2\nDepthMode=Vertical\n", &rules.rules, &rules.symbols).unwrap();
        let mut visuals = SceneVisuals::load(config, &Source, None).unwrap();
        visuals.set_map_overlays(Arc::from(vec![record(1)]));
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        };
        let index = TerrainIndex::new(&terrain);
        let frame = RenderFramePacket::default();
        visuals
            .update_with_terrain(&frame, &[], &[], Some(&index), None)
            .unwrap();
        let geometry = StaticGeometry::new(&terrain, &CacheStats::default());
        let camera = Camera {
            center: crate::project_cell(0, 0, 0),
            zoom: 1.0,
            size: [40.0; 2],
        };
        let render = |scene: &SpriteScene| {
            let geo = geometry::build_with_sprites(
                &camera,
                &index,
                &geometry,
                (&frame, &[], scene),
                &Default::default(),
                None,
                &[],
            );
            pollster::block_on(render_offscreen(&camera, &geometry, &geo)).unwrap()
        };
        let green = render(&visuals.sprites);
        let pixel = |pixels: &[u8]| -> [u8; 4] {
            pixels[(20 * 40 + 20) * 4..(20 * 40 + 20) * 4 + 4]
                .try_into()
                .unwrap()
        };
        assert_eq!(pixel(&green), [0, 252, 0, 255]);
        let mut scene = visuals.sprites.clone();
        let mut nearer = scene.instances[0].clone();
        nearer.frame = Arc::new(SpriteFrame::new(
            1,
            1,
            0,
            0,
            vec![255, 0, 0, 255],
            vec![20.0],
        ));
        scene.instances.push(nearer);
        assert_eq!(pixel(&render(&scene)), [255, 0, 0, 255]);

        // A portal reuses the TMP colour and only rejects pixels behind its arch.
        let mask = "[MapOverlayVisual:FENCE]\nImage=overlay.shp\nPalette=overlay.pal\nFrames=2\nDepthOnly=yes\nDepthBias=30\n";
        assert!(
            VisualConfig::compile(
                "v",
                &format!("{mask}WriteDepth=no\n"),
                &rules.rules,
                &rules.symbols
            )
            .is_err()
        );
        let config = VisualConfig::compile("v", mask, &rules.rules, &rules.symbols).unwrap();
        let mut masks = SceneVisuals::load(config, &Source, None).unwrap();
        masks.set_map_overlays(vec![record(1)].into());
        masks
            .update_with_terrain(&frame, &[], &[], Some(&index), None)
            .unwrap();
        let background = pixel(&render(&SpriteScene::default()));
        assert_eq!(pixel(&render(&masks.sprites)), background);
        let mut vehicle = scene.instances.pop().unwrap();
        vehicle.frame = Arc::new((*vehicle.frame).clone().with_world_depth(false, false));
        masks.sprites.instances.push(vehicle);
        assert_eq!(pixel(&render(&masks.sprites)), background);
        masks.sprites.instances.last_mut().unwrap().depth_offset = 20.;
        assert_eq!(pixel(&render(&masks.sprites)), [255, 0, 0, 255]);
    }
    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn gpu_unexplored_overlay_anchor_cannot_leak_into_visible_neighbor_on_gpu() {
        use crate::{
            Camera,
            geometry::{self, CacheStats, FogRender, StaticGeometry},
            gpu::render_offscreen,
        };
        use engine_render_proto::fog::{FogMode, FogView};
        let rules = engine_schema::compile_ini("r", "[Entity:Marker]\n").unwrap();
        let config = VisualConfig::compile("v", "[MapOverlayVisual:FENCE]\nImage=overlay.shp\nPalette=overlay.pal\nFrames=2\nAnchor=-30,-15\nDepthBias=100\n", &rules.rules, &rules.symbols).unwrap();
        let mut visuals = SceneVisuals::load(config, &Source, None).unwrap();
        visuals.set_map_overlays(Arc::from(vec![record(1)]));
        let terrain = TerrainPacket {
            cells: vec![
                Cell {
                    x: 0,
                    y: 0,
                    height: 0,
                    blocked: false,
                },
                Cell {
                    x: 1,
                    y: 0,
                    height: 0,
                    blocked: false,
                },
            ],
        };
        let index = TerrainIndex::new(&terrain);
        let geometry = StaticGeometry::new(&terrain, &CacheStats::default());
        let camera = Camera {
            center: crate::project_cell(1, 0, 0),
            zoom: 1.0,
            size: [40.0; 2],
        };
        let mut run = |anchor| {
            let fog = FogView {
                observer: 0,
                allied_houses: 1,
                mode: FogMode::ShroudAndFog,
                min: [0, 0],
                width: 2,
                height: 1,
                cells: vec![anchor, 2].into(),
            };
            let frame = RenderFramePacket {
                fog: Some(fog.clone()),
                ..Default::default()
            };
            visuals
                .update_with_terrain(&frame, &[], &[], Some(&index), None)
                .unwrap();
            let count = visuals.sprites.instances.len();
            let mut geo = geometry::build_with_sprites(
                &camera,
                &index,
                &geometry,
                (&frame, &[], &visuals.sprites),
                &Default::default(),
                None,
                &[],
            );
            geo.set_fog(Some(FogRender::new(fog, [0; 3], 0.5)));
            let pixels = pollster::block_on(render_offscreen(&camera, &geometry, &geo)).unwrap();
            (
                count,
                <[u8; 4]>::try_from(&pixels[(20 * 40 + 20) * 4..(20 * 40 + 20) * 4 + 4]).unwrap(),
            )
        };
        let visible = run(2);
        assert_eq!(visible, (1, [0, 252, 0, 255]));
        let hidden = run(0);
        assert_eq!(hidden.0, 0);
        assert_ne!(hidden.1, visible.1);
    }
}
