// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Radar clicks use the same order button and targeting rules as the battlefield.
//! A camera copy maps the radar pixel to the picker's world point without moving the view.
use super::*;
use crate::ui_canvas::NodeId;

fn pan_on_press(right_orders: bool, right: bool, explicit: bool, actionable: bool) -> bool {
    if right {
        !right_orders
    } else {
        !explicit && (right_orders || !actionable)
    }
}

fn pick_camera(mut camera: Camera, cursor: [f32; 2], point: [f32; 2]) -> Camera {
    let under_cursor = camera.world(cursor);
    for i in 0..2 {
        camera.center[i] += point[i] - under_cursor[i];
    }
    camera
}

impl crate::window::App {
    pub(crate) fn radar_camera(&self, id: NodeId) -> Option<Camera> {
        let point = self.minimap_point(id, self.cursor, false)?;
        Some(pick_camera(self.display_camera?, self.cursor, point))
    }

    pub(crate) fn radar_pan_on_press(&self, right: bool) -> bool {
        let explicit = self.tool_armed() || self.control || self.alt;
        let actionable = !right
            && !self.right_click_orders
            && !explicit
            && self
                .movement_summary()
                .is_some_and(|s| s.movable || s.factories_only || s.armed);
        pan_on_press(self.right_click_orders, right, explicit, actionable)
    }

    pub(crate) fn release_radar(&mut self, id: NodeId, right: bool) {
        let Some(camera) = self.radar_camera(id) else {
            return;
        };
        if right {
            if self.right_click_orders {
                self.release_right(&camera, false);
            }
        } else if let Some(target) = self.canvas_cast.refresh_prompt(&self.session.host) {
            self.pick_active_target(&camera, target);
        } else if let Some(role) = self.tactical_mode {
            self.issue_tactical(&camera, self.pick_entity(&camera), role);
        } else if let Some(mode) = self.target_mode {
            if self.issue_target(&camera, mode, self.shift) {
                self.target_mode = None;
            }
        } else if !self.canvas_cast.active()
            && !self.sidebar.as_ref().is_some_and(|s| s.preview.is_some())
        {
            self.issue_context_click(&camera, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_radar_orders_left_and_centers_right_modern_reverses() {
        for modern in [false, true] {
            assert!(!pan_on_press(modern, modern, false, true));
            assert!(pan_on_press(modern, !modern, false, true));
            assert!(!pan_on_press(modern, false, true, true));
            assert!(pan_on_press(modern, false, false, false));
        }
    }

    #[test]
    fn radar_pick_preserves_zoom_and_camera() {
        let camera = Camera {
            size: [1280., 720.],
            center: [45., -78.],
            zoom: 2.,
        };
        let pixel = [1210., 95.];
        let point = [-600., 570.];
        let pick = pick_camera(camera, pixel, point);
        assert_eq!(pick.world(pixel), point);
        assert_eq!(pick.zoom, camera.zoom);
        assert_eq!(camera.center, [45., -78.]);
    }
}
