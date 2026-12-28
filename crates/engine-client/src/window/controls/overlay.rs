// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::geometry::{Geometry, Vertex};

fn visible(camera: &Camera, point: [f32; 2], radius: f32) -> bool {
    if !point.iter().all(|value| value.is_finite()) {
        return false;
    }
    let [x, y] = camera.screen(point);
    let margin = radius * camera.zoom;
    x >= -margin && y >= -margin && x <= camera.size[0] + margin && y <= camera.size[1] + margin
}

fn feedback_color(
    kind: CursorKind,
    alpha: f32,
    style: Option<&crate::visuals::TacticalStyle>,
) -> [f32; 4] {
    let tint = |rgb| {
        let mut color = super::rally::rgba(rgb);
        color[3] = alpha;
        color
    };
    match kind {
        CursorKind::Attack | CursorKind::ForceAttack | CursorKind::AttackMove => {
            style.map_or([1.0, 0.35, 0.1, alpha], |s| tint(s.attacks))
        }
        CursorKind::Move | CursorKind::Gather | CursorKind::Rally | CursorKind::Guard => {
            style.map_or([0.2, 1.0, 0.2, alpha], |s| tint(s.moves))
        }
        CursorKind::Blocked | CursorKind::NoDeploy => [1.0, 0.2, 0.2, alpha],
        CursorKind::Deploy | CursorKind::Tool => [1.0, 0.8, 0.15, alpha],
        CursorKind::Select | CursorKind::Skill => [0.2, 1.0, 1.0, alpha],
    }
}

/// Draw an expiring, world-anchored ground ripple using the local wall clock.
pub(crate) fn append_order_flash(
    style: Option<&crate::visuals::TacticalStyle>,
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    feedback: &ControlFeedback,
    now: std::time::Instant,
) {
    let Some((point, kind, started)) = feedback.flash else {
        return;
    };
    let elapsed = now.saturating_duration_since(started);
    let duration = std::time::Duration::from_millis(style.map_or(500, |s| s.click_ms));
    let (start, end) = style.map_or((22., 7.), |s| {
        (f32::from(s.click_start), f32::from(s.click_end))
    });
    if elapsed >= duration || !visible(camera, point, start.max(end)) {
        return;
    }
    let progress = elapsed.as_secs_f32() / duration.as_secs_f32();
    let radius = start + (end - start) * progress;
    let inner = (radius - 2.0).max(0.0);
    let color = feedback_color(kind, 1.0 - progress, style);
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

/// Persistent original shortcut hints; this overlay does not capture input.
pub fn append_shortcuts(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    hotkeys: &Hotkeys,
    sidebar: Option<&crate::sidebar::Sidebar>,
) {
    use crate::{sidebar::SidebarDraw, sidebar_render::append_sidebar_with_font};
    let color = [0.88, 0.94, 0.88, 1.0];
    let draws = [
        SidebarDraw::Rect {
            rect: [0.0, 0.0, camera.size[0], 20.0],
            color: [0.04, 0.06, 0.07, 0.85],
        },
        SidebarDraw::Text {
            origin: [4.0, 2.0],
            text: format!(
                "{} STOP  {} SCATTER  {} GUARD  {} DEPLOY{}  {} ROUTE",
                hotkeys.label(Action::Stop),
                hotkeys.label(Action::Scatter),
                hotkeys.label(Action::Guard),
                hotkeys.label(Action::Deploy),
                hotkeys
                    .tools()
                    .filter_map(|(tool, key)| {
                        let key = key?;
                        let caption = Hotkeys::tool_label(sidebar, tool).unwrap_or(tool.as_str());
                        Some(format!("  {key} {caption}"))
                    })
                    .collect::<String>(),
                hotkeys.label(Action::Route)
            ),
            color,
            scale: 1,
        },
        SidebarDraw::Text {
            origin: [4.0, 11.0],
            text: format!(
                "{} FORCE  {} MOVE  {} ATTACK MOVE  {} SCROLL  {}/{} ZOOM",
                hotkeys.label(Action::ForceAttack),
                hotkeys.label(Action::ForceMove),
                hotkeys.label(Action::AttackMoveTarget),
                hotkeys.label(Action::Scroll),
                hotkeys.label(Action::ZoomIn),
                hotkeys.label(Action::ZoomOut)
            ),
            color,
            scale: 1,
        },
    ];
    append_sidebar_with_font(
        geometry,
        camera,
        &draws,
        sidebar.and_then(|s| s.font_path()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite::SpriteScene;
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
        append_order_flash(None, &mut initial, &camera(), &feedback, start);
        let mut later = Geometry::empty(&sprites);
        append_order_flash(
            None,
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
            None,
            &mut expired,
            &camera(),
            &feedback,
            start + Duration::from_millis(500),
        );
        assert!(expired.vertices.is_empty());
        let attack = feedback_color(CursorKind::Attack, 1.0, None);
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
