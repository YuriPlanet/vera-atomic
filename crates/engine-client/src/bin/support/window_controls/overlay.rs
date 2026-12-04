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

fn visible(camera: &Camera, point: [f32; 2], radius: f32) -> bool {
    if !point.iter().all(|value| value.is_finite()) {
        return false;
    }
    let [x, y] = camera.screen(point);
    let margin = radius * camera.zoom;
    x >= -margin && y >= -margin && x <= camera.size[0] + margin && y <= camera.size[1] + margin
}

fn feedback_color(kind: CursorKind, alpha: f32) -> [f32; 4] {
    match kind {
        CursorKind::Attack | CursorKind::ForceAttack | CursorKind::AttackMove => {
            [1.0, 0.35, 0.1, alpha]
        }
        CursorKind::Move | CursorKind::Rally | CursorKind::Guard => [0.2, 1.0, 0.2, alpha],
        CursorKind::Blocked => [1.0, 0.2, 0.2, alpha],
        CursorKind::Deploy | CursorKind::Repair | CursorKind::Sell => [1.0, 0.8, 0.15, alpha],
        CursorKind::Select | CursorKind::Skill => [0.2, 1.0, 1.0, alpha],
    }
}

/// Draw an expiring, world-anchored ground ripple using the local wall clock.
pub fn append_order_flash(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    feedback: &ControlFeedback,
    now: std::time::Instant,
) {
    let Some((point, kind, started)) = feedback.flash else {
        return;
    };
    let elapsed = now.saturating_duration_since(started);
    if elapsed >= std::time::Duration::from_millis(500) || !visible(camera, point, 24.0) {
        return;
    }
    let progress = elapsed.as_secs_f32() / 0.5;
    let radius = 22.0 - 15.0 * progress;
    let inner = (radius - 2.0).max(0.0);
    let color = feedback_color(kind, 1.0 - progress);
    let blank = Vertex {
        position: point,
        color,
        depth: 0.0,
    };
    let mut vertices = [blank; 16 * 6];
    for segment in 0..16 {
        let at = |index: usize, radius: f32| {
            let angle = index as f32 * std::f32::consts::TAU / 16.0;
            [
                point[0] + radius * angle.cos(),
                point[1] + radius * 0.5 * angle.sin(),
            ]
        };
        let outer_a = at(segment, radius);
        let outer_b = at(segment + 1, radius);
        let inner_a = at(segment, inner);
        let inner_b = at(segment + 1, inner);
        for (vertex, position) in vertices[segment * 6..][..6]
            .iter_mut()
            .zip([outer_a, outer_b, inner_b, outer_a, inner_b, inner_a])
        {
            vertex.position = position;
        }
    }
    geometry.append_overlay(&vertices);
}

const MAX_PREVIEW_MARKERS: usize = 4_096;

/// Draw cached projected formation points, sampling dense visible previews deterministically.
pub fn append_formation_preview(geometry: &mut Geometry<'_>, camera: &Camera, points: &[[f32; 2]]) {
    let color = [0.2, 1.0, 0.2, 0.85];
    let visible_count = points
        .iter()
        .filter(|&&point| visible(camera, point, 11.0))
        .count();
    let selected_count = visible_count.min(MAX_PREVIEW_MARKERS);
    let mut accumulator = 0;
    for &point in points {
        if !visible(camera, point, 11.0) {
            continue;
        }
        accumulator += selected_count;
        if accumulator < visible_count {
            continue;
        }
        accumulator -= visible_count;
        let outer = [
            [point[0], point[1] - 5.0],
            [point[0] + 10.0, point[1]],
            [point[0], point[1] + 5.0],
            [point[0] - 10.0, point[1]],
        ];
        let inner = [
            [point[0], point[1] - 3.0],
            [point[0] + 6.0, point[1]],
            [point[0], point[1] + 3.0],
            [point[0] - 6.0, point[1]],
        ];
        let blank = Vertex {
            position: point,
            color,
            depth: 0.0,
        };
        let mut vertices = [blank; 24];
        for side in 0..4 {
            let next = (side + 1) % 4;
            for (vertex, position) in vertices[side * 6..][..6].iter_mut().zip([
                outer[side],
                outer[next],
                inner[next],
                outer[side],
                inner[next],
                inner[side],
            ]) {
                vertex.position = position;
            }
        }
        geometry.append_overlay(&vertices);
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

#[cfg(test)]
mod tests {
    use super::*;
    use engine_client::sprite::SpriteScene;
    use std::time::{Duration, Instant};

    fn camera() -> Camera {
        Camera {
            center: [0.0, 0.0],
            zoom: 1.0,
            size: [100.0, 100.0],
        }
    }

    #[test]
    fn local_ripple_contracts_fades_and_expires_at_the_world_point() {
        let sprites = SpriteScene::default();
        let start = Instant::now();
        let feedback = ControlFeedback {
            flash: Some(([2.0, 3.0], CursorKind::Move, start)),
            ..Default::default()
        };
        let mut initial = Geometry::empty(&sprites);
        append_order_flash(&mut initial, &camera(), &feedback, start);
        let mut later = Geometry::empty(&sprites);
        append_order_flash(
            &mut later,
            &camera(),
            &feedback,
            start + Duration::from_millis(250),
        );
        assert_eq!(initial.vertices.len(), 96);
        assert_eq!(later.vertices.len(), 96);
        assert_eq!(initial.vertices[0].position, [24.0, 3.0]);
        assert!(later.vertices[0].position[0] < initial.vertices[0].position[0]);
        assert!(later.vertices[0].color[3] < initial.vertices[0].color[3]);
        assert!(initial.vertices[0].color[1] > initial.vertices[0].color[0]);
        let mut expired = Geometry::empty(&sprites);
        append_order_flash(
            &mut expired,
            &camera(),
            &feedback,
            start + Duration::from_millis(500),
        );
        assert!(expired.vertices.is_empty());
        let attack = feedback_color(CursorKind::Attack, 1.0);
        assert!(attack[0] > attack[1]);
    }

    #[test]
    fn formation_preview_draws_only_visible_finite_cached_points() {
        let sprites = SpriteScene::default();
        let mut geometry = Geometry::empty(&sprites);
        let points = [[0.0, 0.0], [500.0, 500.0], [f32::NAN, 0.0]];
        append_formation_preview(&mut geometry, &camera(), &points);
        assert_eq!(geometry.vertices.len(), 24);
        assert!(
            geometry
                .vertices
                .iter()
                .all(|vertex| vertex.color[1] > vertex.color[0])
        );
    }

    #[test]
    fn dense_preview_is_bounded_and_deterministically_spans_the_path() {
        let sprites = SpriteScene::default();
        let points: Vec<_> = (0..5_000).map(|i| [i as f32 / 1_000.0, 0.0]).collect();
        let mut a = Geometry::empty(&sprites);
        let mut b = Geometry::empty(&sprites);
        append_formation_preview(&mut a, &camera(), &points);
        append_formation_preview(&mut b, &camera(), &points);
        assert_eq!(a.vertices.len(), MAX_PREVIEW_MARKERS * 24);
        assert_eq!(a.vertices, b.vertices);
        assert!(a.vertices[a.vertices.len() - 24].position[0] > 4.0);
    }
}
