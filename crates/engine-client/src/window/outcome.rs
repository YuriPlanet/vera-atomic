// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Window-only display of the observing House's authoritative outcome.
use crate::{Camera, geometry::Geometry, sidebar::SidebarDraw, sidebar_render::append_sidebar};
use engine_sim::HouseOutcome;

pub(super) fn label(outcome: Option<HouseOutcome>) -> Option<&'static str> {
    match outcome {
        Some(HouseOutcome::Victorious) => Some("VICTORY"),
        Some(HouseOutcome::Defeated) => Some("DEFEAT"),
        Some(HouseOutcome::Active) | None => None,
    }
}

fn draws(
    outcome: Option<HouseOutcome>,
    size: [f32; 2],
    paused: bool,
    recording: bool,
) -> Vec<SidebarDraw> {
    let Some(text) = label(outcome).or(if paused {
        Some("PAUSED")
    } else if recording {
        Some("RECORDING")
    } else {
        None
    }) else {
        return Vec::new();
    };
    let width = size[0].max(0.0);
    let height = size[1].max(0.0);
    if width == 0.0 || height == 0.0 {
        return Vec::new();
    }
    let scale = ((width / (text.len() as f32 * 6.0 + 16.0)).floor() as u32).clamp(1, 3);
    let text_width = text.len() as f32 * 6.0 * scale as f32;
    let banner_width = (text_width + 24.0).min(width);
    let left = ((width - banner_width) * 0.5).round();
    let top = 26.0_f32.min((height - 1.0).max(0.0));
    let bottom = (top + 8.0 * scale as f32 + 12.0).min(height);
    let text_x = ((width - text_width) * 0.5).max(0.0).round();
    let color = match outcome {
        Some(HouseOutcome::Victorious) => [0.48, 1.0, 0.56, 1.0],
        Some(HouseOutcome::Defeated) => [1.0, 0.42, 0.34, 1.0],
        _ => [1., 1., 1., 1.],
    };
    vec![
        SidebarDraw::Rect {
            rect: [left, top, left + banner_width, bottom],
            color: [0.04, 0.06, 0.07, 0.92],
        },
        SidebarDraw::Text {
            origin: [text_x, top + 6.0],
            text: text.into(),
            color,
            scale,
        },
    ]
}

pub(super) fn append(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    outcome: Option<HouseOutcome>,
    paused: bool,
    recording: bool,
) {
    append_sidebar(
        geometry,
        camera,
        &draws(outcome, camera.size, paused, recording),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_takes_precedence_over_explicit_recording() {
        for (paused, expected) in [(true, "PAUSED"), (false, "RECORDING")] {
            assert!(
                matches!(&draws(None,[800.,600.],paused,true)[1],SidebarDraw::Text{text,..} if text==expected)
            );
        }
    }

    #[test]
    fn terminal_result_is_persistent_and_active_or_missing_is_invisible() {
        assert!(draws(None, [800.0, 600.0], false, false).is_empty());
        assert!(draws(Some(HouseOutcome::Active), [800.0, 600.0], false, false).is_empty());
        for (outcome, expected) in [
            (HouseOutcome::Victorious, "VICTORY"),
            (HouseOutcome::Defeated, "DEFEAT"),
        ] {
            assert_eq!(label(Some(outcome)), Some(expected));
            for _ in 0..2 {
                let result = draws(Some(outcome), [800.0, 600.0], false, false);
                assert!(
                    matches!(&result[..], [SidebarDraw::Rect { rect, .. }, SidebarDraw::Text { text, origin, .. }] if text == expected && rect[0] >= 0.0 && rect[2] <= 800.0 && origin[0] >= rect[0] && origin[0] < rect[2])
                );
            }
        }
        assert!(draws(Some(HouseOutcome::Victorious), [0.0, 600.0], false, false).is_empty());
    }
}
