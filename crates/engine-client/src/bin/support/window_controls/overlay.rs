// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_client::geometry::{Geometry, Vertex};

/// Draw a local order cursor. Color and the center marker distinguish the order.
pub fn append_context_cursor(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    cursor: [f32; 2],
    kind: CursorKind,
) {
    append_cursor_shape(geometry, camera, cursor, kind, 1.0, 1.0);
}

fn append_cursor_shape(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    cursor: [f32; 2],
    kind: CursorKind,
    scale: f32,
    alpha: f32,
) {
    let mut vertices = Vec::with_capacity(24);
    let [x, y] = cursor.map(f32::round);
    let mut color = match kind {
        CursorKind::Blocked => [1.0, 0.2, 0.2, 1.0],
        CursorKind::Attack | CursorKind::ForceAttack | CursorKind::AttackMove => {
            [1.0, 0.35, 0.1, 1.0]
        }
        CursorKind::Move | CursorKind::Rally | CursorKind::Guard => [0.2, 1.0, 0.2, 1.0],
        CursorKind::Deploy | CursorKind::Repair | CursorKind::Sell => [1.0, 0.8, 0.15, 1.0],
        CursorKind::Select | CursorKind::Skill => [0.2, 1.0, 1.0, 1.0],
    };
    color[3] *= alpha;
    let mut segments = vec![
        [x - 10.0, y - 1.0, x - 4.0, y + 1.0],
        [x + 4.0, y - 1.0, x + 10.0, y + 1.0],
        [x - 1.0, y - 10.0, x + 1.0, y - 4.0],
        [x - 1.0, y + 4.0, x + 1.0, y + 10.0],
    ];
    // Separate silhouettes for orders sharing a color.
    let marker = match kind {
        CursorKind::Select => 0,
        CursorKind::Move => 1,
        CursorKind::Blocked => 2,
        CursorKind::Attack => 1,
        CursorKind::ForceAttack => 2,
        CursorKind::AttackMove => 3,
        CursorKind::Guard => 2,
        CursorKind::Rally => 3,
        CursorKind::Deploy => 1,
        CursorKind::Repair => 2,
        CursorKind::Sell => 3,
        CursorKind::Skill => 4,
    };
    for index in 0..marker {
        let offset = index as f32 * 3.0;
        segments.push([x + 11.0, y - 5.0 + offset, x + 14.0, y - 3.0 + offset]);
    }
    for [left, top, right, bottom] in segments {
        let points = [
            camera.world([x + (left - x) * scale, y + (top - y) * scale]),
            camera.world([x + (right - x) * scale, y + (top - y) * scale]),
            camera.world([x + (right - x) * scale, y + (bottom - y) * scale]),
            camera.world([x + (left - x) * scale, y + (bottom - y) * scale]),
        ];
        vertices.extend([0, 1, 2, 0, 2, 3].map(|i| Vertex {
            position: points[i],
            color,
            depth: 0.0,
        }));
    }
    geometry.append_overlay(&vertices);
}

/// Expire world-anchored order feedback using wall time, independently of simulation ticks.
pub fn append_order_flash(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    feedback: &ControlFeedback,
    now: std::time::Instant,
) {
    if let Some((point, kind, started)) = feedback.flash
        && now.saturating_duration_since(started) < std::time::Duration::from_millis(500)
    {
        let progress = now.saturating_duration_since(started).as_secs_f32() / 0.5;
        append_cursor_shape(
            geometry,
            camera,
            camera.screen(point),
            kind,
            1.8 - progress,
            1.0 - progress,
        );
    }
}

/// Show selected owned factories' persistent rally points as small world flags.
pub fn append_rally_points(
    geometry: &mut Geometry<'_>,
    host: &engine_client::session::SessionHost,
    terrain: &engine_client::terrain::TerrainIndex,
    selected: &BTreeSet<Handle>,
) {
    let mut cells = BTreeSet::new();
    for handle in selected {
        let Some(id) = EntityId::from_wire(handle.0) else {
            continue;
        };
        if host.sim().owner(id) == Some(LOCAL_HOUSE)
            && host.sim().position(id).is_some()
            && let Some(cell) = host.sim().factory_rally_point(id)
        {
            cells.insert((cell.x, cell.y));
        }
    }
    let mut vertices = Vec::new();
    for (x, y) in cells {
        let p = engine_client::project_cell(x, y, terrain.height(x, y));
        let points = [
            [p[0] - 1.0, p[1]],
            [p[0] + 1.0, p[1]],
            [p[0] + 1.0, p[1] - 12.0],
            [p[0] - 1.0, p[1]],
            [p[0] + 1.0, p[1] - 12.0],
            [p[0] - 1.0, p[1] - 12.0],
            [p[0] + 1.0, p[1] - 12.0],
            [p[0] + 9.0, p[1] - 9.0],
            [p[0] + 1.0, p[1] - 6.0],
        ];
        vertices.extend(points.map(|position| Vertex {
            position,
            color: [1.0, 0.8, 0.15, 1.0],
            depth: 0.0,
        }));
    }
    geometry.append_overlay(&vertices);
}

/// Persistent original shortcut hints; this overlay does not capture input.
pub fn append_shortcuts(geometry: &mut Geometry<'_>, camera: &Camera, hotkeys: &Hotkeys) {
    use engine_client::{sidebar::SidebarDraw, sidebar_render::append_sidebar};
    let color = [0.88, 0.94, 0.88, 1.0];
    let draws = [
        SidebarDraw::Rect {
            rect: [0.0, 0.0, camera.size[0], 20.0],
            color: [0.04, 0.06, 0.07, 0.85],
        },
        SidebarDraw::Text {
            origin: [4.0, 2.0],
            text: format!(
                "{} STOP  {} SCATTER  {} GUARD  {} DEPLOY  {} REPAIR  {} SELL  {} ROUTE",
                hotkeys.letter(Action::Stop),
                hotkeys.letter(Action::Scatter),
                hotkeys.letter(Action::Guard),
                hotkeys.letter(Action::Deploy),
                hotkeys.letter(Action::Repair),
                hotkeys.letter(Action::Sell),
                hotkeys.letter(Action::Route)
            ),
            color,
            scale: 1,
        },
        SidebarDraw::Text {
            origin: [4.0, 11.0],
            text: "CTRL CLICK FORCE  ALT CLICK MOVE  CTRL+SHIFT CLICK ATTACK MOVE  CTRL 1-0 GROUP"
                .into(),
            color,
            scale: 1,
        },
    ];
    append_sidebar(geometry, camera, &draws);
}
