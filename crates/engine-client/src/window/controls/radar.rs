// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Radar clicks use the same order button and targeting rules as the battlefield.
//! A camera copy maps the radar pixel to the picker's world point without moving the view.
use super::*;
use crate::ui_canvas::NodeId;

fn pan_on_press(right: bool, explicit: bool, actionable: bool) -> bool {
    right || (!explicit && !actionable)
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
        if self.session.host.spectating() {
            return true;
        }
        let explicit = self.tool_armed() || self.pointer_chord().is_some();
        let actionable = !right
            && !explicit
            && self
                .movement_summary()
                .is_some_and(|s| s.movable || s.factories_only || s.armed);
        pan_on_press(right, explicit, actionable)
    }

    pub(crate) fn release_radar(&mut self, id: NodeId, right: bool) {
        if self.session.host.spectating() {
            return;
        }
        let Some(camera) = self.radar_camera(id) else {
            return;
        };
        if right {
            return;
        }
        if let Some(target) = self.canvas_cast.refresh_prompt(&self.session.host) {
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
            self.issue_context_click(&camera);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_radar_orders_left_and_centers_right() {
        assert!(!pan_on_press(false, false, true));
        assert!(pan_on_press(true, false, true));
        assert!(!pan_on_press(false, true, false));
        assert!(pan_on_press(false, false, false));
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
