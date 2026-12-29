// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only contact corrections and altitude bands for mobile sprites.
use crate::sprite::DisplayBand;
use crate::{session::SessionHost, terrain::TerrainIndex, visuals::VisualDef};
use engine_map::{CellCoord, SurfaceId, SurfaceNode};
use engine_render_proto::{Entity, Layer, RenderFramePacket};
use std::collections::HashMap;

fn adjustment(
    x: i32,
    y: i32,
    slope: i32,
    cliff: i32,
    height_threshold: i16,
    sample: impl Fn(i32, i32) -> Option<(i16, u8)>,
) -> f32 {
    let Some((height, _)) = sample(x, y) else {
        return 0.0;
    };
    let on_slope = (-1..=1).any(|dy| {
        (-1..=1).any(|dx| {
            sample(x.saturating_add(dx), y.saturating_add(dy)).is_some_and(|(_, ramp)| ramp != 0)
        })
    });
    let near_cliff = (1..=2).any(|step| {
        sample(x.saturating_add(step), y.saturating_add(step)).is_some_and(|(other, _)| {
            i32::from(other) - i32::from(height) >= i32::from(height_threshold)
        })
    });
    (if on_slope { slope } else { 0 } + if near_cliff { cliff } else { 0 }) as f32
}

fn classify(height: f32, [air, top]: [u16; 2]) -> DisplayBand {
    let leptons = height * 256.;
    if leptons <= 0. || leptons < f32::from(air) {
        DisplayBand::Ground
    } else if leptons < f32::from(top) {
        DisplayBand::Air
    } else {
        DisplayBand::Top
    }
}

pub(super) fn band(
    entity: &Entity,
    def: Option<&VisualDef>,
    terrain: Option<&TerrainIndex>,
) -> DisplayBand {
    if let Some(layer) = def.and_then(|d| d.display_layer) {
        return layer;
    }
    if entity.layer == Layer::Subterranean {
        return DisplayBand::Underground;
    }
    if entity.layer == Layer::Air
        && let Some(thresholds) = def.and_then(|d| d.air_bands)
    {
        let [x, y, z] = super::world(engine_render_proto::fx::Point {
            x: entity.x,
            y: entity.y,
            z: entity.z,
        });
        if let Some(floor) = terrain.and_then(|t| t.ground_height([x, y])) {
            return classify(z - floor, thresholds);
        }
    }
    DisplayBand::Ground
}

pub(super) fn for_entity(
    entity: &Entity,
    def: &VisualDef,
    host: Option<&SessionHost>,
    terrain: Option<&TerrainIndex>,
) -> f32 {
    if entity.layer != Layer::Ground
        || def.writes_depth
        || def.display_layer.is_some_and(|b| b != DisplayBand::Ground)
    {
        return 0.0;
    }
    let x = entity.x.div_euclid(1_i64 << 32) as i32;
    let y = entity.y.div_euclid(1_i64 << 32) as i32;
    adjustment(
        x,
        y,
        def.slope_depth_bias,
        def.cliff_depth_bias,
        def.cliff_depth_height,
        |x, y| {
            if let Some(host) = host {
                host.map()
                    .surface_cell(SurfaceNode {
                        surface: SurfaceId(entity.surface_id),
                        cell: CellCoord { x, y },
                    })
                    .map(|cell| (cell.height, cell.ramp))
            } else if entity.surface_id == 0 {
                terrain
                    .filter(|terrain| terrain.contains_cell(x, y))
                    .map(|terrain| (terrain.height(x, y), terrain.ramp(x, y).unwrap_or(0)))
            } else {
                None
            }
        },
    )
}

impl super::SceneVisuals {
    /// Re-evaluate entities whose displayed position or height was interpolated.
    pub fn update_interpolated_depth(
        &mut self,
        sprites: &mut crate::sprite::SpriteScene,
        current: &RenderFramePacket,
        displayed: &RenderFramePacket,
        terrain: &TerrainIndex,
        host: &SessionHost,
    ) {
        let Some((config, _)) = &self.assets else {
            return;
        };
        let changed_frames: std::collections::HashSet<_> = sprites
            .instances
            .iter()
            .zip(&self.sprites.instances)
            .filter(|(shown, current)| {
                shown.entity == current.entity
                    && !shown.frame.darken()
                    && !std::sync::Arc::ptr_eq(&shown.frame, &current.frame)
            })
            .map(|(shown, _)| shown.entity)
            .collect();
        let changed: HashMap<_, _> = current
            .entities
            .iter()
            .zip(&displayed.entities)
            .filter(|(now, shown)| {
                now.handle == shown.handle
                    && matches!(now.layer, Layer::Ground | Layer::Air)
                    && (now.x != shown.x
                        || now.y != shown.y
                        || now.z != shown.z
                        || changed_frames.contains(&now.handle))
            })
            .filter_map(|(_, shown)| {
                config
                    .definition(shown.template_id)
                    .filter(|def| {
                        !def.writes_depth
                            && (shown.layer == Layer::Ground || def.air_bands.is_some())
                    })
                    .map(|def| {
                        (
                            shown.handle,
                            (
                                for_entity(shown, def, Some(host), Some(terrain))
                                    + self.building.exit_depth(shown.handle, current.frame),
                                self.building
                                    .exit_band(shown.handle)
                                    .unwrap_or_else(|| band(shown, Some(def), Some(terrain))),
                                shown.layer == Layer::Ground,
                            ),
                        )
                    })
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        for sprite in &mut sprites.instances {
            if !sprite.frame.darken()
                && !sprite.frame.independent_depth
                && let Some((offset, band, _)) = changed.get(&sprite.entity)
            {
                sprite.depth_offset = *offset;
                sprite.band = *band;
            }
        }
        let handles: std::collections::HashSet<_> = changed
            .iter()
            .filter_map(|(handle, (_, _, ground))| ground.then_some(*handle))
            .collect();
        if handles.is_empty() {
            return;
        }
        super::depth_support::apply(
            &mut self.depth_support,
            sprites,
            displayed,
            config,
            terrain,
            Some(&handles),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_bands_change_only_at_configured_clearance() {
        use DisplayBand::{Air, Ground, Top};
        for (height, expected) in [
            (0, Ground),
            (207, Ground),
            (208, Air),
            (499, Air),
            (500, Top),
            (751, Top),
        ] {
            assert_eq!(classify(height as f32 / 256., [208, 500]), expected);
        }
        assert_eq!(classify(0., [0, 0]), Ground);
        assert_eq!(classify(1. / 256., [0, 0]), Top);
    }

    #[test]
    fn slope_and_cliff_offsets_use_local_surfaces_and_are_configurable() {
        let sample = |x, y| match (x, y) {
            (0, 0) => Some((0, 0)),
            (1, 0) => Some((4, 1)),
            (2, 2) => Some((4, 0)),
            _ => None,
        };
        assert_eq!(adjustment(0, 0, 1, 2, 4, sample), 3.0);
        assert_eq!(adjustment(0, 0, 3, -2, 5, sample), 3.0);
        assert_eq!(adjustment(2, 2, 1, 2, 4, sample), 0.0);
        assert_eq!(adjustment(3, 0, 1, 2, 4, sample), 0.0);
    }

    #[test]
    fn interpolated_ground_sprite_uses_displayed_cell_for_bias() {
        use crate::{app::session::ScenarioSession, presentation::timing, visuals::VisualConfig};
        use engine_map::{StaticMap, TerrainCell};
        use engine_render_proto::{Cell, TerrainPacket};
        let map = StaticMap::from_cells(
            (0..=4)
                .flat_map(|y| {
                    (0..=4).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 0,
                                ramp: u8::from(x == 1 && y == 2),
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let bounds = map.bounds();
        let host = ScenarioSession::from_map(map, 1).unwrap().host;
        let terrain = TerrainPacket {
            cells: (0..=4)
                .flat_map(|y| {
                    (0..=4).map(move |x| Cell {
                        x,
                        y,
                        height: 0,
                        blocked: false,
                    })
                })
                .collect(),
        };
        let index = TerrainIndex::new(&terrain);
        let compiled = engine_schema::compile_ini(
            "rules.ini",
            "[Locomotor:Move]\nMode=Ground\nSpeedPerTick=0.015625\n[Entity:Unit]\nLocomotor=Move\n",
        )
        .unwrap();
        let config = VisualConfig::compile(
            "visuals.ini",
            "[Visual:Unit]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nAirBands=208,500\n",
            &compiled.rules,
            &compiled.symbols,
        )
        .unwrap();
        let mut visuals = super::super::SceneVisuals::load(
            config,
            &super::super::runtime_tests::Practice,
            bounds,
        )
        .unwrap();
        let unit = 1_i64 << 32;
        let mut entity = super::super::runtime_tests::entity(
            1,
            compiled.symbols.template("Unit").unwrap().0,
            3 * unit + unit / 2,
            2 * unit + unit / 2,
        );
        let current = super::super::runtime_tests::packet(2, &[entity]);
        visuals
            .update_with_terrain(&current, &[], &[], Some(&index), Some(&host))
            .unwrap();
        assert_eq!(
            visuals
                .sprites
                .instances
                .iter()
                .find(|item| item.primary)
                .unwrap()
                .depth_offset,
            0.0
        );
        entity.x = unit / 2;
        let previous = super::super::runtime_tests::packet(1, &[entity]);
        let (shown, mut sprites) = timing::interpolate(&previous, &current, &visuals.sprites, 0.5);
        assert_eq!(shown.entities[0].x, 2 * unit);
        visuals.update_interpolated_depth(&mut sprites, &current, &shown, &index, &host);
        assert_eq!(
            sprites
                .instances
                .iter()
                .find(|item| item.primary)
                .unwrap()
                .depth_offset,
            1.0
        );
        // Same-cell interpolation must also recompute: the support projection
        // changes continuously even when the logical cell does not.
        entity.x = unit + unit * 3 / 4;
        let current = super::super::runtime_tests::packet(4, &[entity]);
        visuals
            .update_with_terrain(&current, &[], &[], Some(&index), Some(&host))
            .unwrap();
        entity.x = unit + unit / 4;
        let previous = super::super::runtime_tests::packet(3, &[entity]);
        let (shown, mut sprites) = timing::interpolate(&previous, &current, &visuals.sprites, 0.5);
        assert_eq!(shown.entities[0].x >> 32, current.entities[0].x >> 32);
        sprites
            .instances
            .iter_mut()
            .find(|item| item.primary)
            .unwrap()
            .depth_offset = -777.0;
        visuals.update_interpolated_depth(&mut sprites, &current, &shown, &index, &host);
        assert_eq!(
            sprites
                .instances
                .iter()
                .find(|item| item.primary)
                .unwrap()
                .depth_offset,
            1.0
        );
        // Rotation-only interpolation replaces the cached frame without moving
        // the entity; its support rows must be resolved again as well.
        let mut rotated = visuals.sprites.clone();
        let body = rotated
            .instances
            .iter_mut()
            .find(|item| item.primary)
            .unwrap();
        body.frame = std::sync::Arc::new((*body.frame).clone());
        body.depth_offset = -777.0;
        visuals.update_interpolated_depth(&mut rotated, &current, &current, &index, &host);
        assert_eq!(
            rotated
                .instances
                .iter()
                .find(|item| item.primary)
                .unwrap()
                .depth_offset,
            1.0
        );

        // Same XY and artwork, only the displayed altitude changes.
        entity.layer = Layer::Air;
        entity.x = 3 * unit + unit / 2;
        let ground = (index.ground_height([3.5, 2.5]).unwrap() as f64 * crate::Q32) as i64;
        entity.z = ground + 500 * (unit / 256);
        let current = super::super::runtime_tests::packet(6, &[entity]);
        visuals
            .update_with_terrain(&current, &[], &[], Some(&index), Some(&host))
            .unwrap();
        entity.z = ground;
        let previous = super::super::runtime_tests::packet(5, &[entity]);
        for (fraction, expected) in [
            (0.25, DisplayBand::Ground),
            (0.5, DisplayBand::Air),
            (1., DisplayBand::Top),
        ] {
            let (shown, mut sprites) =
                timing::interpolate(&previous, &current, &visuals.sprites, fraction);
            visuals.update_interpolated_depth(&mut sprites, &current, &shown, &index, &host);
            assert_eq!(
                sprites.instances.iter().find(|s| s.primary).unwrap().band,
                expected
            );
        }
    }
}
