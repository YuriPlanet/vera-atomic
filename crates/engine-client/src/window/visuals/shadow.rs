// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ground-anchored shadow masks, kept separate from picking and game state.
use crate::{
    sprite::{SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
    visuals::ResolvedVisual,
};
use engine_render_proto::fog::{FogCell, FogView};
use engine_render_proto::{Entity, Layer};
use std::sync::Arc;

impl TerrainIndex {
    pub(crate) fn ground_height(&self, [x, y]: [f32; 2]) -> Option<f32> {
        let (cx, cy) = (x.floor() as i32, y.floor() as i32);
        if !self.contains_cell(cx, cy) {
            return None;
        }
        let local = |p: f32| (f64::from(p - p.floor()) * crate::Q32) as i64;
        let sample = engine_map::sample_ramp(
            self.height(cx, cy),
            self.ramp(cx, cy).unwrap_or(0),
            local(x),
            local(y),
            engine_math::TERRAIN_LEVEL_Q32,
        )?;
        Some((sample.height as f64 / crate::Q32) as f32)
    }
}

/// Resolve once per observed actor, before choosing the mask's scale. Terrain
/// art is public here. A live span may only be sampled in a visible cell,
/// including the cell under an interpolated frame, not just the endpoint.
pub(super) fn receiver(
    entity: &Entity,
    terrain: &TerrainIndex,
    host: Option<&crate::session::SessionHost>,
    fog: Option<&FogView>,
) -> Option<f32> {
    let position = engine_sim::Position {
        x: engine_math::SimFixed::from_bits(entity.x),
        y: engine_math::SimFixed::from_bits(entity.y),
    };
    let cell = position.cell_floor();
    if !terrain.contains_cell(cell.x, cell.y) {
        return None;
    }
    if let Some(host) = host.filter(|_| entity.identity.identified())
        && fog.is_none_or(|view| view.get(cell.x, cell.y) == FogCell::Visible)
        && let Some((node, z)) = host
            .sim()
            .surface_below(position, engine_math::SimFixed::from_bits(entity.z))
        && node.surface.0 != 0
    {
        return Some((z.to_bits() as f64 / crate::Q32) as f32);
    }
    terrain.ground_height([
        (entity.x as f64 / crate::Q32) as f32,
        (entity.y as f64 / crate::Q32) as f32,
    ])
}

#[cfg(test)]
pub(super) fn append(
    scene: &mut SpriteScene,
    entity: &Entity,
    position: [f32; 3],
    visual: &ResolvedVisual,
    terrain: Option<&TerrainIndex>,
    projectile_altitude: Option<i64>,
) -> Option<usize> {
    let receiver = terrain.and_then(|t| t.ground_height([position[0], position[1]]));
    append_on_receiver(
        scene,
        entity,
        position,
        visual,
        receiver,
        projectile_altitude,
    )
}

pub(super) fn append_on_receiver(
    scene: &mut SpriteScene,
    entity: &Entity,
    position: [f32; 3],
    visual: &ResolvedVisual,
    receiver: Option<f32>,
    projectile_altitude: Option<i64>,
) -> Option<usize> {
    if projectile_altitude.is_some_and(|height| height <= 0) {
        return None;
    }
    if entity.layer == Layer::Subterranean {
        return None;
    }
    let frame = visual.shadow.as_ref()?;
    let mut position = position;
    if entity.layer == Layer::Air {
        let ground = receiver?;
        if position[2] < ground {
            return None;
        }
        position[2] = ground;
    }
    if let Some(height) = projectile_altitude {
        position[2] = (entity.z.saturating_sub(height) as f64 / 4_294_967_296.0) as f32;
    }
    let index = scene.instances.len();
    scene.instances.push(SpriteInstance {
        entity: entity.handle,
        frame: Arc::clone(frame),
        position,
        opacity: visual.opacity,
        tint: [1.0; 3],
        lighting: [1.0; 4],
        primary: false,
        pickable: false,
        pick_through: true,
        band: Default::default(),
        depth_offset: 0.0,
        color_mask: [0; 3],
        ignore_fog: false,
    });
    Some(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite::SpriteFrame;
    use engine_render_proto::{Cell, Handle, TerrainPacket};

    #[test]
    fn air_shadow_uses_ground_height_and_never_receives_selection() {
        let terrain = TerrainIndex::new(&TerrainPacket {
            cells: vec![Cell {
                x: 2,
                y: 3,
                height: 2,
                blocked: false,
            }],
        });
        let entity = Entity {
            handle: Handle(1),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Air,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        };
        let frame =
            Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![0, 0, 0, 255], vec![0.0]).with_darken());
        let visual = ResolvedVisual {
            frame_index: 0,
            frame: Arc::clone(&frame),
            opacity: 1.0,
            shadow: Some(frame),
        };
        let mut scene = SpriteScene::default();
        assert!(append(&mut scene, &entity, [2.5, 3.5, 5.0], &visual, None, None).is_none());
        assert_eq!(
            append(
                &mut scene,
                &entity,
                [2.5, 3.5, 5.0],
                &visual,
                Some(&terrain),
                None
            ),
            Some(0)
        );
        assert_eq!(scene.instances[0].position, [2.5, 3.5, 26.0 / 32.0]);
        assert!(!scene.instances[0].pickable);
        assert!(
            append(
                &mut scene,
                &entity,
                [2.5, 3.5, 25.0 / 32.0],
                &visual,
                Some(&terrain),
                None
            )
            .is_none()
        );
        assert!(
            append(
                &mut scene,
                &entity,
                [4.5, 3.5, 5.0],
                &visual,
                Some(&terrain),
                None
            )
            .is_none()
        );
        let projectile = Entity {
            layer: Layer::Ground,
            z: 2_i64 << 32,
            ..entity
        };
        assert!(
            append(
                &mut scene,
                &projectile,
                [2.5, 3.5, 2.0],
                &visual,
                Some(&terrain),
                Some(0)
            )
            .is_none()
        );
        let idx = append(
            &mut scene,
            &projectile,
            [2.5, 3.5, 2.0],
            &visual,
            Some(&terrain),
            Some(1_i64 << 32),
        )
        .unwrap();
        assert_eq!(scene.instances[idx].position[2], 1.0);
    }

    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn gpu_configured_infantry_and_projectile_masks_darken_at_ground_on_gpu() {
        use crate::{
            Camera,
            geometry::{self, CacheStats, StaticGeometry},
            visuals::{AssetLimits, VisualAssets, VisualConfig, VisualPose},
        };
        use engine_assets::{ArchiveSource, AssetError, SharedBytes};
        use engine_render_proto::RenderFramePacket;
        use std::collections::BTreeSet;

        struct Source;
        impl ArchiveSource for Source {
            fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
                let frames = match name {
                    "unit.shp" => 2_u16,
                    "infshdw.shp" => 1,
                    "unit.pal" => {
                        let mut palette = vec![0; 768];
                        palette[3] = 63;
                        return Ok(Some(Arc::<[u8]>::from(palette).into()));
                    }
                    _ => return Ok(None),
                };
                let mut bytes: Vec<u8> = [0_u16, 1, 1, frames]
                    .into_iter()
                    .flat_map(u16::to_le_bytes)
                    .collect();
                for i in 0..frames {
                    for value in [0_u16, 0, 1, 1] {
                        bytes.extend_from_slice(&value.to_le_bytes());
                    }
                    bytes.extend_from_slice(&[0; 12]);
                    bytes.extend_from_slice(
                        &(8_u32 + u32::from(frames) * 24 + u32::from(i)).to_le_bytes(),
                    );
                }
                bytes.extend(std::iter::repeat_n(1, usize::from(frames)));
                Ok(Some(Arc::<[u8]>::from(bytes).into()))
            }
        }
        let compiled =
            engine_schema::compile_ini("rules.ini", "[Entity:Infantry]\n[Entity:Shot]\n").unwrap();
        let text = "[Visual:Infantry]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nShadowImage=infshdw.shp\nShadowFrame=0\n[Visual:Shot]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nShadow=yes\n";
        let config =
            VisualConfig::compile("visuals.ini", text, &compiled.rules, &compiled.symbols).unwrap();
        let mut assets = VisualAssets::load(&config, &Source, AssetLimits::default()).unwrap();
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        };
        let index = TerrainIndex::new(&terrain);
        let static_geometry = StaticGeometry::new(&terrain, &CacheStats::default());
        let camera = Camera {
            center: [0.0, 15.0],
            zoom: 1.0,
            size: [32.0; 2],
        };
        let entity = |template_id| Entity {
            handle: Handle(1),
            x: 1_i64 << 31,
            y: 1_i64 << 31,
            z: 1_i64 << 30,
            layer: Layer::Air,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        };
        for (name, altitude) in [("Infantry", None), ("Shot", Some(1_i64 << 30))] {
            let entity = entity(compiled.symbols.template(name).unwrap().0);
            let visual = assets
                .resolve_frame(&config, &entity, VisualPose::Idle { elapsed_frames: 0 })
                .unwrap();
            let mut scene = SpriteScene {
                instances: vec![SpriteInstance {
                    entity: entity.handle,
                    frame: Arc::clone(&visual.frame),
                    position: [0.5, 0.5, 0.25],
                    opacity: 1.0,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                    band: Default::default(),
                    depth_offset: 0.0,
                    color_mask: [0; 3],
                    ignore_fog: false,
                }],
            };
            let packet = RenderFramePacket::default();
            let render = |scene: &SpriteScene| {
                let draw = geometry::build_with_sprites(
                    &camera,
                    &index,
                    &static_geometry,
                    (&packet, &[], scene),
                    &BTreeSet::new(),
                    None,
                    &[],
                );
                pollster::block_on(crate::gpu::render_offscreen(
                    &camera,
                    &static_geometry,
                    &draw,
                ))
                .unwrap()
            };
            let baseline = render(&scene);
            assert!(
                append(
                    &mut scene,
                    &entity,
                    [0.5, 0.5, 0.25],
                    &visual,
                    Some(&index),
                    Some(0)
                )
                .is_none()
            );
            let no_shadow = render(&scene);
            assert_eq!(
                no_shadow, baseline,
                "{name}: zero altitude leaves receiver unchanged"
            );
            let shadow = append(
                &mut scene,
                &entity,
                [0.5, 0.5, 0.25],
                &visual,
                Some(&index),
                altitude,
            )
            .unwrap();
            assert_eq!(scene.instances[shadow].position[2], 0.0);
            let pixels = render(&scene);
            let pixel = |image: &[u8], xy: [f32; 2]| {
                let x = xy[0].floor() as usize;
                let y = xy[1].floor() as usize;
                image.as_chunks::<4>().0[y * 32 + x]
            };
            let ground_xy = camera.screen(crate::project(0.5, 0.5, 0.0));
            let body_xy = camera.screen(crate::project(0.5, 0.5, 0.25));
            let before = pixel(&baseline, ground_xy);
            let after = pixel(&pixels, ground_xy);
            assert!(
                after[0] < before[0] && after[1] < before[1] && after[2] < before[2],
                "{name}: ground {before:?} -> {after:?}"
            );
            let body_index = baseline
                .as_chunks::<4>()
                .0
                .iter()
                .position(|p| p[0] > 200 && p[1] == 0 && p[2] == 0)
                .unwrap_or_else(|| panic!("{name}: airborne body missing near {body_xy:?}"));
            let body_pixel = [(body_index % 32) as f32, (body_index / 32) as f32];
            assert!(
                (body_pixel[0] - body_xy[0]).abs() <= 1.0
                    && (body_pixel[1] - body_xy[1]).abs() <= 1.0,
                "{name}: body at {body_pixel:?}, expected near {body_xy:?}"
            );
            assert_eq!(
                pixels.as_chunks::<4>().0[body_index],
                baseline.as_chunks::<4>().0[body_index],
                "{name}: shadow must not modify the airborne body"
            );
        }
    }
}
