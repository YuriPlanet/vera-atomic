// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_client::geometry::{Geometry, Vertex};

/// Draw a physical-pixel targeting crosshair without changing picking or depth.
pub fn append_cursor(geometry: &mut Geometry<'_>, camera: &Camera, cursor: [f32; 2]) {
    let mut vertices = Vec::with_capacity(24);
    let [x, y] = cursor.map(f32::round);
    for [left, top, right, bottom] in [
        [x - 10.0, y - 1.0, x - 4.0, y + 1.0],
        [x + 4.0, y - 1.0, x + 10.0, y + 1.0],
        [x - 1.0, y - 10.0, x + 1.0, y - 4.0],
        [x - 1.0, y + 4.0, x + 1.0, y + 10.0],
    ] {
        let points = [
            camera.world([left, top]),
            camera.world([right, top]),
            camera.world([right, bottom]),
            camera.world([left, bottom]),
        ];
        vertices.extend([0, 1, 2, 0, 2, 3].map(|i| Vertex {
            position: points[i],
            color: [0.2, 1.0, 1.0, 1.0],
            depth: 0.0,
        }));
    }
    geometry.append_overlay(&vertices);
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
                "{} STOP  {} GUARD  {} DEPLOY  {} REPAIR  {} SELL  {} ROUTE",
                hotkeys.letter(Action::Stop),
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
