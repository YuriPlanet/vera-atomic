// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    App, WorldPress, waits_for_first_order,
    window_controls::{
        append_context_cursor, append_order_flash, append_rally_points, append_shortcuts,
    },
    window_input::skill_rejected,
    window_inspector, window_outcome,
    window_overlay::{self, Action as OverlayAction, EscapeRoute},
    window_sidebar::LOCAL_HOUSE,
    window_visuals::{append_effects, append_meters, append_target_indicator},
};
use engine_client::{
    Camera, geometry,
    gpu::Gpu,
    presentation::{PublishError, timing},
    project_entity,
    sidebar_render::{append_footprint, append_sidebar, append_sidebar_with_font},
};
use engine_render_proto::Handle;
use std::{collections::BTreeSet, error::Error, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    keyboard::{KeyCode, PhysicalKey},
    platform::modifier_supplement::KeyEventExtModifierSupplement,
    window::{Window, WindowId},
};

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let window = match event_loop.create_window(
            Window::default_attributes()
                .with_title(self.title())
                .with_inner_size(winit::dpi::LogicalSize::new(
                    self.window_size[0],
                    self.window_size[1],
                )),
        ) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.fail(event_loop, e);
                return;
            }
        };
        let size = window.inner_size();
        let mut camera = Camera::fit(
            self.session.host.terrain(),
            [size.width.max(1) as f32, size.height.max(1) as f32],
        );
        if (self.sidebar.is_some() || self.center_on_observer)
            && let Some(unit) = self
                .frame
                .entities
                .iter()
                .find(|entity| entity.house == LOCAL_HOUSE.0)
        {
            camera.center = project_entity(unit);
            camera.zoom = camera.zoom.max(1.5);
        }
        self.camera = Some(camera);
        if self.sidebar.is_some() {
            self.center_tactical(camera.center);
        }
        match pollster::block_on(Gpu::new(
            event_loop.owned_display_handle(),
            window,
            &self.terrain_geometry,
            &self.cache_stats,
        )) {
            Ok(gpu) => {
                gpu.window.request_redraw();
                self.gpu = Some(gpu);
                self.shown_title = Some(self.title_state());
                self.next_tick = Instant::now() + self.tick_period;
                self.next_redraw = Instant::now();
            }
            Err(e) => self.fail(event_loop, e),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                self.focused = false;
                self.clear_pointer_capture();
                self.shift = false;
                self.control = false;
                self.alt = false;
            }
            WindowEvent::Focused(true) => self.focused = true,
            WindowEvent::CursorEntered { .. } => self.cursor_inside = true,
            WindowEvent::CursorLeft { .. } => self.cursor_inside = false,
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
                if let Some(camera) = &mut self.camera {
                    camera.size = [size.width.max(1) as f32, size.height.max(1) as f32];
                }
                self.display_camera = None;
                self.clear_pointer_capture();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.display_camera = None;
                self.clear_pointer_capture();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let next = [position.x as f32, position.y as f32];
                if next == self.cursor {
                    return;
                }
                if self.overlay.open {
                    self.cursor = next;
                    if let Some(gpu) = &self.gpu {
                        gpu.window.request_redraw();
                    }
                    return;
                }
                if let Some(start) = self.right_pressed
                    && !self.right_dragged
                    && (start[0] - next[0]).hypot(start[1] - next[1]) >= 5.0
                {
                    self.right_dragged = true;
                    self.pan = Some(start);
                }
                if let (Some(old), Some(camera)) = (&mut self.pan, &mut self.camera) {
                    camera.center[0] -= (next[0] - old[0]) / camera.zoom;
                    camera.center[1] -= (next[1] - old[1]) / camera.zoom;
                    *old = next;
                }
                self.cursor = next;
                if self.dragging_minimap {
                    self.pan_minimap(next);
                }
                if (self
                    .world_pressed
                    .as_ref()
                    .and_then(WorldPress::selection_origin)
                    .is_some()
                    || self.pan.is_some()
                    || self.target_mode.is_some()
                    || self.tactical_mode.is_some()
                    || self
                        .sidebar
                        .as_ref()
                        .is_some_and(|sidebar| sidebar.target.is_some())
                    || self
                        .sidebar
                        .as_ref()
                        .is_some_and(|sidebar| sidebar.preview.is_some()))
                    && let Some(gpu) = &self.gpu
                {
                    gpu.window.request_redraw();
                }
                return;
            }
            WindowEvent::MouseInput { button, state, .. } => {
                if self.display_camera.is_none() {
                    return;
                }
                if self.overlay.open {
                    if button == winit::event::MouseButton::Left {
                        let size = self
                            .camera
                            .as_ref()
                            .map_or([0.0, 0.0], |camera| camera.size);
                        if state == ElementState::Pressed {
                            self.overlay.press(size, self.cursor);
                        } else if let Some(action) = self.overlay.release(size, self.cursor) {
                            self.overlay_action(action, event_loop);
                        }
                    }
                    if let Some(gpu) = &self.gpu {
                        gpu.window.request_redraw();
                    }
                    return;
                }
                let Some(layout) = self.hud_layout() else {
                    return;
                };
                let right_down = self.right_pressed.is_some()
                    || self
                        .sidebar_pressed
                        .as_ref()
                        .is_some_and(|pressed| pressed.button == winit::event::MouseButton::Right);
                let left_down = self.world_pressed.is_some()
                    || self.dragging_minimap
                    || self
                        .sidebar_pressed
                        .as_ref()
                        .is_some_and(|pressed| pressed.button == winit::event::MouseButton::Left);
                let command = super::window_command_strip::hit(&layout, self.cursor);
                let in_strip = super::window_command_strip::contains(&layout, self.cursor);
                let in_control = in_strip || window_overlay::settings_hit(&layout, self.cursor);
                if state == ElementState::Released && button == winit::event::MouseButton::Left {
                    let dragged = self
                        .world_pressed
                        .as_ref()
                        .and_then(WorldPress::selection_origin)
                        .is_some_and(|start| {
                            (start[0] - self.cursor[0]).hypot(start[1] - self.cursor[1]) >= 5.0
                        });
                    if super::window_command_strip::cancel_world_release(
                        in_control,
                        self.world_pressed.is_some(),
                        dragged,
                    ) {
                        self.world_pressed = None;
                        if let Some(gpu) = &self.gpu {
                            gpu.window.request_redraw();
                        }
                        return;
                    }
                }
                if state == ElementState::Released
                    && button == winit::event::MouseButton::Right
                    && super::window_command_strip::cancel_world_release(
                        in_control,
                        self.right_pressed.is_some(),
                        self.right_dragged,
                    )
                {
                    self.right_pressed = None;
                    self.right_dragged = false;
                    self.pan = None;
                    return;
                }
                if super::window_command_strip::blocks_new_press(in_control, button, state) {
                    return;
                }
                match window_overlay::pointer_route(
                    button,
                    state,
                    right_down,
                    left_down,
                    self.settings_pressed || self.strip_pressed,
                    in_control,
                ) {
                    window_overlay::PointerRoute::Block => return,
                    window_overlay::PointerRoute::BeginSettings => {
                        if in_strip {
                            self.strip_pressed = true;
                            self.command_pressed = command;
                        } else {
                            self.settings_pressed = true;
                        }
                        if let Some(gpu) = &self.gpu {
                            gpu.window.request_redraw();
                        }
                        return;
                    }
                    window_overlay::PointerRoute::EndSettings(hit) => {
                        if self.strip_pressed {
                            self.strip_pressed = false;
                            let availability = super::window_command_strip::available(
                                &self.session.host,
                                &self.frame,
                                &self.selected,
                                self.sidebar.as_ref(),
                            );
                            if let Some(key) = self.command_pressed.take().and_then(|pressed| {
                                super::window_command_strip::released(
                                    pressed,
                                    command,
                                    availability,
                                )
                            }) {
                                self.key(key);
                            }
                        } else {
                            self.settings_pressed = false;
                            if hit && window_overlay::settings_hit(&layout, self.cursor) {
                                self.overlay_open();
                            }
                        }
                        if let Some(gpu) = &self.gpu {
                            gpu.window.request_redraw();
                        }
                        return;
                    }
                    window_overlay::PointerRoute::World => {}
                }
                if let Err(error) = self.refresh_sidebar() {
                    self.fail(event_loop, error);
                    return;
                }
                self.click(button, state);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.overlay.open {
                    return;
                }
                if self.hud_layout().is_some_and(|layout| {
                    super::window_command_strip::contains(&layout, self.cursor)
                        || window_overlay::settings_hit(&layout, self.cursor)
                }) {
                    return;
                }
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 80.0,
                };
                if let Some(sidebar) = &mut self.sidebar
                    && let Some(camera) = &self.camera
                    && sidebar.contains(camera.size.map(|value| value as u32), self.cursor)
                {
                    sidebar.scroll((-amount).round() as i32);
                } else if let Some(camera) = &mut self.camera {
                    camera.zoom_at(self.cursor, 1.2_f32.powf(amount));
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.shift = m.state().shift_key();
                self.control = m.state().control_key();
                self.alt = m.state().alt_key();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if self.overlay.open {
                        match code {
                            KeyCode::Escape => {
                                self.overlay_action(OverlayAction::Continue, event_loop)
                            }
                            KeyCode::F1 => self.overlay_action(OverlayAction::Help, event_loop),
                            KeyCode::F3 => {
                                self.overlay_action(OverlayAction::Inspector, event_loop)
                            }
                            KeyCode::F5 => self.overlay_action(OverlayAction::Reload, event_loop),
                            KeyCode::F6 => self.overlay_action(OverlayAction::Slower, event_loop),
                            KeyCode::F7 => self.overlay_action(OverlayAction::Faster, event_loop),
                            _ => {}
                        }
                        if let Some(gpu) = &self.gpu {
                            gpu.window.request_redraw();
                        }
                        return;
                    }
                    match code {
                        KeyCode::F6 => self.change_speed(false),
                        KeyCode::F7 => self.change_speed(true),
                        KeyCode::F3 if self.reload.is_some() => self.toggle_inspector(),
                        KeyCode::F5 if self.reload.is_some() => self.reload_sandbox(),
                        KeyCode::Escape => match window_overlay::escape_route(
                            false,
                            self.reload_notice.is_some(),
                            self.active_tool(),
                        ) {
                            EscapeRoute::DismissNotice => self.reload_notice = None,
                            EscapeRoute::CancelTool => {
                                self.key(super::window_controls::WindowKey::Escape)
                            }
                            EscapeRoute::Open => self.overlay_open(),
                            EscapeRoute::Close => unreachable!(),
                        },
                        KeyCode::F1 => {
                            self.overlay_open();
                            self.overlay.help = true;
                        }
                        KeyCode::PageUp | KeyCode::PageDown if self.inspector.is_some() => {
                            if let Some(inspector) = &mut self.inspector {
                                inspector.page(code == KeyCode::PageUp);
                            }
                        }
                        code => {
                            if let Some(key) =
                                self.hotkeys.resolve(code, &event.key_without_modifiers())
                            {
                                self.key(key);
                            }
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if self
                    .reload_notice
                    .as_ref()
                    .and_then(|notice| notice.expires)
                    .is_some_and(|end| Instant::now() >= end)
                {
                    self.reload_notice = None;
                }
                if let Err(error) = self.refresh_sidebar() {
                    self.fail(event_loop, error);
                    return;
                }
                let outcome = self.session.host.sim().house_outcome(LOCAL_HOUSE);
                let now = Instant::now();
                self.shake.advance(now);
                let world_camera = self.world_camera();
                let alpha = if self.previous_frame.frame.checked_add(1) == Some(self.frame.frame) {
                    timing::alpha(now, self.next_tick, self.tick_period)
                } else {
                    1.0
                };
                let (display_frame, mut display_sprites) = timing::interpolate(
                    &self.previous_frame,
                    &self.frame,
                    &self.visuals.sprites,
                    alpha,
                );
                if let Err(error) = self.visuals.interpolate_facing(&mut display_sprites, alpha) {
                    self.fail(event_loop, error);
                    return;
                }
                self.visuals
                    .apply_cloak(&mut display_sprites, self.frame.frame, alpha);
                let Some(layout) = self.hud_layout() else {
                    return;
                };
                let over_world = self.cursor_inside
                    && engine_client::sidebar::hud_layout::HudLayout::contains(
                        layout.tactical,
                        self.cursor,
                    )
                    && !window_overlay::settings_hit(&layout, self.cursor);
                let picked = world_camera
                    .as_ref()
                    .filter(|_| over_world)
                    .and_then(|camera| self.pick_at(camera, &display_frame, &display_sprites));
                let context = world_camera
                    .as_ref()
                    .filter(|_| over_world)
                    .map(|camera| self.context_cursor(camera, picked));
                let hovered = picked.map(|id| Handle(id.to_wire()));
                let command_availability = super::window_command_strip::available(
                    &self.session.host,
                    &self.frame,
                    &self.selected,
                    self.sidebar.as_ref(),
                );
                if let (Some(camera), Some(gpu)) = (&world_camera, &mut self.gpu) {
                    let mut draws = geometry::build_with_sprites(
                        camera,
                        &self.terrain_index,
                        &self.terrain_geometry,
                        (&display_frame, &self.visual_alpha, &display_sprites),
                        &self.selected,
                        self.world_pressed
                            .as_ref()
                            .and_then(WorldPress::selection_origin)
                            .and_then(|start| {
                                super::window_controls::clipped_drag(
                                    layout.tactical,
                                    start,
                                    self.cursor,
                                )
                            }),
                        self.patrol.as_deref().unwrap_or(&[]),
                    );
                    append_effects(
                        &mut draws,
                        camera,
                        &self.terrain_index,
                        &self.visuals,
                        self.frame.frame,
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
                    append_order_flash(&mut draws, camera, &self.controls, now);
                    append_shortcuts(&mut draws, camera, &self.hotkeys);
                    if let Some(sidebar) = &self.sidebar {
                        if let Some(entity) = sidebar.target_marker(self.frame.frame) {
                            append_target_indicator(&mut draws, &display_frame, entity);
                        }
                        if sidebar.preview.is_some() && over_world {
                            let anchor = self.terrain_index.pick_cell(camera, self.cursor);
                            let cells =
                                sidebar.footprint(&self.session.host, &self.terrain_index, anchor);
                            append_footprint(&mut draws, &cells);
                        }
                        if let Some(sidebar_layout) = &sidebar.layout {
                            append_sidebar_with_font(
                                &mut draws,
                                camera,
                                &sidebar_layout.draws,
                                sidebar.font_path(),
                            );
                            if let (Some(minimap), Some(outer), Some(inner)) =
                                (&mut self.minimap, layout.radar_outer, layout.radar_inner)
                            {
                                append_sidebar(
                                    &mut draws,
                                    camera,
                                    &minimap.draws(
                                        outer,
                                        inner,
                                        layout.tactical,
                                        camera,
                                        &display_frame,
                                    ),
                                );
                            }
                            append_sidebar_with_font(
                                &mut draws,
                                camera,
                                &sidebar_layout.tooltip(self.cursor),
                                sidebar.font_path(),
                            );
                        }
                    }
                    if let Some(kind) = context {
                        append_context_cursor(&mut draws, camera, self.cursor, kind);
                    }
                    window_outcome::append(&mut draws, camera, outcome);
                    append_sidebar(&mut draws, camera, &window_overlay::settings_draws(&layout));
                    append_sidebar(
                        &mut draws,
                        camera,
                        &super::window_command_strip::draws(
                            &layout,
                            command_availability,
                            self.command_pressed,
                        ),
                    );
                    if let Some(notice) = &self.reload_notice {
                        let title = if notice.failed {
                            "F5 RELOAD FAILED - ESC DISMISS"
                        } else {
                            "F5 SANDBOX RELOAD"
                        };
                        window_inspector::append_lines(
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
                    if self.overlay.open {
                        append_sidebar(
                            &mut draws,
                            camera,
                            &self.overlay.draws(camera.size, self.tps),
                        );
                    }
                    match gpu.render_presented(camera, &draws) {
                        Ok(true) => {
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
                return;
            }
            _ => {}
        }
        self.update_title();
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Windows can dispatch one more AboutToWait while the loop is exiting.
        if event_loop.exiting() {
            return;
        }
        if self.overlay.paused {
            let now = Instant::now();
            self.next_tick = now + self.tick_period;
            if now >= self.next_redraw {
                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
                self.next_redraw = now + timing::REDRAW_INTERVAL;
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_redraw));
            return;
        }
        // Start the recording with an actual order, regardless of how long the
        // player spends arranging the view and selection before that order.
        if waits_for_first_order(
            self.recording,
            self.ticks,
            !self.orders.is_empty() || self.session.host.has_ai(),
        ) {
            self.next_tick = Instant::now() + self.tick_period;
            if Instant::now() >= self.next_redraw {
                self.tick_camera(Instant::now());
                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
                self.next_redraw = Instant::now() + timing::REDRAW_INTERVAL;
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_redraw));
            return;
        }
        let now = Instant::now();
        if now >= self.next_tick && self.gpu.is_some() {
            let result = self
                .orders
                .pop_front()
                .map(|input| input.resolve(&self.session.host))
                .transpose()
                .map(Option::flatten)
                .map_err(Box::<dyn Error>::from)
                .and_then(|input| {
                    let command = input.as_ref().map(|(command, _)| command);
                    if let Some(command) = command {
                        self.session.host.step(std::slice::from_ref(command))?;
                    } else {
                        self.session.host.step(&[])?;
                    }
                    Ok(input)
                });
            let input = match result {
                Ok(input) => input,
                Err(e) => {
                    self.fail(event_loop, e);
                    return;
                }
            };
            if let Some(inspector) = &mut self.inspector {
                inspector.observe(&self.session.host);
            }
            if let Some((command, target)) = input {
                let skill_rejected = skill_rejected(&self.session.host, &command);
                let mut rejected = skill_rejected;
                if let Some(sidebar) = &mut self.sidebar {
                    rejected = sidebar.command_submitted(&command, &self.session.host, rejected);
                    if let Some((step, target)) = target {
                        sidebar.target_submitted(step, target);
                    }
                }
                self.order_rejected =
                    target.is_none() && (self.session.order_rejected() || rejected);
                if self.audio.is_some() {
                    self.audio_feedback.submitted(
                        &self.session.host,
                        &self.frame,
                        &command,
                        rejected || self.session.order_rejected(),
                    );
                }
            }
            if let Some(sidebar) = &mut self.sidebar {
                sidebar.observe_target_submission(&self.session.host);
            }
            let current = self
                .session
                .host
                .snapshot_for(LOCAL_HOUSE, Some(&self.frame));
            self.previous_frame = std::mem::replace(&mut self.frame, current);
            let frame_number = self.frame.frame;
            let cues = std::mem::replace(
                &mut self.frame.transient_fx,
                engine_render_proto::fx::CueFrame {
                    frame: frame_number,
                    ..Default::default()
                },
            );
            if let Some(minimap) = &mut self.minimap {
                minimap.observe(&cues);
            }
            let result = self.presentation.publish(&cues);
            let result = if result == Err(PublishError::FrameGap) {
                self.presentation
                    .skip_gap(cues.frame)
                    .and_then(|()| self.presentation.publish(&cues))
            } else {
                result
            };
            if let Err(error) = result
                && error != PublishError::Capacity
            {
                eprintln!("presentation cue delivery error: {error:?}");
            }
            if let Err(error) = self.deliver_cues() {
                self.fail(event_loop, error);
                return;
            }
            let live: BTreeSet<_> = self
                .frame
                .entities
                .iter()
                .map(|entity| entity.handle)
                .collect();
            self.selected.retain(|handle| live.contains(handle));
            self.ticks += 1;
            self.next_tick = timing::advance_deadline(self.next_tick, now, self.tick_period);
            self.update_title();
            if self.recording && self.frames.is_some_and(|limit| self.ticks >= limit) {
                event_loop.exit();
                return;
            }
            if let Some(gpu) = &self.gpu {
                gpu.window.request_redraw();
            }
        }
        if now >= self.next_redraw {
            self.tick_camera(now);
            if let Some(gpu) = &self.gpu {
                gpu.window.request_redraw();
            }
            self.next_redraw =
                timing::advance_deadline(self.next_redraw, now, timing::REDRAW_INTERVAL);
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_tick.min(self.next_redraw)));
    }
}
