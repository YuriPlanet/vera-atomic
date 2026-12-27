// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derive four-neighbor artwork from the observed live entity snapshot.
use crate::{
    damage_stages::stage_from_health,
    visuals::{VisualConfig, VisualPose},
};
use engine_render_proto::{Entity, Layer, RenderFramePacket};
use std::collections::BTreeMap;

type Cell = (i64, i64, u16, u8);

fn cell(entity: &Entity) -> Cell {
    let layer = match entity.layer {
        Layer::Ground => 0,
        Layer::Air => 1,
        Layer::Subterranean => 2,
    };
    (entity.x >> 32, entity.y >> 32, entity.surface_id, layer)
}

type Key = (u32, Cell);

#[derive(Default)]
pub(super) struct Index {
    // The packet is already visibility filtered. Never consult hidden neighbors.
    cells: BTreeMap<Key, (u32, bool)>,
    removed: Vec<Key>,
}

impl Index {
    fn links(&mut self, (group, (x, y, surface, layer)): Key, present: bool) -> u32 {
        let mut mask = 0;
        for (bit, (dx, dy)) in [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate() {
            if let Some((neighbor, _)) = self
                .cells
                .get_mut(&(group, (x + dx, y + dy, surface, layer)))
            {
                let opposite = 1 << (bit ^ 2);
                if present {
                    *neighbor |= opposite;
                    mask |= 1 << bit;
                } else {
                    *neighbor &= !opposite;
                }
            }
        }
        mask
    }

    pub fn update(&mut self, config: &VisualConfig, frame: &RenderFramePacket) {
        for entity in &frame.entities {
            if entity.blueprint_pending {
                continue;
            }
            if let Some(connection) = config
                .definition(entity.template_id)
                .and_then(|def| def.connectivity.as_ref())
            {
                let key = (connection.group_id, cell(entity));
                if let Some((_, seen)) = self.cells.get_mut(&key) {
                    *seen = true;
                } else {
                    let mask = self.links(key, true);
                    self.cells.insert(key, (mask, true));
                }
            }
        }
        self.cells.retain(|key, (_, seen)| {
            if !std::mem::take(seen) {
                self.removed.push(*key);
                return false;
            }
            true
        });
        while let Some(key) = self.removed.pop() {
            self.links(key, false);
        }
    }

    pub fn pose(&self, config: &VisualConfig, entity: &Entity) -> Option<VisualPose> {
        if entity.blueprint_pending {
            return None;
        }
        let connection = config
            .definition(entity.template_id)?
            .connectivity
            .as_ref()?;
        let mask = self.cells.get(&(connection.group_id, cell(entity)))?.0;
        let stage = entity
            .health
            .and_then(|health| stage_from_health(health.current, health.maximum, connection.stages))
            .unwrap_or(0);
        Some(VisualPose::Connectivity {
            index: stage * 16 + mask,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::visuals::SceneVisuals;
    use crate::{Camera, sprite::pick, terrain::TerrainIndex};
    use engine_assets::{ArchiveSource, AssetError, SharedBytes};
    use engine_render_proto::{Gauge, Handle};
    use engine_schema::compile_ini;
    use std::sync::Arc;

    fn poses(config: &VisualConfig, frame: &RenderFramePacket) -> Vec<Option<VisualPose>> {
        let mut index = Index::default();
        index.update(config, frame);
        frame
            .entities
            .iter()
            .map(|entity| index.pose(config, entity))
            .collect()
    }

    fn entity(id: u64, template: u32, x: i64, y: i64) -> Entity {
        Entity {
            handle: Handle(id),
            x: x << 32,
            y: y << 32,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: template,
            blueprint_pending: false,
            health: Some(Gauge {
                current: 100,
                maximum: 100,
            }),
            turret_facing: None,
            teleport_seq: None,
        }
    }

    #[test]
    fn every_mask_and_recomputed_damage_use_live_same_group_footprints() {
        let rules = compile_ini(
            "r",
            "[Entity:Wall]\n[Entity:Other]\n[Entity:Neighbor]\nFootprint=Offset(0,0)\n",
        )
        .unwrap();
        let wall = rules.symbols.template("Wall").unwrap().0;
        let other = rules.symbols.template("Other").unwrap().0;
        let neighbor = rules.symbols.template("Neighbor").unwrap().0;
        let visual = "[Visual:Wall]\nKind=SHP\nImage=w.shp\nPalette=p.pal\nConnectivity.Group=A\nConnectivity.DamageStages=3\n[Visual:Other]\nKind=SHP\nImage=w.shp\nPalette=p.pal\nConnectivity.Group=B\n[Visual:Neighbor]\nKind=SHP\nImage=w.shp\nPalette=p.pal\nConnectivity.Group=A\nConnectivity.DamageStages=3\n";
        let config = VisualConfig::compile("v", visual, &rules.rules, &rules.symbols).unwrap();
        let directions = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        for mask in 0..16 {
            let mut frame = RenderFramePacket {
                entities: vec![entity(1, wall, -3, -3)],
                ..Default::default()
            };
            for (bit, (dx, dy)) in directions.into_iter().enumerate() {
                if mask & (1 << bit) != 0 {
                    frame
                        .entities
                        .push(entity(bit as u64 + 2, wall, -3 + dx, -3 + dy));
                }
            }
            assert_eq!(
                poses(&config, &frame)[0],
                Some(VisualPose::Connectivity { index: mask })
            );
            frame.entities[0].health.as_mut().unwrap().current = 66;
            assert_eq!(
                poses(&config, &frame)[0],
                Some(VisualPose::Connectivity { index: 16 + mask })
            );
            frame.entities[0].health.as_mut().unwrap().current = 1;
            assert_eq!(
                poses(&config, &frame)[0],
                Some(VisualPose::Connectivity { index: 32 + mask })
            );
        }
        let mut frame = RenderFramePacket {
            entities: vec![
                entity(1, wall, 0, 0),
                entity(2, neighbor, 1, 0),
                entity(3, other, 0, -1),
            ],
            ..Default::default()
        };
        assert_eq!(
            poses(&config, &frame)[0],
            Some(VisualPose::Connectivity { index: 2 })
        );
        frame.entities.remove(1);
        assert_eq!(
            poses(&config, &frame)[0],
            Some(VisualPose::Connectivity { index: 0 })
        );
        frame.entities[1].template_id = wall;
        frame.entities[1].blueprint_pending = true;
        assert_eq!(
            poses(&config, &frame)[0],
            Some(VisualPose::Connectivity { index: 0 })
        );
    }

    struct Source(bool);
    impl ArchiveSource for Source {
        fn read(&self, name: &str, _max: usize) -> Result<Option<SharedBytes>, AssetError> {
            if !self.0 {
                return Ok(None);
            }
            let data = if name == "p.pal" {
                (0..768).map(|index| ((index / 3) % 64) as u8).collect()
            } else if name == "w.shp" {
                let mut bytes = Vec::new();
                for value in [0_u16, 1, 1, 48] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                for frame in 0..48_u32 {
                    for value in [0_u16, 0, 1, 1] {
                        bytes.extend_from_slice(&value.to_le_bytes());
                    }
                    bytes.extend_from_slice(&[0; 12]);
                    bytes.extend_from_slice(&(8 + 48 * 24 + frame).to_le_bytes());
                }
                bytes.extend(1_u8..=48);
                bytes
            } else {
                return Ok(None);
            };
            Ok(Some(Arc::<[u8]>::from(data).into()))
        }
    }

    #[test]
    fn rendered_connection_frame_is_also_the_pickable_entity_and_falls_back() {
        let rules = compile_ini("r", "[Entity:Wall]\n").unwrap();
        let wall = rules.symbols.template("Wall").unwrap().0;
        let ini = "[Visual:Wall]\nKind=SHP\nImage=w.shp\nPalette=p.pal\nOptional=yes\nConnectivity.Group=A\nConnectivity.DamageStages=3\n";
        let config = VisualConfig::compile("v", ini, &rules.rules, &rules.symbols).unwrap();
        let mut frame = RenderFramePacket {
            entities: vec![entity(1, wall, 0, 0), entity(2, wall, 1, 0)],
            ..Default::default()
        };
        let mut scene = SceneVisuals::load(config.clone(), &Source(true), None).unwrap();
        scene.update(&frame, &[], &[]).unwrap();
        assert_eq!(scene.sprites.instances.len(), 2);
        let joined = scene.sprites.instances[0].frame.clone();
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [20.0; 2],
        };
        let terrain = TerrainIndex::new(&Default::default());
        assert_eq!(
            pick(&camera, &terrain, &scene.sprites, [10.5, 10.5]),
            Some(Handle(1))
        );
        frame.entities.pop();
        scene.update(&frame, &[], &[]).unwrap();
        assert_ne!(joined.rgba(), scene.sprites.instances[0].frame.rgba());
        assert_eq!(
            pick(&camera, &terrain, &scene.sprites, [10.5, 10.5]),
            Some(Handle(1))
        );

        frame.entities.push(entity(3, wall, 1, 0));
        scene.update(&frame, &[], &[]).unwrap();
        assert_eq!(joined.rgba(), scene.sprites.instances[0].frame.rgba());
        frame.entities[1].surface_id = 1;
        scene.update(&frame, &[], &[]).unwrap();
        assert_ne!(joined.rgba(), scene.sprites.instances[0].frame.rgba());
        frame.entities.pop();

        let mut fallback = SceneVisuals::load(config, &Source(false), None).unwrap();
        fallback.update(&frame, &[], &[]).unwrap();
        assert_eq!(fallback.authored_sprites, 0);
        assert_eq!(fallback.sprites.instances.len(), 1);
        let marker = &fallback.sprites.instances[0].frame;
        let pixel = marker
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .position(|pixel| pixel[3] != 0)
            .unwrap();
        let screen = [
            10.5 + marker.offset_x as f32 + (pixel % marker.width as usize) as f32,
            10.5 + marker.offset_y as f32 + (pixel / marker.width as usize) as f32,
        ];
        assert_eq!(
            pick(&camera, &terrain, &fallback.sprites, screen),
            Some(Handle(1))
        );
    }
}
