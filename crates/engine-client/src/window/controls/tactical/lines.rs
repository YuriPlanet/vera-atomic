// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Project only active, committed orders. Never query hidden aim targets.
use super::*;
use crate::{
    geometry::{Geometry, MAX_WORLD_EFFECT_VERTICES, Vertex, line, polygon},
    project, project_cell, project_entity,
    terrain::TerrainIndex,
};
use engine_render_proto::AimTarget;
use engine_sim::{EntityId, Sim};

pub(in crate::window) struct Orders<'a> {
    pub sim: &'a Sim,
    pub terrain: &'a TerrainIndex,
    pub selection: &'a BTreeSet<Handle>,
}

impl Feedback {
    pub(in crate::window) fn append_lines(
        &self,
        geometry: &mut Geometry<'_>,
        camera: &Camera,
        hud: &Hud<'_>,
        orders: Orders<'_>,
    ) {
        let frame = hud.frame;
        let style = hud.style;
        if style.link_ticks > 0 && orders.sim.has_owner_links() {
            let mut positions = HashMap::new();
            let mut pairs = Vec::new();
            for e in frame
                .entities
                .iter()
                .filter(|e| disclosed(frame, e) && !hud.hidden.contains(&e.handle))
            {
                let Some(id) = EntityId::from_wire(e.handle.0) else {
                    continue;
                };
                let end = project_entity(e);
                positions.insert(id, end);
                if let Some(engine_sim::OwnerBinding::Temporary { source, since }) =
                    orders.sim.owner_binding(id)
                    && (frame.frame.saturating_sub(since) < style.link_ticks
                        || orders.selection.contains(&e.handle)
                        || orders.selection.contains(&Handle(source.to_wire())))
                {
                    pairs.push((source, end));
                }
            }
            let mut vertices = Vec::new();
            for (source, end) in pairs {
                if vertices.len() + 6 > MAX_WORLD_EFFECT_VERTICES {
                    break;
                }
                if let Some(&start) = positions.get(&source) {
                    line(
                        &mut vertices,
                        start,
                        end,
                        f32::from(style.width) / camera.zoom,
                        rgba(style.link_color),
                    );
                }
            }
            geometry.append_overlay(&vertices);
        }
        if orders.selection.is_empty()
            || self
                .confirmed
                .and_then(|at| frame.frame.checked_sub(at))
                .is_none_or(|age| age >= style.line_ticks)
        {
            return;
        }
        let aims: HashMap<_, _> = frame
            .aim_intents
            .iter()
            .filter(|a| orders.selection.contains(&a.source))
            .map(|a| (a.source, a.target))
            .collect();
        let mut targets = HashMap::new();
        if aims.values().any(|v| matches!(v, AimTarget::Entity(_))) {
            targets.extend(
                frame
                    .entities
                    .iter()
                    .filter(|e| disclosed(frame, e) && !hud.hidden.contains(&e.handle))
                    .map(|e| (e.handle, project_entity(e))),
            );
        }
        let cell = |x, y| project_cell(x, y, orders.terrain.height(x, y));
        let mut vertices = Vec::new();
        let mut budget = MAX_WORLD_EFFECT_VERTICES / 18;
        let (green, red) = (rgba(style.moves), rgba(style.attacks));
        'units: for e in &frame.entities {
            if !orders.selection.contains(&e.handle)
                || e.house != LOCAL_HOUSE.0
                || !disclosed(frame, e)
                || hud.hidden.contains(&e.handle)
            {
                continue;
            }
            let Some(id) = EntityId::from_wire(e.handle.0) else {
                continue;
            };
            let mut start = project_entity(e);
            if let Some(aim) = aims.get(&e.handle) {
                let end = match *aim {
                    AimTarget::Entity(target) => targets.get(&target).copied(),
                    AimTarget::Cell { x, y } => frame
                        .fog
                        .as_ref()
                        .is_none_or(|f| f.get(x, y) == FogCell::Visible)
                        .then(|| cell(x, y)),
                    AimTarget::Surface { x, y, z, .. } => {
                        let (cx, cy) = ((x >> 32) as i32, (y >> 32) as i32);
                        frame
                            .fog
                            .as_ref()
                            .is_none_or(|f| f.get(cx, cy) == FogCell::Visible)
                            .then(|| {
                                project(
                                    (x as f64 / 4_294_967_296.0) as f32,
                                    (y as f64 / 4_294_967_296.0) as f32,
                                    (z as f64 / 4_294_967_296.0) as f32,
                                )
                            })
                    }
                };
                if let Some(end) = end {
                    segment(&mut vertices, camera, start, end, red, style);
                    budget -= 1;
                    if budget == 0 {
                        break;
                    }
                }
                continue;
            }
            for (point, attack) in orders.sim.movement_destinations(id) {
                let end = cell(point.x, point.y);
                segment(
                    &mut vertices,
                    camera,
                    start,
                    end,
                    if attack { red } else { green },
                    style,
                );
                start = end;
                budget -= 1;
                if budget == 0 {
                    break 'units;
                }
            }
        }
        geometry.append_overlay(&vertices);
    }
}

fn segment(
    out: &mut Vec<Vertex>,
    camera: &Camera,
    start: [f32; 2],
    end: [f32; 2],
    color: [f32; 4],
    style: &crate::visuals::TacticalStyle,
) {
    let [x, y] = camera.screen(start).map(f32::round);
    let [u, v] = camera.screen(end).map(f32::round);
    if (x, y) == (u, v) {
        return;
    }
    line(
        out,
        camera.world([x, y]),
        camera.world([u, v]),
        f32::from(style.width) / camera.zoom,
        color,
    );
    for (x, y) in [(x, y), (u, v)] {
        let size = f32::from(style.endpoint);
        let l = (size / 2.).ceil();
        let r = size - l;
        let corners = [
            [x - l, y - l],
            [x + r, y - l],
            [x + r, y + r],
            [x - l, y + r],
        ];
        polygon(out, &corners.map(|p| camera.world(p)), color);
    }
}
