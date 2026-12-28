// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Build and present a redraw without changing event dispatch order.
use crate::window::{
    App, WorldPress,
    controls::{
        self, append_formation_preview, append_order_flash, append_rally_points, append_shortcuts,
    },
    hud, inspector, outcome,
    sidebar::LOCAL_HOUSE,
    visuals::{append_effects_interpolated, append_meters_excluding, append_target_indicator},
};
use crate::{geometry, presentation::timing, sidebar_render::append_sidebar_with_font};
use engine_render_proto::Handle;
use std::time::Instant;
use winit::event_loop::ActiveEventLoop;

fn redraw_alpha(
    enabled: bool,
    previous: &engine_render_proto::RenderFramePacket,
    current: &engine_render_proto::RenderFramePacket,
    now: Instant,
    next_tick: Instant,
    tick_period: std::time::Duration,
) -> f32 {
    if enabled
        && previous.frame.checked_add(1) == Some(current.frame)
        && previous.observer == current.observer
        && current
            .fog
            .as_ref()
            .is_none_or(|fog| current.observer == Some(fog.observer))
    {
        timing::alpha(now, next_tick, tick_period)
    } else {
        1.0
    }
}

fn placement_anchor(
    terrain: &crate::terrain::TerrainIndex,
    input_camera: Option<&crate::Camera>,
    cursor: [f32; 2],
) -> Option<(i32, i32)> {
    input_camera.and_then(|camera| terrain.pick_cell(camera, cursor))
}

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
        if let Some(id) = self.controls.follow {
            if let Some(e) = self.frame.entities.iter().find(|e| {
                e.handle == id
                    && e.identity.controlled_by(LOCAL_HOUSE.0)
                    && !self.visuals.hidden_entities().contains(&id)
            }) {
                self.center_tactical(crate::project_entity(e));
            } else {
                self.controls.follow = None;
            }
        }
        if let (Some(bounds), Some(camera), Some(layout)) = (
            self.camera_bounds,
            self.camera.as_mut(),
            self.canvas.layout.as_ref(),
        ) {
            bounds.clamp(camera, layout.tactical);
        }
        self.refresh_audio_view();
        let now = Instant::now();
        self.refresh_comms(now);
        self.shake.advance(now);
        self.visuals.advance_environment(now, self.overlay.paused);
        let world_camera = self.world_camera();
        if let Some(camera) = self.display_camera {
            self.refresh_formation_preview(&camera, now);
        }
        let alpha = redraw_alpha(
            self.subframe_interpolation,
            &self.previous_frame,
            &self.frame,
            now,
            self.next_tick,
            self.tick_period,
        );
        let (display_frame, mut display_sprites, snapped) = timing::interpolate_for_display(
            &self.previous_frame,
            &self.frame,
            &self.visuals.sprites,
            alpha,
        );
        if alpha < 1.0 {
            self.visuals.reanchor_air_shadows(
                &mut display_sprites,
                &self.terrain_index,
                Some((&self.session.host, &display_frame)),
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
            self.visuals.update_interpolated_depth(
                &mut display_sprites,
                &self.frame,
                &display_frame,
                &self.terrain_index,
                &self.session.host,
            );
        }
        let scene = self.visuals.config().and_then(|cfg| {
            let base = cfg
                .explicit_lighting()
                .unwrap_or_else(|| self.lighting.base_lighting());
            cfg.scene_override_over(self.session.host.sim(), base)
                .or_else(|| cfg.explicit_lighting())
        });
        if self.lighting.set_scene(scene) {
            self.lighting
                .relight(&mut self.terrain_geometry, self.session.host.terrain());
            let count = self.terrain_geometry.terrain_vertex_count();
            if count > 0
                && let Some(gpu) = &self.gpu
            {
                gpu.update_terrain_lighting(
                    &self.terrain_geometry,
                    std::slice::from_ref(&(0..count)),
                );
            }
        }
        if self.lighting.update_transient(
            &self.frame,
            self.visuals.config(),
            self.visuals.impact_lights(&self.frame),
        ) {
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
        self.visuals.apply_flashes(
            &display_frame,
            &self.selected,
            self.selection_preferences.show_flash,
            &mut display_sprites,
        );

        let Some(tactical) = self.canvas.layout.as_deref().map(|layout| layout.tactical) else {
            return;
        };
        let over_world = !self.input_dialog()
            && self.cursor_inside
            && crate::ui_canvas::layout::contains(tactical, self.cursor)
            && self.canvas.hit(self.cursor).is_none();
        let picked = self
            .camera
            .as_ref()
            .filter(|_| over_world)
            .and_then(|camera| self.pick_at(camera, &display_frame, &display_sprites));
        let pointer = self
            .camera
            .as_ref()
            .filter(|_| {
                self.focused
                    && self.cursor_inside
                    && self
                        .visuals
                        .config()
                        .is_some_and(|c| !c.cursors.clips.is_empty())
            })
            .map(|camera| self.pointer_state(camera, picked, over_world));
        let hovered = picked.map(|id| Handle(id.to_wire()));
        let settings = self.panel_values();
        let input_dialog = self.input_dialog();
        let mut canvas_draws = if let Some(camera) = &self.camera {
            let side = self
                .session
                .host
                .houses()
                .get(LOCAL_HOUSE.0 as usize)
                .map_or(0, |house| house.side);
            if let Some(sidebar) = &mut self.sidebar {
                sidebar.set_rail_keys(&self.hotkeys);
            }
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
                    settings,
                    side,
                    target: self.canvas_cast.prompt(&self.session.host),
                    tactical: self.tactical_mode,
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
        if let Some(camera) = world_camera.as_ref() {
            self.append_comms(&mut canvas_draws, camera);
        }
        let front = self.popup_draws();
        if !self.popups.result.finished()
            && let Some(camera) = self.camera
        {
            canvas_draws.extend(outcome::status(
                camera.size,
                self.overlay.paused,
                self.recording,
            ));
        }
        let placement_preview = self
            .sidebar
            .as_ref()
            .filter(|sidebar| sidebar.preview.is_some() && over_world)
            .and_then(|sidebar| {
                let preview = sidebar.preview?;
                let anchor =
                    placement_anchor(&self.terrain_index, self.camera.as_ref(), self.cursor)?;
                let cells =
                    sidebar.footprint(&self.session.host, &self.terrain_index, Some(anchor));
                let valid = !cells.is_empty() && cells.iter().all(|cell| cell.valid);
                Some((preview, anchor, valid, cells))
            });
        let mut preview_visible = false;
        if !self.canvas.readouts().hide_placement_preview
            && let Some((preview, anchor, valid, _)) = &placement_preview
        {
            match self.visuals.append_blueprint_preview(
                &mut display_sprites,
                &display_frame,
                &self.terrain_index,
                *preview,
                *anchor,
                *valid,
            ) {
                Ok(true) => {
                    preview_visible = true;
                    if let Some(sprite) = display_sprites.instances.last_mut() {
                        self.lighting.shade_sprite(&self.terrain_index, sprite);
                    }
                }
                Ok(false) => {}
                Err(error) => {
                    self.fail(event_loop, error);
                    return;
                }
            }
        }
        if let (Some(camera), Some(gpu)) = (&world_camera, &mut self.gpu) {
            self.terrain_shadows
                .append_visible(camera, &mut display_sprites);
            let generic_selection = self
                .visuals
                .fallback_selection(&display_frame, &self.selected);
            let mut draws = geometry::build_with_sprites_and_hidden(
                camera,
                &self.terrain_index,
                &self.terrain_geometry,
                (
                    &display_frame,
                    &self.visual_alpha,
                    &display_sprites,
                    self.visuals.hidden_entities(),
                ),
                &generic_selection,
                self.world_pressed
                    .as_ref()
                    .and_then(|press| press.drag_origin(self.cursor))
                    .and_then(|start| controls::clipped_drag(tactical, start, self.cursor)),
                self.patrol.as_deref().unwrap_or(&[]),
            );
            draws.vxl_fxaa = self.canvas.config.display.vxl_fxaa;
            if let Some(view) = display_frame.fog.as_ref() {
                let (shroud_color, fog_opacity, smooth_edges) =
                    self.visuals
                        .config()
                        .map_or(([0; 3], 0.5, false), |config| {
                            let style = config.fog_visual();
                            (style.shroud_color, style.fog_opacity, style.smooth_edges)
                        });
                draws.set_fog(Some(geometry::FogRender {
                    view: view.clone(),
                    shroud_color,
                    smooth_edges,
                    fog_opacity,
                    shroud_mask: self.visuals.shroud_mask().cloned(),
                    fog_mask: self.visuals.fog_mask().cloned(),
                }));
            }
            self.visuals.append_light_stamps(
                &mut draws,
                camera,
                &display_frame,
                Some(&self.session.host),
            );
            append_effects_interpolated(
                &mut draws,
                camera,
                &self.terrain_index,
                &self.visuals,
                self.frame.frame,
                alpha,
            );
            self.visuals.append_trails(&mut draws, self.frame.frame);
            self.visuals.append_environment(
                &mut draws,
                camera,
                &display_frame,
                &self.terrain_index,
            );
            self.visuals
                .append_impact_flash(&mut draws, camera, tactical, &self.frame);
            let mut feedback =
                self.visuals
                    .config()
                    .and_then(|cfg| cfg.tactical.as_ref())
                    .map(|style| controls::tactical::Hud {
                        producer: self.sidebar.as_ref().and_then(|sidebar| {
                            controls::tactical::ProducerLabel::new(
                                sidebar.model().selection_rules(),
                                self.session.host.sim(),
                                self.visuals.config()?,
                                self.canvas.config.display.font_scale(
                                    self.canvas.layout.as_ref().map_or(1., |l| l.scale),
                                ),
                            )
                        }),
                        health_numbers: self.selection_preferences.health_numbers,
                        style,
                        frame: &display_frame,
                        groups: &self.groups,
                        hidden: self.visuals.hidden_entities(),
                        clip: tactical,
                        draws: Vec::new(),
                    });
            if self.canvas.config.display.action_lines
                && let Some(hud) = &feedback
            {
                self.controls.tactical.append_lines(
                    &mut draws,
                    camera,
                    hud,
                    controls::tactical::Orders {
                        scene: &self.visuals,
                        sim: self.session.host.sim(),
                        terrain: &self.terrain_index,
                        selection: &self.selected,
                    },
                );
            }
            append_meters_excluding(
                &mut draws,
                camera,
                &display_frame,
                &display_sprites,
                (
                    self.visuals.hidden_entities(),
                    Some((&self.visuals, &self.session.host)),
                ),
                &self.meter_colors,
                (&self.selected, hovered, feedback.as_mut()),
            );
            append_rally_points(
                &mut draws,
                camera,
                &self.session.host,
                &self.terrain_index,
                &self.selected,
                &display_frame,
                self.visuals.config(),
            );
            crate::window::debug_overlay::append(
                self.debug_overlay,
                &mut draws,
                &self.session.host,
                &self.selected,
            );
            if let Some(WorldPress::Formation { preview, .. }) = &self.world_pressed {
                append_formation_preview(&mut draws, camera, preview);
            }
            append_order_flash(
                self.visuals.config().and_then(|v| v.tactical.as_ref()),
                &mut draws,
                camera,
                &self.controls,
                now,
            );
            append_shortcuts(
                &mut draws,
                camera,
                &self.hotkeys,
                self.sidebar.as_ref().map(|s| s.model()),
            );
            if let Some(sidebar) = &self.sidebar {
                if let Some(entity) = sidebar.target_marker(self.frame.frame) {
                    append_target_indicator(&mut draws, &display_frame, entity);
                }
                if let Some((_, _, _, cells)) = &placement_preview {
                    self.visuals
                        .placement_cells(&mut draws, cells, preview_visible);
                }
            }
            if let Some(hud) = &mut feedback {
                self.controls.tactical.append_amounts(hud, camera);
                if let Some(config) = self.visuals.config() {
                    hud.append_ranges(
                        &mut draws,
                        (camera, &self.terrain_index),
                        &self.selected,
                        self.target_mode.is_some(),
                        placement_preview.as_ref().map(|(id, (x, y), _, _)| {
                            (
                                engine_render_proto::Handle(id.to_wire()),
                                [*x as f32 + 0.5, *y as f32 + 0.5],
                            )
                        }),
                        controls::tactical::RangeContext {
                            config,
                            sim: self.session.host.sim(),
                            examined: self.controls.tactical.examined,
                        },
                    );
                }
                let target = hovered.filter(|_| {
                    self.canvas.config.display.tooltips
                        && self.focused
                        && self.world_pressed.is_none()
                        && !self.canvas.modal()
                        && !input_dialog
                });
                if let Some(config) = self.visuals.config() {
                    hud.append_clocks(
                        self.session.host.sim(),
                        config,
                        self.canvas
                            .config
                            .display
                            .font_scale(self.canvas.layout.as_ref().map_or(1., |l| l.scale)),
                    );
                }
                self.controls
                    .tactical
                    .append_text(hud, now, self.cursor, target);
                append_sidebar_with_font(
                    &mut draws,
                    camera,
                    &hud.draws,
                    self.sidebar.as_ref().and_then(|s| s.font_path()),
                );
            }
            draws.set_world_clip(tactical);
            append_sidebar_with_font(
                &mut draws,
                camera,
                &canvas_draws,
                self.sidebar
                    .as_ref()
                    .and_then(|sidebar| sidebar.font_path()),
            );
            if self.overlay.help && self.canvas.modal() {
                let speed = format!(
                    "Alt+F3 Inspector   F5 Reload   {}/{} Speed",
                    self.hotkeys.label(controls::Action::Slower),
                    self.hotkeys.label(controls::Action::Faster)
                );
                inspector::append_lines(
                    &mut draws,
                    camera,
                    "MATCH CONTROLS",
                    [speed.as_str(), "Esc closes or cancels the active tool"],
                    false,
                );
            }
            if let Some(notice) = &self.reload_notice {
                let title = if notice.failed {
                    "NOTICE FAILED - ESC DISMISS"
                } else {
                    "NOTICE"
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
            if !front.draws.is_empty() {
                append_sidebar_with_font(
                    &mut draws,
                    camera,
                    &front.draws,
                    self.sidebar
                        .as_ref()
                        .and_then(|sidebar| sidebar.font_path()),
                );
            }
            let software_pointer = self.visuals.append_pointer(
                &mut draws,
                camera,
                self.cursor,
                pointer,
                self.canvas.config.display.pointer_scale(camera.size[1]),
                now,
            );
            gpu.update_terrain_animation(self.visuals.surface_cycle(display_frame.frame));
            if self.bug_report_pending {
                self.bug_report_pending = false;
                let screenshot = crate::window::bug_report::capture(
                    camera,
                    &self.terrain_geometry,
                    &mut draws,
                    gpu.terrain_cycle(),
                );
                let report = crate::window::bug_report::write(
                    &self.session.host,
                    camera,
                    &self.selected,
                    &self.previous_frame,
                    &self.frame,
                    screenshot,
                    self.spawn_inputs.as_ref(),
                );
                let (text, failed) = match report {
                    Ok(report) => (
                        format!(
                            "F9 report saved: {}{}",
                            report.path.display(),
                            report
                                .screenshot_warning
                                .map_or_else(String::new, |warning| format!("\n{warning}"))
                        ),
                        false,
                    ),
                    Err(error) => (format!("F9 report failed: {error}"), true),
                };
                self.reload_notice = Some(crate::window::reload::ReloadNotice {
                    text,
                    failed,
                    expires: Some(now + std::time::Duration::from_secs(8)),
                });
            }
            match gpu.render_presented(camera, &draws) {
                Ok(true) => {
                    gpu.window
                        .set_cursor_visible(!software_pointer || gpu.presentation_degraded());
                    if gpu.presentation_degraded() {
                        self.popups.invalidate();
                    } else {
                        self.popups.presented = front.buttons;
                    }
                    self.canvas.commit_presented(gpu.presentation_degraded());
                    if let Some(sidebar) = &mut self.sidebar {
                        sidebar.commit_canvas_presented(&self.selected);
                    }
                    self.display_camera = self.camera;
                    if !self.overlay.paused {
                        self.controls.tactical.advance_amounts();
                    }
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

#[cfg(test)]
mod tests {
    use super::{placement_anchor, redraw_alpha};
    use engine_render_proto::{
        RenderFramePacket,
        fog::{FogCell, FogMode, FogView},
    };
    use std::time::{Duration, Instant};

    fn packet(frame: u64, observer: Option<u32>, fog_observer: Option<u32>) -> RenderFramePacket {
        RenderFramePacket {
            frame,
            observer,
            fog: fog_observer.map(|obs| FogView {
                observer: obs,
                allied_houses: 1 << obs,
                mode: FogMode::ShroudAndFog,
                min: [0, 0],
                width: 1,
                height: 1,
                cells: std::sync::Arc::from([FogCell::Visible as u8]),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn subframe_interpolation_disabled_returns_exact_tick_alpha() {
        let prev = packet(4, Some(0), Some(0));
        let curr = packet(5, Some(0), Some(0));
        let period = Duration::from_millis(66);
        let now = Instant::now();
        let next = now + Duration::from_millis(33);
        assert_eq!(redraw_alpha(false, &prev, &curr, now, next, period), 1.0);
        let enabled = redraw_alpha(true, &prev, &curr, now, next, period);
        assert!(enabled > 0.4 && enabled < 0.6);
    }

    #[test]
    fn subframe_interpolation_snaps_on_gap_or_observer_mismatch() {
        let period = Duration::from_millis(66);
        let now = Instant::now();
        let next = now + Duration::from_millis(33);
        let prev = packet(3, Some(0), Some(0));
        let gap = packet(5, Some(0), Some(0));
        assert_eq!(redraw_alpha(true, &prev, &gap, now, next, period), 1.0);
        let curr_mismatch = packet(4, Some(1), Some(0));
        assert_eq!(
            redraw_alpha(true, &prev, &curr_mismatch, now, next, period),
            1.0
        );
    }

    #[test]
    fn placement_uses_input_camera_while_the_world_is_shaken() {
        use crate::{Camera, project_cell, terrain::TerrainIndex};
        use engine_render_proto::{Cell, TerrainPacket};
        let terrain = TerrainIndex::new(&TerrainPacket {
            cells: vec![
                Cell {
                    x: 0,
                    y: 0,
                    height: 0,
                    blocked: false,
                },
                Cell {
                    x: 1,
                    y: 0,
                    height: 0,
                    blocked: false,
                },
            ],
        });
        let input = Camera {
            center: project_cell(0, 0, 0),
            zoom: 1.0,
            size: [100.0; 2],
        };
        let shaken = Camera {
            center: project_cell(1, 0, 0),
            ..input
        };
        let cursor = [50.0, 50.0];
        assert_eq!(
            placement_anchor(&terrain, Some(&input), cursor),
            Some((0, 0))
        );
        assert_eq!(
            placement_anchor(&terrain, Some(&shaken), cursor),
            Some((1, 0))
        );
        assert_ne!(shaken.screen(project_cell(0, 0, 0)), cursor);
    }
}
