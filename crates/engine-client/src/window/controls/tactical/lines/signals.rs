// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Draw only the geometry released by the observer's active receivers.
//! No lookup of off-screen entities, their identities, or simulation orders.
use super::*;
use crate::{
    geometry::{OverlayTexture, clip_distances},
    window::visuals::{SceneVisuals, world},
};
use engine_render_proto::{SensorContact, fx::Point};

fn screen(camera: &Camera, p: Point) -> [f32; 2] {
    let [x, y, z] = world(p);
    camera.screen(project(x, y, z)).map(f32::round)
}

fn pulse(color: [u8; 3], ms: u64, period: u16) -> [u8; 3] {
    let period = u64::from(period);
    let phase = (ms % period) * 4;
    let mix = phase.min((period * 2).saturating_sub(phase));
    color.map(|c| c + (u64::from(255 - c) * mix / period) as u8)
}

pub(super) fn append(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    hud: &Hud<'_>,
    scene: &SceneVisuals,
) {
    let frame = hud.frame;
    if frame.sensor_contacts.is_empty()
        || frame.observer != Some(LOCAL_HOUSE.0)
        || frame
            .fog
            .as_ref()
            .is_some_and(|fog| fog.observer != LOCAL_HOUSE.0)
    {
        return;
    }
    let ms = scene.presentation_ms(frame.frame);
    let mut vertices = Vec::new();
    let mut markers = 0;
    for &contact in frame.sensor_contacts.iter() {
        if vertices.len() + markers * 6 + 12 > MAX_WORLD_EFFECT_VERTICES {
            break;
        }
        match contact {
            SensorContact::Line { from, to, house } => {
                if house == LOCAL_HOUSE.0 {
                    continue;
                }
                let color = scene
                    .config()
                    .and_then(|c| c.representative_color(house))
                    .unwrap_or(hud.style.attacks);
                dashes(
                    &mut vertices,
                    camera,
                    hud,
                    [screen(camera, from), screen(camera, to)],
                    color,
                    ms,
                    MAX_WORLD_EFFECT_VERTICES - markers * 6,
                );
            }
            SensorContact::Impact(end) => {
                let Some(clip) = &hud.style.impact_warning else {
                    continue;
                };
                let index = clip.start
                    + ((frame.frame / u64::from(clip.ticks)) % u64::from(clip.frames)) as u16;
                let Some(image) = scene.overlay_frame(&clip.art, index) else {
                    continue;
                };
                let [x, y] = screen(camera, end);
                let (w, h) = (image.width as f32, image.height as f32);
                let x = x - (w / 2.).floor();
                let y = y - (h / 2.).floor();
                let [l, t, r, b] = hud.clip;
                if x + w <= l || y + h <= t || x >= r || y >= b {
                    continue;
                }
                let [l, t] = camera.world([x, y]);
                let [r, b] = camera.world([x + w, y + h]);
                geometry.append_texture(OverlayTexture {
                    frame: image.clone(),
                    rect: [l, t, r, b],
                    uv: [0., 0., 1., 1.],
                });
                markers += 1;
            }
        }
    }
    geometry.append_overlay(&vertices);
}

fn dashes(
    out: &mut Vec<Vertex>,
    camera: &Camera,
    hud: &Hud<'_>,
    [a, b]: [[f32; 2]; 2],
    color: [u8; 3],
    ms: u64,
    limit: usize,
) {
    let style = hud.style;
    let Some(pattern) = style.signal_line else {
        return;
    };
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dy);
    if len < 1. {
        return;
    }
    let unit = [dx / len, dy / len];
    let [l, t, r, bottom] = hud.clip;
    let margin = f32::from(style.endpoint.max(style.width));
    let Some((first, last)) = clip_distances(a, unit, len, [l, t], [r, bottom], margin) else {
        return;
    };
    endpoints(out, camera, a, b, rgba(color), style);
    let period = u64::from(pattern.dash + pattern.gap);
    let phase = (ms / u64::from(pattern.step_ms) % period) as f32;
    let mut at = first - (first - phase).rem_euclid(period as f32);
    let tint = rgba(pulse(color, ms, pattern.pulse_ms));
    let point = |d: f32| camera.world([a[0] + unit[0] * d, a[1] + unit[1] * d]);
    for _ in 0..=((limit - out.len()) / 6) {
        if at >= last || out.len() + 6 > limit {
            break;
        }
        let start = at.max(first);
        let end = (at + f32::from(pattern.dash)).min(last);
        if end > start {
            line(
                out,
                point(start),
                point(end),
                f32::from(style.width) / camera.zoom,
                tint,
            );
        }
        at += period as f32;
    }
}
