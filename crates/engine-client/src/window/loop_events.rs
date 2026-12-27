// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod redraw;

use super::{
    App, WorldPress,
    overlay::{self, EscapeRoute},
    sidebar::LOCAL_HOUSE,
    waits_for_first_order,
};
use crate::window::formation_lock::{FormationPointer, formation_pointer};
use crate::{
    Camera,
    gpu::Gpu,
    presentation::{PublishError, timing},
    project_entity,
};
use std::{collections::BTreeSet, error::Error, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    keyboard::{KeyCode, PhysicalKey},
    platform::modifier_supplement::KeyEventExtModifierSupplement,
    window::{Window, WindowId},
};

fn cursor_has_immediate_work(
    world_pressed: bool,
    right_pressed: bool,
    panning: bool,
    captured: bool,
    minimap_drag: bool,
) -> bool {
    world_pressed || right_pressed || panning || captured || minimap_drag
}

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
        if self.spawn_inputs.is_some() {
            let (x, y) = self.session.waypoints()[0];
            camera.center = crate::project_cell(x, y, self.terrain_index.height(x, y));
            camera.zoom = camera.zoom.max(1.5);
        } else if (self.sidebar.is_some() || self.center_on_observer)
            && let Some(unit) = self
                .frame
                .entities
                .iter()
                .find(|entity| entity.identity.controlled_by(LOCAL_HOUSE.0))
        {
            camera.center = project_entity(unit);
            camera.zoom = camera.zoom.max(1.5);
        }
        self.camera = Some(camera);
        if let Err(error) = self.refresh_canvas() {
            self.fail(event_loop, error);
            return;
        }
        self.center_tactical(camera.center);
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
        if self.comms_input(&event) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                self.focused = false;
                self.controls.type_key = Default::default();
                if let Some(gpu) = &self.gpu {
                    gpu.window.set_cursor_visible(true);
                }
                self.clear_pointer_capture();
                self.shift = false;
                self.control = false;
                self.alt = false;
            }
            WindowEvent::Focused(true) => self.focused = true,
            WindowEvent::CursorEntered { .. } => self.cursor_inside = true,
            WindowEvent::CursorLeft { .. } => {
                self.cursor_inside = false;
                if let Some(gpu) = &self.gpu {
                    gpu.window.set_cursor_visible(true);
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
                if let Some(camera) = &mut self.camera {
                    camera.size = [size.width.max(1) as f32, size.height.max(1) as f32];
                }
                self.display_camera = None;
                self.clear_pointer_capture();
                self.canvas.invalidate_presented();
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.invalidate_canvas_presented();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.display_camera = None;
                self.clear_pointer_capture();
                self.canvas.invalidate_presented();
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.invalidate_canvas_presented();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let next = [position.x as f32, position.y as f32];
                if next == self.cursor {
                    return;
                }
                if self.input_dialog() || self.canvas.presented_budget_exceeded() {
                    self.cursor = next;
                    return;
                }
                if !cursor_has_immediate_work(
                    self.world_pressed.is_some(),
                    self.right_pressed.is_some(),
                    self.pan.is_some(),
                    self.canvas.capture.is_some(),
                    self.dragging_minimap,
                ) {
                    self.cursor = next;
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
                let formation_action = formation_pointer(
                    self.canvas.modal() || self.canvas.presented_modal(),
                    self.canvas.presented_hit(next).is_none()
                        && self.hud_layout().is_some_and(|layout| {
                            crate::ui_canvas::layout::contains(layout.tactical, next)
                        }),
                );
                if formation_action == FormationPointer::Cancel
                    && matches!(
                        self.world_pressed.as_ref(),
                        Some(WorldPress::Formation { .. })
                    )
                {
                    self.clear_pointer_capture();
                }
                let formation_point = self
                    .hud_layout()
                    .and_then(|layout| {
                        super::controls::clipped_drag(layout.tactical, next, next)
                            .map(|(_, end)| end)
                    })
                    .unwrap_or(next);
                if let Some(mut pressed) = self.world_pressed.take() {
                    if let WorldPress::Formation { path, dirty, .. } = &mut pressed
                        && formation_action == FormationPointer::Sample
                        && let Some(camera) = self.display_camera
                        && path.push(camera.world(formation_point))
                    {
                        *dirty = true;
                    }
                    self.world_pressed = Some(pressed);
                }
                if self.dragging_minimap {
                    self.pan_minimap(next);
                }
                if let Some(capture) = self.canvas.capture.as_ref()
                    && capture.button == winit::event::MouseButton::Left
                {
                    self.canvas_slider(capture.node, event_loop);
                }
                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
                return;
            }
            WindowEvent::MouseInput { button, state, .. } => {
                if self.input_dialog() {
                    self.clear_pointer_capture();
                    return;
                }
                if self.display_camera.is_none() {
                    return;
                }
                if self.canvas_pointer(button, state, event_loop) {
                    if let Some(gpu) = &self.gpu {
                        gpu.window.request_redraw();
                    }
                    return;
                }
                self.click(button, state);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.input_dialog() {
                    return;
                }
                if self.canvas.presented_budget_exceeded() {
                    return;
                }
                if self.display_camera.is_none() {
                    return;
                }
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / 60.0,
                };
                if let Some(id) = self.canvas.presented_hit(self.cursor) {
                    if !self.canvas.presented_disabled(id)
                        && self.canvas.eligible_now_with_frame(
                            &self.session.host,
                            &self.frame,
                            &self.selected,
                            id,
                            self.sidebar.as_ref(),
                        )
                        && let Some(sidebar) = &mut self.sidebar
                    {
                        sidebar.canvas_grid_scroll(id, (-amount).round() as i32);
                    }
                } else if !self.canvas.presented_modal()
                    && self.canvas.presented_layout().is_some_and(|layout| {
                        crate::ui_canvas::layout::contains(layout.tactical, self.cursor)
                    })
                    && let Some(camera) = &mut self.camera
                {
                    camera.zoom_at(self.cursor, 1.2_f32.powf(amount));
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.shift = m.state().shift_key();
                self.control = m.state().control_key();
                self.alt = m.state().alt_key();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Released => {
                if let PhysicalKey::Code(code) = event.physical_key
                    && self.controls.type_key.release(code, Instant::now())
                    && !self.canvas.modal()
                    && !self.controls.confirm_exit
                    && !self.controls.diplomacy
                    && !self.hotkeys.editing()
                {
                    self.key(super::controls::WindowKey::Action(
                        super::controls::Action::SelectType,
                    ));
                }
                if let PhysicalKey::Code(code) = event.physical_key
                    && self.formation_key == Some(code)
                {
                    self.formation_key = None;
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } if event.state == ElementState::Pressed && !event.repeat => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if self.hotkeys.edit_key(code, &event.key_without_modifiers()) {
                        return;
                    }
                    if self.controls.confirm_exit {
                        if matches!(code, KeyCode::Enter | KeyCode::Escape) {
                            self.controls.confirm_exit = false;
                        }
                        if code == KeyCode::Enter {
                            self.overlay_action(overlay::Action::Exit, event_loop);
                        }
                        return;
                    }
                    if self.controls.diplomacy {
                        if matches!(code, KeyCode::Tab | KeyCode::Escape) {
                            self.controls.diplomacy = false;
                        }
                        return;
                    }
                    if self.canvas.modal() {
                        match code {
                            KeyCode::KeyK => self.hotkeys.edit(),
                            KeyCode::Escape => {
                                if let Some(id) = self.canvas.escape_overlay() {
                                    self.canvas_toggle(id);
                                }
                            }
                            KeyCode::F1 => self.canvas_command("Help", event_loop),
                            KeyCode::F3 => self.canvas_command("Inspector", event_loop),
                            KeyCode::F4 => self.debug_overlay = !self.debug_overlay,
                            KeyCode::F5 => self.canvas_command("Reload", event_loop),
                            KeyCode::F6 => self.canvas_command("Slower", event_loop),
                            KeyCode::F7 => self.canvas_command("Faster", event_loop),
                            KeyCode::F9 => self.bug_report_pending = true,
                            _ => {}
                        }
                        if let Some(gpu) = &self.gpu {
                            gpu.window.request_redraw();
                        }
                        return;
                    }
                    if code == KeyCode::Escape
                        && let Some(id) = self.canvas.escape_overlay()
                    {
                        self.canvas_toggle(id);
                        return;
                    }
                    match code {
                        KeyCode::Tab => {
                            self.clear_pointer_capture();
                            self.controls.diplomacy = true;
                        }
                        KeyCode::KeyK if self.control => {
                            self.clear_pointer_capture();
                            self.hotkeys.edit()
                        }
                        KeyCode::F4 if self.shift => self.debug_overlay = !self.debug_overlay,
                        KeyCode::F1 | KeyCode::F2 | KeyCode::F3 | KeyCode::F4 if !self.alt => {
                            let index = match code {
                                KeyCode::F1 => 0,
                                KeyCode::F2 => 1,
                                KeyCode::F3 => 2,
                                _ => 3,
                            };
                            self.controls.follow = None;
                            if self.control {
                                self.controls.bookmarks[index] =
                                    self.camera.as_ref().map(|c| c.center);
                            } else if let Some(p) = self.controls.bookmarks[index]
                                && let Some(c) = &mut self.camera
                            {
                                c.center = p;
                            }
                        }
                        KeyCode::F9 => self.bug_report_pending = true,
                        KeyCode::F6 => self.change_speed(false),
                        KeyCode::F7 => self.change_speed(true),
                        KeyCode::F3 if self.reload.is_some() => self.toggle_inspector(),
                        KeyCode::F5 if self.reload.is_some() => self.reload_scenario(),
                        KeyCode::Escape => match overlay::escape_route(
                            false,
                            self.reload_notice.is_some(),
                            self.active_tool(),
                        ) {
                            EscapeRoute::DismissNotice => self.reload_notice = None,
                            EscapeRoute::CancelTool => {
                                self.key(super::controls::WindowKey::Escape);
                            }
                            EscapeRoute::Open => {
                                if let Some(id) = self.canvas.default_overlay() {
                                    self.canvas_toggle(id);
                                }
                            }
                            EscapeRoute::Close => unreachable!(),
                        },
                        KeyCode::F1 => self.canvas_command("Help", event_loop),
                        KeyCode::PageUp | KeyCode::PageDown if self.inspector.is_some() => {
                            if let Some(inspector) = &mut self.inspector {
                                inspector.page(code == KeyCode::PageUp);
                            }
                        }
                        code => {
                            if let Some(key) =
                                self.hotkeys.resolve(code, &event.key_without_modifiers())
                            {
                                if is_synthetic
                                    && matches!(
                                        key,
                                        super::controls::WindowKey::Action(
                                            super::controls::Action::FormationLine
                                                | super::controls::Action::FormationLock
                                        )
                                    )
                                {
                                    return;
                                }
                                if key
                                    == super::controls::WindowKey::Action(
                                        super::controls::Action::FormationLine,
                                    )
                                {
                                    if !self.control && !self.alt {
                                        self.formation_key = Some(code);
                                    }
                                } else {
                                    if key
                                        == super::controls::WindowKey::Action(
                                            super::controls::Action::SelectType,
                                        )
                                    {
                                        if !is_synthetic {
                                            self.controls.type_key.press(code, Instant::now());
                                        }
                                    } else {
                                        self.key(key);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.redraw(event_loop);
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
        if self.overlay.paused
            || (self.canvas.modal() && self.overlay.policy == super::overlay::ClockPolicy::Local)
        {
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
        // Service overdue ticks before the next present. The frozen deadline
        // and advance_deadline's stall reset bound this loop even on a slow GPU.
        while now >= self.next_tick && self.gpu.is_some() {
            let result = self
                .orders
                .pop_front()
                .map(|input| input.resolve(&self.session.host))
                .transpose()
                .map(Option::flatten)
                .map_err(Box::<dyn Error>::from)
                .and_then(|input| {
                    let commands = input
                        .as_ref()
                        .map_or(&[][..], |(commands, _)| commands.as_slice());
                    let receipts = self.session.host.step_with_ability_receipts(commands)?;
                    Ok((input, receipts))
                });
            let (input, receipts) = match result {
                Ok(result) => result,
                Err(e) => {
                    self.fail(event_loop, e);
                    return;
                }
            };
            if let Some(inspector) = &mut self.inspector {
                inspector.observe(&self.session.host);
            }
            self.canvas_cast.after_step(
                &self.session.host,
                input.as_ref().and_then(|(commands, _)| commands.first()),
                receipts.single(0),
            );
            self.canvas_cast
                .submit_context(&self.session.host, &mut self.orders);
            if let Some((commands, target)) = input
                && let Some(command) = commands.first()
            {
                let rejection = receipts.rejection(0);
                let failed = rejection.is_some();
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.command_submitted(command, &self.session.host, failed);
                }
                if let Some((step, target)) = target {
                    self.canvas_cast.target_submitted(step, target);
                }
                self.order_rejected = target.is_none() && failed;
                if let Some(style) = self.visuals.config().and_then(|c| c.tactical.as_ref()) {
                    self.controls.tactical.submitted(
                        style,
                        command,
                        self.session.host.sim().frame(),
                        failed,
                        now,
                    );
                }
                if self.audio.is_some() {
                    self.audio_feedback.submitted(
                        &self.session.host,
                        &self.frame,
                        command,
                        rejection,
                    );
                }
            }
            if let Some(feedback) = self
                .canvas_cast
                .observe_target_submission(&self.session.host)
                && let Some(sidebar) = &mut self.sidebar
            {
                sidebar.set_feedback(feedback, self.session.host.sim().frame());
            }
            self.session.host.snapshot_for_into(
                LOCAL_HOUSE,
                Some(&self.frame),
                &mut self.previous_frame,
            );
            std::mem::swap(&mut self.frame, &mut self.previous_frame);
            let frame_number = self.frame.frame;
            let cues = std::mem::replace(
                &mut self.frame.transient_fx,
                engine_render_proto::fx::CueFrame {
                    frame: frame_number,
                    ..Default::default()
                },
            );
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
            let owned: BTreeSet<_> = self
                .frame
                .entities
                .iter()
                .filter(|entity| entity.identity.controlled_by(LOCAL_HOUSE.0))
                .map(|entity| entity.handle)
                .collect();
            self.selected.retain(|handle| owned.contains(handle));
            self.refresh_formation_selection();
            if !self.formation_locks.is_empty() {
                self.formation_locks.retain(&owned);
            }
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

#[cfg(test)]
mod cursor_tests {
    use super::cursor_has_immediate_work;

    #[test]
    fn idle_motion_waits_for_regular_redraw_but_drags_update_immediately() {
        assert!(!cursor_has_immediate_work(
            false, false, false, false, false
        ));
        assert!(cursor_has_immediate_work(true, false, false, false, false));
        assert!(cursor_has_immediate_work(false, true, false, false, false));
        assert!(cursor_has_immediate_work(false, false, true, false, false));
        assert!(cursor_has_immediate_work(false, false, false, true, false));
        assert!(cursor_has_immediate_work(false, false, false, false, true));
    }
}
