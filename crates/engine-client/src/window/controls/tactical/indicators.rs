// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local bounded overlays, fed only by successful commits.
use super::*;
use crate::geometry::{Geometry, MAX_WORLD_EFFECT_VERTICES, line};
use engine_sim::CounterReceipt;

pub(super) struct Amount {
    source: Handle,
    counter: u32,
    created: u64,
    displayed: u64,
    delta: i128,
    anchor: [f32; 2],
    cell: [i32; 2],
}
impl Feedback {
    pub(in crate::window) fn receipts(
        &mut self,
        style: &TacticalStyle,
        frame: &RenderFramePacket,
        items: &[CounterReceipt],
    ) {
        if frame.observer.is_some_and(|h| h != LOCAL_HOUSE.0) || style.receipts.is_empty() {
            self.amounts.clear();
            return;
        }
        if self.amounts.is_empty() && items.is_empty() {
            return;
        }
        let allowed = frame
            .entities
            .iter()
            .filter(|e| {
                e.house == LOCAL_HOUSE.0
                    && style.receipts.contains_key(&e.template_id)
                    && disclosed(frame, e)
            })
            .map(|e| (e.handle, e.template_id))
            .collect::<HashMap<_, _>>();
        self.amounts.retain(|a| {
            allowed.contains_key(&a.source)
                && frame.frame >= a.created
                && a.displayed < style.lifetime
        });
        for item in items {
            if item.house != LOCAL_HOUSE {
                continue;
            }
            let source = Handle(item.source.to_wire());
            let Some(template) = allowed.get(&source) else {
                continue;
            };
            let (counter, events) = &style.receipts[template];
            if *counter != item.counter.0 || !events.contains(&item.event.0) {
                continue;
            }
            let pos = item.pose.position;
            let cell = [
                (pos.x.to_bits() >> 32) as i32,
                (pos.y.to_bits() >> 32) as i32,
            ];
            if frame
                .fog
                .as_ref()
                .is_some_and(|f| f.get(cell[0], cell[1]) != FogCell::Visible)
            {
                continue;
            }
            if let Some(entry) = self.amounts.iter_mut().rev().find(|a| {
                a.source == source
                    && a.counter == *counter
                    && frame.frame - a.created < style.combine
            }) {
                entry.delta += i128::from(item.delta);
                continue;
            }
            if self.amounts.len() == 256 {
                self.amounts.pop_front();
            }
            let [x, y, z] =
                [pos.x, pos.y, item.pose.z].map(|q| (q.to_bits() as f64 / crate::Q32) as f32);
            self.amounts.push_back(Amount {
                source,
                counter: *counter,
                created: frame.frame,
                displayed: 0,
                delta: i128::from(item.delta),
                anchor: crate::project(x, y, z),
                cell,
            });
        }
    }

    pub(in crate::window) fn advance_amounts(&mut self) {
        for amount in &mut self.amounts {
            amount.displayed = amount.displayed.saturating_add(1);
        }
    }
    pub(in crate::window) fn append_amounts(&self, hud: &mut Hud<'_>, camera: &Camera) {
        for a in &self.amounts {
            if hud.hidden.contains(&a.source)
                || a.delta == 0
                || hud
                    .frame
                    .fog
                    .as_ref()
                    .is_some_and(|f| f.get(a.cell[0], a.cell[1]) != FogCell::Visible)
            {
                continue;
            }
            let age = a.displayed;
            if age >= hud.style.lifetime {
                continue;
            }
            let (sign, col) = if a.delta > 0 {
                ("+", hud.style.positive)
            } else {
                ("-", hud.style.negative)
            };
            let label = format!("{sign}${}", a.delta.abs());
            let [x, y] = camera.screen(a.anchor);
            hud.label(
                [
                    x - measure_scaled_text(&label, 1.) * 0.5,
                    y - 16. - age as f32,
                ],
                &label,
                rgba(col),
                1.,
            );
        }
    }
}
impl Hud<'_> {
    pub(in crate::window) fn append_ranges(
        &self,
        geo: &mut Geometry<'_>,
        view: (&Camera, &crate::terrain::TerrainIndex),
        selected: &BTreeSet<Handle>,
        aiming: bool,
        preview: Option<(Handle, [f32; 2])>,
        rgb: [u8; 3],
    ) {
        let (camera, terrain) = view;
        if self.style.rings.is_empty() || (selected.is_empty() && preview.is_none()) {
            return;
        }
        let mut vertices = Vec::new();
        let phase = (self.frame.frame % 120) as f32 / 120.;
        for e in &self.frame.entities {
            let Some(rule) = self.style.rings.get(&e.template_id) else {
                continue;
            };
            if e.house != LOCAL_HOUSE.0 || self.frame.observer.is_some_and(|h| h != LOCAL_HOUSE.0) {
                continue;
            }
            let [x, y] = if let Some((_, point)) = preview
                .filter(|(id, _)| *id == e.handle && e.blueprint_pending && rule.trigger & 2 != 0)
            {
                point
            } else if selected.contains(&e.handle)
                && disclosed(self.frame, e)
                && !self.hidden.contains(&e.handle)
                && (rule.trigger & 1 != 0 || aiming && rule.trigger & 4 != 0)
            {
                crate::entity_xy(e)
            } else {
                continue;
            };
            let ground = |[u, v]: [f32; 2]| {
                terrain
                    .ground_height([u, v])
                    .map(|h| crate::project(u, v, h))
            };
            let Some(center) = ground([x, y]) else {
                continue;
            };
            let [cx, cy] = camera.screen(center);
            let r = rule.radius * std::f32::consts::SQRT_2 * crate::HALF_WIDTH;
            if cx + r * camera.zoom < 0.
                || cy + r * camera.zoom < 0.
                || cx - r * camera.zoom > camera.size[0]
                || cy - r * camera.zoom > camera.size[1]
            {
                continue;
            }
            let point = |t: f32, scale: f32| {
                let (s, c) = (t * std::f32::consts::TAU).sin_cos();
                let k = rule.radius * scale * std::f32::consts::FRAC_1_SQRT_2;
                ground([x + k * (s + c), y + k * (s - c)])
            };
            if vertices.len() + 96 * 6 * 3 > MAX_WORLD_EFFECT_VERTICES {
                break;
            }
            let mut col = rgba(rgb);
            for scale in [1., phase, (phase + 0.5) % 1.] {
                if rule.sweep && scale != 1. {
                    break;
                }
                col[3] = if scale == 1. { 0.85 } else { 1. - scale };
                for j in 0..96 {
                    if let (Some(from), Some(to)) = (
                        point(j as f32 / 96., scale),
                        point((j + 1) as f32 / 96., scale),
                    ) {
                        line(&mut vertices, from, to, 1. / camera.zoom, col);
                    }
                }
            }
            if rule.sweep
                && let Some(end) = point(phase, 1.)
            {
                line(&mut vertices, center, end, 1. / camera.zoom, col);
            }
        }
        geo.append_overlay(&vertices);
    }
}
