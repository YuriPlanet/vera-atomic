// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Wall-clock pacing and observation-only interpolation.
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use engine_render_proto::{Entity, Handle, RenderFramePacket};

use super::can_interpolate;
use crate::sprite::SpriteScene;

pub const RATES: [u32; 6] = [10, 12, 15, 20, 30, 60];
pub const REDRAW_INTERVAL: Duration = Duration::from_millis(16);

pub fn tick_interval(tps: u32) -> Option<Duration> {
    RATES
        .contains(&tps)
        .then(|| Duration::from_secs_f64(1.0 / f64::from(tps)))
}

/// Advance on the existing schedule; bound catch-up after long stalls.
pub fn advance_deadline(
    deadline: std::time::Instant,
    now: std::time::Instant,
    period: Duration,
) -> std::time::Instant {
    let next = deadline + period;
    if now.saturating_duration_since(next) > period * 3 {
        now + period
    } else {
        next
    }
}

pub fn alpha(now: std::time::Instant, next_tick: std::time::Instant, period: Duration) -> f32 {
    if period.is_zero() {
        return 1.0;
    }
    (1.0 - next_tick.saturating_duration_since(now).as_secs_f64() / period.as_secs_f64())
        .clamp(0.0, 1.0) as f32
}

/// Scroll only while the pointer is inside the drawable viewport.
pub fn edge_direction(pointer: [f32; 2], size: [f32; 2]) -> [f32; 2] {
    if pointer[0] < 0.0 || pointer[1] < 0.0 || pointer[0] >= size[0] || pointer[1] >= size[1] {
        return [0.0, 0.0];
    }
    std::array::from_fn(|i| {
        if pointer[i] < 12.0 {
            -1.0
        } else if pointer[i] >= size[i] - 12.0 {
            1.0
        } else {
            0.0
        }
    })
}

/// Nonfinite display fractions snap to the current observation.
pub fn display_alpha(alpha: f32) -> f32 {
    if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// Interpolate the shortest unsigned-turn arc; half turns resolve consistently.
pub fn short_arc(previous: u16, current: u16, alpha: f32) -> u16 {
    let alpha = display_alpha(alpha);
    let delta = i32::from(current.wrapping_sub(previous) as i16);
    previous.wrapping_add((delta as f32 * alpha).round() as i32 as u16)
}

fn coordinate(old: i64, new: i64, alpha: f32) -> i64 {
    if alpha == 0.0 {
        return old;
    }
    if alpha == 1.0 {
        return new;
    }
    (old as f64 + (new as f64 - old as f64) * f64::from(alpha)).round() as i64
}

/// Snapshot interpolation never changes logical state or crosses an observation gap.
pub fn interpolate(
    previous: &RenderFramePacket,
    current: &RenderFramePacket,
    sprites: &SpriteScene,
    alpha: f32,
) -> (RenderFramePacket, SpriteScene) {
    let (frame, sprites, _) = interpolate_for_display(previous, current, sprites, alpha);
    (frame, sprites)
}

pub(crate) fn interpolate_for_display(
    previous: &RenderFramePacket,
    current: &RenderFramePacket,
    sprites: &SpriteScene,
    alpha: f32,
) -> (RenderFramePacket, SpriteScene, HashSet<Handle>) {
    let mut frame = current.clone();
    let mut sprites = sprites.clone();
    let mut snapped = HashSet::new();
    if previous.frame.checked_add(1) != Some(current.frame)
        || previous.observer != current.observer
        || current
            .fog
            .as_ref()
            .is_some_and(|fog| current.observer != Some(fog.observer))
    {
        return (frame, sprites, snapped);
    }
    let alpha = display_alpha(alpha);
    if alpha == 1.0 {
        return (frame, sprites, snapped);
    }
    let old: HashMap<Handle, &Entity> = previous.entities.iter().map(|e| (e.handle, e)).collect();
    let mut offsets = HashMap::with_capacity(frame.entities.len());
    for entity in &mut frame.entities {
        if let Some(prior) = old.get(&entity.handle).filter(|prior| {
            prior.template_id == entity.template_id && can_interpolate(prior, entity)
        }) {
            let original = [entity.x, entity.y, entity.z];
            let candidate = [
                coordinate(prior.x, entity.x, alpha),
                coordinate(prior.y, entity.y, alpha),
                coordinate(prior.z, entity.z, alpha),
            ];
            if let Some(fog) = &current.fog {
                let allied = entity
                    .identity
                    .known_house()
                    .and_then(|house| 1_u32.checked_shl(house))
                    .is_some_and(|bit| fog.allied_houses & bit != 0);
                let cell = [(candidate[0] >> 32) as i32, (candidate[1] >> 32) as i32];
                let old_cell = [(prior.x >> 32) as i32, (prior.y >> 32) as i32];
                if !allied
                    && (fog.get(old_cell[0], old_cell[1])
                        != engine_render_proto::fog::FogCell::Visible
                        || fog.get(cell[0], cell[1]) != engine_render_proto::fog::FogCell::Visible)
                {
                    snapped.insert(entity.handle);
                    continue;
                }
            }
            [entity.x, entity.y, entity.z] = candidate;
            entity.facing = short_arc(prior.facing, entity.facing, alpha);
            if let (Some(old), Some(current)) = (prior.turret_facing, entity.turret_facing) {
                entity.turret_facing = Some(short_arc(old, current, alpha));
            }
            let offset = [entity.x, entity.y, entity.z].map(|v| v as f64 / 4_294_967_296.0);
            let original = original.map(|v| v as f64 / 4_294_967_296.0);
            offsets.insert(
                entity.handle,
                (
                    std::array::from_fn::<_, 3, _>(|i| (offset[i] - original[i]) as f32),
                    entity.layer,
                ),
            );
        }
    }
    for sprite in &mut sprites.instances {
        if let Some((offset, layer)) = offsets.get(&sprite.entity) {
            for (axis, (position, delta)) in sprite.position.iter_mut().zip(offset).enumerate() {
                if axis == 2 && sprite.frame.darken() && *layer == engine_render_proto::Layer::Air {
                    continue;
                }
                *position += delta;
            }
        }
    }
    (frame, sprites, snapped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite::{SpriteFrame, SpriteInstance};
    use engine_render_proto::Layer;
    use std::{sync::Arc, time::Instant};

    fn entity(handle: u64, x: i64, seq: Option<u64>) -> Entity {
        Entity {
            handle: Handle(handle),
            x,
            y: x * 2,
            z: x * 3,
            layer: Layer::Air,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: seq,
        }
    }

    #[test]
    fn hostile_interpolation_snaps_out_of_hidden_cells_and_observer_switches() {
        use engine_render_proto::fog::{FogMode, FogView};
        let unit = 1_i64 << 32;
        let mut prior = entity(1, -unit / 2, Some(0));
        prior.identity = engine_render_proto::Identity::trusted(1);
        prior.y = 0;
        prior.facing = 0;
        let mut next = prior;
        next.x = unit / 2;
        next.facing = 16_384;
        let mut previous = RenderFramePacket {
            frame: 1,
            observer: Some(0),
            entities: vec![prior],
            ..Default::default()
        };
        let mut current = RenderFramePacket {
            frame: 2,
            observer: Some(0),
            entities: vec![next],
            fog: Some(FogView {
                observer: 0,
                allied_houses: 1,
                mode: FogMode::ShroudAndFog,
                min: [-1, 0],
                width: 4,
                height: 1,
                cells: vec![1, 2, 1, 2].into(),
            }),
            ..Default::default()
        };
        let image = Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![255; 4], vec![0.0]));
        let sprites = SpriteScene {
            instances: vec![SpriteInstance {
                entity: next.handle,
                frame: image,
                position: [0.5, 0.0, 0.0],
                opacity: 1.0,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: true,
                pickable: true,
                pick_through: false,
                band: Default::default(),
                depth_offset: 0.0,
                color_mask: [0; 3],
                ignore_fog: false,
            }],
        };
        let (shown, drawn, snapped) = interpolate_for_display(&previous, &current, &sprites, 0.0);
        assert_eq!(
            (shown.entities[0].x, shown.entities[0].facing),
            (next.x, next.facing)
        );
        assert_eq!(drawn.instances[0].position, sprites.instances[0].position);
        assert!(snapped.contains(&next.handle));
        let (public_shown, public_sprites) = interpolate(&previous, &current, &sprites, 0.0);
        assert_eq!(public_shown.entities[0].x, next.x);
        assert_eq!(
            public_sprites.instances[0].position,
            sprites.instances[0].position
        );
        let (late, _, snapped) = interpolate_for_display(&previous, &current, &sprites, 0.75);
        assert_eq!(
            late.entities[0].x, next.x,
            "old cell fogged: do not slide backward later in the tick"
        );
        assert!(snapped.contains(&next.handle));

        previous.entities[0].x = unit / 2;
        current.entities[0].x = 2 * unit + unit / 2;
        let (shown, _, snapped) = interpolate_for_display(&previous, &current, &sprites, 0.5);
        assert_eq!(
            shown.entities[0].x, current.entities[0].x,
            "hidden midpoint"
        );
        assert!(snapped.contains(&next.handle));

        previous.entities[0].identity = engine_render_proto::Identity::trusted(0);
        current.entities[0].identity = engine_render_proto::Identity::trusted(0);
        let (shown, _, snapped) = interpolate_for_display(&previous, &current, &sprites, 0.5);
        assert_eq!(
            shown.entities[0].x,
            unit + unit / 2,
            "allied observations interpolate normally"
        );
        assert!(snapped.is_empty());

        previous.observer = Some(1);
        let (shown, drawn, _) = interpolate_for_display(&previous, &current, &sprites, 0.0);
        assert_eq!(
            shown.entities[0].x, current.entities[0].x,
            "observer switch snaps even allies"
        );
        assert_eq!(drawn.instances[0].position, sprites.instances[0].position);
    }

    #[test]
    fn positions_only_interpolate_continuous_full_handles_and_sequences() {
        let old = RenderFramePacket {
            frame: 3,
            entities: vec![entity(1, 0, Some(1)), entity(2, 0, Some(1))],
            ..Default::default()
        };
        let now = RenderFramePacket {
            frame: 4,
            entities: vec![
                entity(1, 100, Some(1)),
                entity(2, 100, Some(2)),
                entity(3, 100, Some(1)),
            ],
            ..Default::default()
        };
        let (shown, _, _) = interpolate_for_display(&old, &now, &SpriteScene::default(), 0.5);
        assert_eq!(
            (
                shown.entities[0].x,
                shown.entities[0].y,
                shown.entities[0].z
            ),
            (50, 100, 150)
        );
        assert_eq!(shown.entities[1].x, 100);
        assert_eq!(shown.entities[2].x, 100);
        let (gap, _, _) = interpolate_for_display(
            &RenderFramePacket { frame: 1, ..old },
            &now,
            &SpriteScene::default(),
            0.5,
        );
        assert_eq!(gap.entities[0].x, 100);
    }

    #[test]
    fn sprites_follow_xyz_but_reused_slots_and_unknown_epochs_snap() {
        let unit = 1_i64 << 32;
        let old = RenderFramePacket {
            frame: 1,
            entities: vec![entity(1, 0, Some(0)), entity(2, 0, None)],
            ..Default::default()
        };
        let now = RenderFramePacket {
            frame: 2,
            entities: vec![
                entity(1, unit, Some(0)),
                entity(2, unit, None),
                entity((1_u64 << 32) | 1, unit, Some(0)),
            ],
            ..Default::default()
        };
        let image = Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![255; 4], vec![0.0]));
        let sprites = SpriteScene {
            instances: now
                .entities
                .iter()
                .map(|e| SpriteInstance {
                    entity: e.handle,
                    frame: image.clone(),
                    position: [1.0, 2.0, 3.0],
                    opacity: 1.0,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: true,
                    pickable: true,
                    pick_through: false,
                    band: Default::default(),
                    depth_offset: 0.0,
                    color_mask: [0; 3],
                    ignore_fog: false,
                })
                .collect(),
        };
        let (_, sprites, _) = interpolate_for_display(&old, &now, &sprites, 0.5);
        assert_eq!(sprites.instances[0].position, [0.5, 1.0, 1.5]);
        assert_eq!(sprites.instances[1].position, [1.0, 2.0, 3.0]);
        assert_eq!(sprites.instances[2].position, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn shadow_tracks_horizontal_motion_without_following_body_altitude() {
        let unit = 1_i64 << 32;
        let old = RenderFramePacket {
            frame: 1,
            entities: vec![entity(1, 0, Some(0))],
            ..Default::default()
        };
        let now = RenderFramePacket {
            frame: 2,
            entities: vec![entity(1, unit, Some(0))],
            ..Default::default()
        };
        let frame =
            Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![0, 0, 0, 255], vec![0.0]).with_darken());
        let scene = SpriteScene {
            instances: vec![SpriteInstance {
                entity: Handle(1),
                frame,
                position: [1.0, 2.0, 0.0],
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
        let (_, sprites, _) = interpolate_for_display(&old, &now, &scene, 0.5);
        assert_eq!(sprites.instances[0].position, [0.5, 1.0, 0.0]);
    }

    #[test]
    fn interpolation_shares_resource_snapshot_and_keeps_ground_decoration_fixed() {
        let mut old = RenderFramePacket {
            frame: 1,
            ..Default::default()
        };
        old.entities.push(entity(1, 0, Some(0)));
        let mut now = RenderFramePacket {
            frame: 2,
            ..Default::default()
        };
        now.entities.push(entity(1, 1_i64 << 32, Some(0)));
        now.resources = vec![engine_render_proto::ResourceCell {
            x: 0,
            y: 0,
            height: 0,
            resource: 0,
            amount: 1,
            capacity: 2,
        }]
        .into();
        let image = Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![255; 4], vec![0.0]));
        let scene = SpriteScene {
            instances: vec![SpriteInstance {
                entity: Handle(u64::MAX),
                frame: image,
                position: [0.5, 0.5, 0.0],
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
        let (interpolated, sprites, _) = interpolate_for_display(&old, &now, &scene, 0.5);
        assert!(Arc::ptr_eq(&interpolated.resources, &now.resources));
        assert_eq!(sprites.instances[0].position, [0.5, 0.5, 0.0]);
    }

    #[test]
    fn pace_catches_up_but_rebases_after_long_stall() {
        let base = Instant::now();
        let period = tick_interval(15).unwrap();
        assert_eq!(advance_deadline(base, base + period, period), base + period);
        assert_eq!(
            advance_deadline(base, base + period * 10, period),
            base + period * 11
        );
        assert_eq!(alpha(base, base + period, period), 0.0);
        assert_eq!(alpha(base + period, base + period, period), 1.0);
        assert!(tick_interval(25).is_none());
        assert_eq!(alpha(base, base, Duration::ZERO), 1.0);
    }

    #[test]
    fn edge_scroll_ignores_outside_and_center() {
        assert_eq!(edge_direction([0.0, 50.0], [100.0, 100.0]), [-1.0, 0.0]);
        assert_eq!(edge_direction([50.0, 50.0], [100.0, 100.0]), [0.0, 0.0]);
        assert_eq!(edge_direction([-1.0, 50.0], [100.0, 100.0]), [0.0, 0.0]);
    }

    #[test]
    fn orientation_interpolates_short_arcs_only_for_continuous_identities() {
        let mut prior = entity(1, 0, Some(7));
        prior.facing = 65_000;
        prior.turret_facing = Some(536);
        let mut next = entity(1, 100, Some(7));
        next.facing = 536;
        next.turret_facing = Some(65_000);
        let previous = RenderFramePacket {
            frame: 10,
            entities: vec![prior],
            ..Default::default()
        };
        let current = RenderFramePacket {
            frame: 11,
            entities: vec![next],
            ..Default::default()
        };
        let (shown, _, _) =
            interpolate_for_display(&previous, &current, &SpriteScene::default(), 0.5);
        assert_eq!(shown.entities[0].facing, 0);
        assert_eq!(shown.entities[0].turret_facing, Some(0));
        assert_eq!(current.entities[0].facing, 536);
        for rejected in [
            Entity {
                handle: Handle((1_u64 << 32) | 1),
                ..next
            },
            Entity {
                teleport_seq: Some(8),
                ..next
            },
            Entity {
                teleport_seq: None,
                ..next
            },
            Entity {
                template_id: 1,
                ..next
            },
        ] {
            let packet = RenderFramePacket {
                frame: 11,
                entities: vec![rejected],
                ..Default::default()
            };
            let (shown, _, _) =
                interpolate_for_display(&previous, &packet, &SpriteScene::default(), 0.5);
            assert_eq!(shown.entities[0].facing, rejected.facing);
            assert_eq!(shown.entities[0].turret_facing, rejected.turret_facing);
        }
        let gap = RenderFramePacket {
            frame: 12,
            ..current
        };
        let (shown, _, _) = interpolate_for_display(&previous, &gap, &SpriteScene::default(), 0.5);
        assert_eq!(shown.entities[0].facing, 536);
    }

    #[test]
    fn endpoints_keep_all_fixed_bits_and_nonfinite_alpha_snaps_to_current() {
        let mut prior = entity(1, 0, Some(0));
        let mut next = prior;
        prior.x = i64::MIN + 3;
        next.x = i64::MAX - 3;
        prior.facing = 100;
        next.facing = 500;
        let old = RenderFramePacket {
            frame: 1,
            entities: vec![prior],
            ..Default::default()
        };
        let now = RenderFramePacket {
            frame: 2,
            entities: vec![next],
            ..Default::default()
        };
        let (first, _, _) = interpolate_for_display(&old, &now, &SpriteScene::default(), 0.0);
        assert_eq!(first.entities[0].x, prior.x);
        for alpha in [1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let (shown, _, _) = interpolate_for_display(&old, &now, &SpriteScene::default(), alpha);
            assert_eq!(shown.entities[0].x, next.x);
            assert_eq!(shown.entities[0].facing, next.facing);
        }
        assert_eq!(short_arc(0, 32768, 0.5), 49152);
    }
}
