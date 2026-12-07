// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Build and present a redraw without changing event dispatch order.
use crate::window::{
    App, WorldPress,
    controls::{
        self, append_context_cursor, append_formation_preview, append_order_flash,
        append_rally_points, append_shortcuts,
    },
    hud, inspector, outcome,
    sidebar::LOCAL_HOUSE,
    visuals::{append_effects_interpolated, append_meters, append_target_indicator},
};
use crate::{
    geometry,
    presentation::timing,
    sidebar_render::{append_footprint, append_sidebar_with_font},
};
use engine_render_proto::Handle;
use std::time::Instant;
use winit::event_loop::ActiveEventLoop;

impl App {
    pub(super) fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        if self
            .reload_notice
            .as_ref()
            .and_then(|notice| notice.expires)
            .is_some_and(|end| Instant::now() >= end)
        {
            self.reload_notice = None;
        }
        if let Err(error) = self.refresh_canvas() {
            self.fail(event_loop, error);
            return;
        }
        let outcome = self.session.host.sim().house_outcome(LOCAL_HOUSE);
        let now = Instant::now();
        self.shake.advance(now);
        let world_camera = self.world_camera();
        if let Some(camera) = self.display_camera {
            self.refresh_formation_preview(&camera, now);
        }
        let alpha = if self.previous_frame.frame.checked_add(1) == Some(self.frame.frame)
            && self.previous_frame.observer == self.frame.observer
            && self
                .frame
                .fog
                .as_ref()
                .is_none_or(|fog| self.frame.observer == Some(fog.observer))
        {
            timing::alpha(now, self.next_tick, self.tick_period)
        } else {
            1.0
        };
        let (display_frame, mut display_sprites, snapped) = timing::interpolate_for_display(
            &self.previous_frame,
            &self.frame,
            &self.visuals.sprites,
            alpha,
        );
        if let Err(error) =
            self.visuals
                .interpolate_facing_with_snaps(&mut display_sprites, alpha, &snapped)
        {
            self.fail(event_loop, error);
            return;
        }
        self.visuals
            .interpolate_markers(&mut display_sprites, &display_frame);
        self.visuals
            .reanchor_air_shadows(&mut display_sprites, &self.terrain_index);
        if self.lighting.update(&self.frame, self.visuals.config()) {
            let ranges = self
                .lighting
                .relight_changed(&mut self.terrain_geometry, self.session.host.terrain());
            if let Some(gpu) = &self.gpu {
                gpu.update_terrain_lighting(&self.terrain_geometry, &ranges);
            }
        }
        self.lighting
            .apply(&self.terrain_index, &mut display_sprites);
        self.visuals
            .apply_cloak(&mut display_sprites, self.frame.frame, alpha);
        crate::sprite::apply_fog_fade_with_masks(
            &mut display_sprites,
            display_frame.fog.as_ref(),
            self.visuals.shroud_mask().map(AsRef::as_ref),
            self.visuals.fog_mask().map(AsRef::as_ref),
        );
        let Some(tactical) = self.canvas.layout.as_deref().map(|layout| layout.tactical) else {
            return;
        };
        let over_world = self.cursor_inside
            && crate::ui_canvas::layout::contains(tactical, self.cursor)
            && self.canvas.hit(self.cursor).is_none();
        let picked = world_camera
            .as_ref()
            .filter(|_| over_world)
            .and_then(|camera| self.pick_at(camera, &display_frame, &display_sprites));
        let context = world_camera
            .as_ref()
            .filter(|_| over_world)
            .map(|camera| self.context_cursor(camera, picked));
        let hovered = picked.map(|id| Handle(id.to_wire()));
        let canvas_draws = if let Some(camera) = &world_camera {
            let side = self
                .session
                .host
                .houses()
                .get(LOCAL_HOUSE.0 as usize)
                .map_or(0, |house| house.side);
            match hud::draw_for_frame(
                &mut self.canvas,
                hud::FrameContext {
                    host: &self.session.host,
                    frame: &display_frame,
                    selection: &self.selected,
                    camera,
                    sidebar: self.sidebar.as_mut(),
                    minimap: self.minimap.as_mut(),
                    visuals: Some(&self.visuals),
                    cursor: self.cursor,
                    fx: self.overlay.fx,
                    eva: self.overlay.eva,
                    side,
                    target: self.canvas_cast.current(&self.session.host),
                },
            ) {
                Ok(draws) => draws,
                Err(error) => {
                    self.fail(event_loop, error);
                    return;
                }
            }
        } else {
            Vec::new()
        };
        if let (Some(camera), Some(gpu)) = (&world_camera, &mut self.gpu) {
            self.terrain_shadows
                .append_visible(camera, &mut display_sprites);
            let mut draws = geometry::build_with_sprites(
                camera,
                &self.terrain_index,
                &self.terrain_geometry,
                (&display_frame, &self.visual_alpha, &display_sprites),
                &self.selected,
                self.world_pressed
                    .as_ref()
                    .filter(|press| !matches!(press, WorldPress::Formation { .. }))
                    .and_then(WorldPress::selection_origin)
                    .and_then(|start| controls::clipped_drag(tactical, start, self.cursor)),
                self.patrol.as_deref().unwrap_or(&[]),
            );
            if let Some(view) = display_frame.fog.as_ref() {
                let (shroud_color, fog_opacity) =
                    self.visuals.config().map_or(([0; 3], 0.5), |config| {
                        let style = config.fog_visual();
                        (style.shroud_color, style.fog_opacity)
                    });
                draws.set_fog(Some(geometry::FogRender {
                    view: view.clone(),
                    shroud_color,
                    fog_opacity,
                    shroud_mask: self.visuals.shroud_mask().cloned(),
                    fog_mask: self.visuals.fog_mask().cloned(),
                }));
            }
            append_effects_interpolated(
                &mut draws,
                camera,
                &self.terrain_index,
                &self.visuals,
                self.frame.frame,
                alpha,
            );
            append_meters(
                &mut draws,
                camera,
                &display_frame,
                &display_sprites,
                &self.meter_colors,
                (&self.selected, hovered),
            );
            append_rally_points(
                &mut draws,
                &self.session.host,
                &self.terrain_index,
                &self.selected,
            );
            if let Some(WorldPress::Formation { preview, .. }) = &self.world_pressed {
                append_formation_preview(&mut draws, camera, preview);
            }
            append_order_flash(&mut draws, camera, &self.controls, now);
            append_shortcuts(&mut draws, camera, &self.hotkeys);
            if let Some(sidebar) = &self.sidebar {
                if let Some(entity) = sidebar.target_marker(self.frame.frame) {
                    append_target_indicator(&mut draws, &display_frame, entity);
                }
                if sidebar.preview.is_some() && over_world {
                    let anchor = self.terrain_index.pick_cell(camera, self.cursor);
                    let cells = sidebar.footprint(&self.session.host, &self.terrain_index, anchor);
                    append_footprint(&mut draws, &cells);
                }
            }
            if let Some(kind) = context {
                append_context_cursor(&mut draws, camera, self.cursor, kind);
            }
            draws.set_world_clip(tactical);
            outcome::append(&mut draws, camera, outcome);
            append_sidebar_with_font(
                &mut draws,
                camera,
                &canvas_draws,
                self.sidebar
                    .as_ref()
                    .and_then(|sidebar| sidebar.font_path()),
            );
            if self.overlay.help && self.canvas.modal() {
                inspector::append_lines(
                    &mut draws,
                    camera,
                    "MATCH CONTROLS",
                    [
                        "F3 Inspector   F5 Reload   F6/F7 Speed",
                        "Esc closes or cancels the active tool",
                    ],
                    false,
                );
            }
            if let Some(notice) = &self.reload_notice {
                let title = if notice.failed {
                    "F5 RELOAD FAILED - ESC DISMISS"
                } else {
                    "F5 SANDBOX RELOAD"
                };
                inspector::append_lines(
                    &mut draws,
                    camera,
                    title,
                    notice.text.lines(),
                    notice.failed,
                );
            } else if let Some(inspector) = &mut self.inspector {
                inspector.append(
                    &mut draws,
                    camera,
                    &self.session.host,
                    self.selected.first().copied(),
                );
            }
            match gpu.render_presented(camera, &draws) {
                Ok(true) => {
                    self.canvas.commit_presented(gpu.presentation_degraded());
                    if let Some(sidebar) = &mut self.sidebar {
                        sidebar.commit_canvas_presented(&self.selected);
                    }
                    self.display_camera = Some(*camera);
                    self.display_frame = display_frame;
                    self.display_sprites = display_sprites;
                }
                Ok(false) => {}
                Err(error) => {
                    self.fail(event_loop, error);
                    return;
                }
            }
        }
        self.update_title();
        if self.frames.is_some_and(|limit| self.ticks >= limit) {
            event_loop.exit();
        }
    }
}
