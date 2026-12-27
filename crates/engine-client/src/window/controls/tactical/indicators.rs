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
                e.identity.controlled_by(LOCAL_HOUSE.0)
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
pub(in crate::window) struct RangeContext<'a> {
    pub config: &'a crate::visuals::VisualConfig,
    pub sim: &'a engine_sim::Sim,
    pub examined: Option<engine_render_proto::ObservedKey>,
}

impl RangeContext<'_> {
    fn centered(&self, e: &Entity, [x, y]: [f32; 2]) -> [f32; 2] {
        let Some(id) = engine_sim::EntityId::from_wire(e.handle.0) else {
            return [x, y];
        };
        let [dx, dy] = crate::window::visuals::center_delta(self.sim, id);
        [x + dx, y + dy]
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
        ctx: RangeContext<'_>,
    ) {
        let (camera, terrain) = view;
        let examined = ctx
            .examined
            .filter(|_| self.style.inspect_ranges && selected.is_empty() && preview.is_none());
        if self.style.rings.is_empty()
            || (selected.is_empty() && preview.is_none() && examined.is_none())
            || self.frame.observer.is_some_and(|h| h != LOCAL_HOUSE.0)
        {
            return;
        }
        let visible = |e: &Entity| {
            e.identity.identified()
                && disclosed(self.frame, e)
                && !self.hidden.contains(&e.handle)
                && !self.style.range_disabled.is_some_and(|tag| {
                    engine_sim::EntityId::from_wire(e.handle.0)
                        .is_some_and(|id| ctx.sim.has_tag(engine_sim::ScopeTarget::Entity(id), tag))
                })
        };
        // Only the observed, controlled plan and same-template neighbours participate.
        let plan = preview.and_then(|(id, p)| {
            let e = self.frame.entities.iter().find(|e| {
                e.handle == id && e.blueprint_pending && e.identity.controlled_by(LOCAL_HOUSE.0)
            })?;
            let rule = self
                .style
                .rings
                .get(&e.template_id)
                .filter(|r| r.trigger & 2 != 0)?;
            let center = ctx.centered(e, p);
            Some((e, center, rule.radius * 2.))
        });
        let distance = |e: &Entity| {
            let (owner, center, diameter) = plan?;
            if owner.template_id != e.template_id
                || !e.identity.controlled_by(LOCAL_HOUSE.0)
                || !visible(e)
            {
                return None;
            }
            let [x, y] = ctx.centered(e, crate::entity_xy(e));
            // The preview compares whole cell distances, including all ties in the nearest band.
            let dx = x.floor() - center[0].floor();
            let dy = y.floor() - center[1].floor();
            let cells = (dx * dx + dy * dy).sqrt().floor();
            (cells <= diameter).then_some(cells)
        };
        let nearest = plan.and_then(|_| {
            self.frame
                .entities
                .iter()
                .filter_map(distance)
                .reduce(f32::min)
        });
        let mut vertices = Vec::new();
        let phase = (self.frame.frame % 120) as f32 / 120.;
        for e in &self.frame.entities {
            let Some(rule) = self.style.rings.get(&e.template_id) else {
                continue;
            };
            let owned = e.identity.controlled_by(LOCAL_HOUSE.0);
            let requested = if owned {
                selected.contains(&e.handle)
                    && (rule.trigger & 1 != 0 || aiming && rule.trigger & 4 != 0)
            } else {
                examined == Some(e.observed_key()) && rule.trigger & 1 != 0
            };
            let [x, y] = if let Some((_, p, _)) = plan.filter(|(b, _, _)| e.handle == b.handle) {
                p
            } else if (requested && visible(e)) || (nearest.is_some() && distance(e) == nearest) {
                ctx.centered(e, crate::entity_xy(e))
            } else {
                continue;
            };
            let rgb = e
                .identity
                .known_house()
                .and_then(|owner| ctx.config.representative_color(owner))
                .unwrap_or(self.style.moves);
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
