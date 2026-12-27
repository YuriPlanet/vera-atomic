// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only sinking: keeps a hull clipped by its first-frame waterline.
use super::*;
use crate::sprite::SpriteInstance;
use crate::visuals::{VisualAssets, VisualConfig, VisualPose, VoxelOverrides};
use engine_render_proto::fx::CueKind;

const MAX_SINKING: usize = 512;

struct Entry {
    handle: Handle,
    template: u32,
    snapshot: Entity,
    position: [f32; 3],
    started: u64,
    frames: u32,
    visible_rows: Option<u32>,
    cached: Option<(u32, std::sync::Arc<crate::sprite::SpriteFrame>)>,
}

#[derive(Default)]
pub(super) struct Sinking {
    entries: Vec<Entry>,
}

impl Sinking {
    pub fn reset(&mut self) {
        self.entries.clear();
    }

    pub fn copy_from(&mut self, previous: &Self) {
        self.entries = previous
            .entries
            .iter()
            .map(|entry| Entry {
                handle: entry.handle,
                template: entry.template,
                snapshot: entry.snapshot,
                position: entry.position,
                started: entry.started,
                frames: entry.frames,
                visible_rows: entry.visible_rows,
                cached: None,
            })
            .collect();
    }

    /// Record the first frame of a sinking entity generation. Repeated cues for
    /// the same handle keep the original waterline and start frame.
    pub fn observe(
        &mut self,
        config: &VisualConfig,
        cue: &Cue,
        snapshot: Option<Entity>,
        now: u64,
    ) {
        let CueKind::EntityDestroyed {
            entity,
            template,
            pose: Some(pose),
            ..
        } = cue.kind
        else {
            return;
        };
        let Some(def) = config.definition(template) else {
            return;
        };
        if def.sink_frames == 0 || self.entries.iter().any(|entry| entry.handle == entity) {
            return;
        }
        if self.entries.len() >= MAX_SINKING {
            return;
        }
        let mut snapshot = snapshot.unwrap_or(Entity {
            handle: entity,
            x: pose.position.x,
            y: pose.position.y,
            z: pose.position.z,
            layer: pose.layer,
            surface_id: pose.surface_id,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: template,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        });
        snapshot.handle = entity;
        snapshot.template_id = template;
        snapshot.x = pose.position.x;
        snapshot.y = pose.position.y;
        snapshot.z = pose.position.z;
        snapshot.layer = pose.layer;
        snapshot.surface_id = pose.surface_id;
        self.entries.push(Entry {
            handle: entity,
            template,
            snapshot,
            position: world(pose.position),
            started: now,
            frames: def.sink_frames,
            visible_rows: None,
            cached: None,
        });
    }

    /// Append clipped sprites and retire completed sinkings.
    #[allow(clippy::too_many_arguments)]
    pub fn append(
        &mut self,
        config: &VisualConfig,
        assets: &mut VisualAssets,
        sprites: &mut SpriteScene,
        now: u64,
    ) -> Result<(), crate::visuals::VisualError> {
        let mut index = 0;
        while index < self.entries.len() {
            let entry = &mut self.entries[index];
            let elapsed = now.saturating_sub(entry.started);
            if elapsed >= u64::from(entry.frames) {
                self.entries.remove(index);
                continue;
            }
            if config.definition(entry.template).is_none() {
                self.entries.remove(index);
                continue;
            }
            let resolved = assets.resolve_frame_with_voxel(
                config,
                &entry.snapshot,
                VisualPose::Idle { elapsed_frames: 0 },
                None,
                false,
                VoxelOverrides::default(),
            )?;
            let base = resolved.frame;
            let initial = *entry.visible_rows.get_or_insert_with(|| {
                let below = -base.offset_y;
                below.clamp(0, base.height as i32) as u32
            });
            let remaining = u64::from(entry.frames) - elapsed;
            let rows = u32::try_from(u64::from(initial) * remaining / u64::from(entry.frames))
                .unwrap_or(0);
            if rows == 0 {
                self.entries.remove(index);
                continue;
            }
            let frame = match &entry.cached {
                Some((cached_rows, frame)) if *cached_rows == rows => std::sync::Arc::clone(frame),
                _ => {
                    let mut hull = base.clipped(rows);
                    // Keep the cut stationary as the hull slides below it.
                    hull.offset_y += (initial - rows) as i32;
                    let frame = std::sync::Arc::new(hull);
                    entry.cached = Some((rows, std::sync::Arc::clone(&frame)));
                    frame
                }
            };
            sprites.instances.push(SpriteInstance {
                entity: entry.handle,
                frame,
                position: entry.position,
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
            });
            index += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visuals::VisualConfig;
    use engine_render_proto::fx::Pose;
    use engine_render_proto::{Handle, Layer};
    use engine_schema::compile_ini;

    fn config() -> VisualConfig {
        let compiled = compile_ini("navy.ini", "[Entity:Boat]\n").unwrap();
        VisualConfig::compile(
            "navy-visuals.ini",
            "[Visual:Boat]\nKind=SHP\nImage=boat.shp\nPalette=unit.pal\nSinkFrames=4\n",
            &compiled.rules,
            &compiled.symbols,
        )
        .unwrap()
    }

    fn cue(handle: Handle, template: u32, frame: u64) -> Cue {
        Cue {
            frame,
            sequence: 0,
            kind: CueKind::EntityDestroyed {
                contact_source: None,
                ability: None,
                entity: handle,
                template,
                pose: Some(Pose {
                    position: engine_render_proto::fx::Point {
                        x: 1 << 31,
                        y: 1 << 31,
                        z: 0,
                    },
                    layer: Layer::Ground,
                    surface_id: 0,
                }),
                warhead: None,
            },
        }
    }

    #[test]
    fn first_frame_waterline_is_kept_per_generation_and_clips_progressively() {
        let cfg = config();
        let mut sinking = Sinking::default();
        let first = Handle(0x1_0000_0001);
        let second = Handle(0x2_0000_0001);
        sinking.observe(&cfg, &cue(first, 0, 10), None, 10);
        // A repeated cue cannot reset the first-frame waterline.
        sinking.observe(&cfg, &cue(first, 0, 20), None, 20);
        assert_eq!(sinking.entries.len(), 1);
        assert_eq!(sinking.entries[0].started, 10);
        // Same slot, newer generation records an independent waterline history.
        sinking.observe(&cfg, &cue(second, 0, 15), None, 15);
        assert_eq!(sinking.entries.len(), 2);
        // Frame rows shrink monotonically; the source image is untouched.
        let frame = std::sync::Arc::new(crate::sprite::SpriteFrame::new(
            2,
            10,
            0,
            -5,
            vec![255; 80],
            vec![0.0; 20],
        ));
        let full = frame.rgba();
        let clipped = frame.clipped(4);
        assert_eq!(&clipped.rgba()[..32], &full[..32]);
        assert!(
            clipped.rgba()[32..]
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 0)
        );
        assert!(full.iter().all(|&a| a == 255), "source frame unchanged");
    }
}
