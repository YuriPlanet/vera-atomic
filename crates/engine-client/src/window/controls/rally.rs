// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One transient view of selected production destinations. No retained handles or orders.
use super::*;
use crate::{
    geometry::{Geometry, MAX_WORLD_EFFECT_VERTICES, Vertex},
    session::SessionHost,
    terrain::TerrainIndex,
    visuals::{RallyStyle, VisualConfig},
};
use engine_render_proto::{RenderFramePacket, fog::FogCell};
use engine_schema::{ActorSelector, DestinationSelector, EffectOp};

fn endpoint(host: &SessionHost, id: EntityId, origin: CellCoord) -> Option<CellCoord> {
    if let Some(cell) = host.sim().factory_rally_point(id) {
        return Some(cell);
    }
    let rules = host.rules();
    let def = &rules.templates()[host.sim().template(id)?.0 as usize];
    let mut offsets = def.abilities.iter().filter_map(|ability| {
        let a = &rules.abilities[ability.0 as usize];
        let queue = &rules.queue_managers[a.queue_manager?.0 as usize];
        a.eject_effect
            .contains(&EffectOp::MoveTo(
                ActorSelector::Child,
                DestinationSelector::RallyPoint,
            ))
            .then_some(queue.rally_offset)
    });
    let first = offsets.next()?;
    let (dx, dy) = first?;
    if offsets.any(|o| o != first) {
        return None;
    }
    Some(CellCoord {
        x: origin.x.checked_add(dx)?,
        y: origin.y.checked_add(dy)?,
    })
}

pub(super) fn rgba(rgb: [u8; 3]) -> [f32; 4] {
    let [r, g, b] = rgb.map(|v| {
        let c = f32::from(v) / 255.;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    [r, g, b, 1.]
}

pub fn append_rally_points(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    host: &SessionHost,
    terrain: &TerrainIndex,
    selected: &BTreeSet<Handle>,
    frame: &RenderFramePacket,
    config: Option<&VisualConfig>,
) {
    let Some((config, style)) = config.and_then(|c| Some((c, c.rally?))) else {
        return;
    };
    if selected.is_empty() || frame.observer.is_some_and(|owner| owner != LOCAL_HOUSE.0) {
        return;
    }
    let color = style
        .color
        .or_else(|| config.representative_color(LOCAL_HOUSE.0))
        .unwrap_or(style.fallback_color);
    let mut ink = Ink {
        style,
        color: rgba(color),
        outline: rgba(style.outline_color),
        vertices: vec![],
        fog: vec![],
    };
    for handle in selected {
        if ink.full() {
            break;
        }
        let Some(id) = EntityId::from_wire(handle.0) else {
            continue;
        };
        let sim = host.sim();
        if sim.owner(id) != Some(LOCAL_HOUSE) || sim.is_blueprint_pending(id) != Some(false) {
            continue;
        }
        let Some(pos) = sim.position(id) else {
            continue;
        };
        let origin = pos.cell_floor();
        let Some(target) = endpoint(host, id, origin) else {
            continue;
        };
        let visible = |c: CellCoord| {
            frame
                .fog
                .as_ref()
                .is_none_or(|f| f.get(c.x, c.y) == FogCell::Visible)
        };
        if !visible(origin) || !visible(target) || !terrain.is_walkable_cell(target.x, target.y) {
            continue;
        }
        let center = |c: CellCoord| [c.x as f32 + 0.5, c.y as f32 + 0.5];
        let mut a = center(origin);
        let footprint = &host.rules().templates()[sim.template(id).unwrap().0 as usize].footprint;
        if !footprint.is_empty() {
            for &(x, y) in footprint {
                a[0] += x as f32 / footprint.len() as f32;
                a[1] += y as f32 / footprint.len() as f32;
            }
        }
        let b = center(target);
        let mut start = crate::project_cell(origin.x, origin.y, terrain.height(origin.x, origin.y));
        let delta = crate::project(a[0] - center(origin)[0], a[1] - center(origin)[1], 0.);
        start[0] += delta[0];
        start[1] += delta[1];
        let end = crate::project_cell(target.x, target.y, terrain.height(target.x, target.y));
        ink.path(camera, [start, end], [a, b], frame.frame);
    }
    let base = geometry.vertices.len();
    geometry.append_overlay(&ink.vertices);
    if frame.fog.is_some() && !ink.vertices.is_empty() {
        geometry.fog_markers.resize(base, [0.; 3]);
        geometry.fog_markers.extend(ink.fog);
    }
}

struct Ink {
    style: RallyStyle,
    color: [f32; 4],
    outline: [f32; 4],
    vertices: Vec<Vertex>,
    fog: Vec<[f32; 3]>,
}
impl Ink {
    fn full(&self) -> bool {
        self.vertices.len() + 18 > MAX_WORLD_EFFECT_VERTICES
    }
    fn quad(&mut self, points: [[f32; 2]; 4], fog: [[f32; 2]; 2], color: [f32; 4]) {
        for i in [0, 1, 2, 0, 2, 3] {
            self.vertices.push(Vertex {
                position: points[i],
                color,
                depth: 0.,
            });
            let [x, y] = fog[usize::from(i == 1 || i == 2)];
            self.fog.push([x, y, 2.]);
        }
    }
    fn path(&mut self, camera: &Camera, [a, b]: [[f32; 2]; 2], cells: [[f32; 2]; 2], frame: u64) {
        let style = self.style;
        let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
        let length = dx.hypot(dy);
        let h = f32::from(style.flag_height);
        let w = f32::from(style.flag_width);
        let r = f32::from(style.pole_width) * 0.5;
        let [x, y] = b;
        let [sx, sy] = camera.screen(b);
        if sx + w * camera.zoom >= 0.
            && sx - r * camera.zoom <= camera.size[0]
            && sy >= 0.
            && sy - h * camera.zoom <= camera.size[1]
        {
            self.quad(
                [[x - r, y - h], [x + r, y - h], [x + r, y], [x - r, y]],
                [cells[1]; 2],
                self.color,
            );
            self.quad(
                [
                    [x + r, y - h],
                    [x + w, y - h * 0.75],
                    [x + w, y - h * 0.75],
                    [x + r, y - h * 0.5],
                ],
                [cells[1]; 2],
                self.color,
            );
        }
        if length < 1. {
            return;
        }
        let unit = [dx / length, dy / length];
        let width = f32::from(style.line_width);
        let shadow = f32::from(style.outline_width);
        let margin = width + shadow;
        // Clip the parameter interval before walking dashes on very long maps.
        let lo = camera.world([0.; 2]);
        let hi = camera.world(camera.size);
        let (mut first, mut last) = (0f32, length);
        for axis in 0..2 {
            let l = lo[axis] - margin - a[axis];
            let h = hi[axis] + margin - a[axis];
            if unit[axis] == 0. {
                if l > 0. || h < 0. {
                    return;
                }
                continue;
            }
            let (l, h) = (l / unit[axis], h / unit[axis]);
            first = first.max(l.min(h));
            last = last.min(l.max(h));
        }
        let dash = f32::from(style.dash_length);
        let period = u64::from(style.dash_length + style.gap_length);
        let phase = ((frame % period) * u64::from(style.phase_step) % period) as f32;
        let mut at = first - (first - phase).rem_euclid(period as f32);
        while at < last && !self.full() {
            let s = at.max(first);
            let t = (at + dash).min(last);
            if t > s {
                let fog = [s, t].map(|d| {
                    std::array::from_fn(|i| cells[0][i] + (cells[1][i] - cells[0][i]) * d / length)
                });
                let p = |d: f32, offset: f32| {
                    [
                        a[0] + unit[0] * d - unit[1] * offset,
                        a[1] + unit[1] * d + unit[0] * offset,
                    ]
                };
                for (from, to, color) in [
                    (width, width + shadow, self.outline),
                    (0., width, self.color),
                ] {
                    if to > from {
                        self.quad([p(s, from), p(t, from), p(t, to), p(s, to)], fog, color);
                    }
                }
            }
            let next = at + period as f32;
            if next <= at {
                break;
            }
            at = next;
        }
    }
}
