// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod redraw;
mod view;
pub(super) use view::ViewClock;

use super::{
    App, WorldPress,
    controls::{Action, ReservedKey, Trigger, WindowKey},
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
use std::{error::Error, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    keyboard::{KeyCode, PhysicalKey},
    platform::modifier_supplement::KeyEventExtModifierSupplement,
    window::WindowId,
};

fn cursor_has_immediate_work(
    world_pressed: bool,
    pointer: bool,
    captured: bool,
    minimap_drag: bool,
) -> bool {
    world_pressed || pointer || captured || minimap_drag
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let window = match event_loop.create_window(self.window_attributes()) {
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
        } else if (self.sidebar.is_some() || self.center_on_observer)
            && let Some(unit) = self
                .frame
                .entities
                .iter()
                .find(|entity| entity.identity.controlled_by(LOCAL_HOUSE.0))
        {
            camera.center = project_entity(unit);
        }
        self.camera = Some(camera);
        if self.center_on_observer || self.sidebar.is_some() {
            camera.zoom = self.base_zoom();
            self.camera = Some(camera);
        }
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
                match super::presenter::Presenter::new(gpu) {
                    Ok(presenter) => self.gpu = Some(presenter),
                    Err(error) => return self.fail(event_loop, error),
                }
                self.shown_title = Some(self.title_state());
                self.next_tick = Instant::now() + self.tick_period;
                self.next_redraw = Instant::now();
            }
            Err(e) => self.fail(event_loop, e),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        // Synchronize interaction with the last actual present. Idle pointer
        // traffic and additional redraw requests must never stall the simulation.
        let fence = !matches!(
            event,
            WindowEvent::RedrawRequested | WindowEvent::CursorMoved { .. }
        );
        if let Err(error) = self.finish_present(fence) {
            return self.fail(event_loop, error);
        }
        if fence
            && self.view_clock.pending
            && let Err(error) = self.flush_view()
        {
            return self.fail(event_loop, error);
        }
        if self.popups.result.finished()
            && matches!(
                &event,
                WindowEvent::KeyboardInput { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::Ime(_)
            )
        {
            return;
        }
        if !self.session.host.spectating() && self.comms_input(&event) {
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
                if let Err(e) = self.resize_viewport([size.width, size.height]) {
                    self.fail(event_loop, e);
                    return;
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => self.invalidate_viewport(),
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
                    self.controls.pointer.is_some(),
                    self.canvas.capture.is_some(),
                    self.dragging_minimap,
                ) {
                    self.cursor = next;
                    return;
                }
                if let Some(pointer) = &mut self.controls.pointer {
                    pointer.sample(next);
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
                    pressed.sample_selection(next);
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
                if !self.popup_pointer(button, state, event_loop) {
                    let source = Trigger::Button(button);
                    self.device_input(source, source, state, 1., |app, b, s| {
                        app.canvas_pointer(b, s, event_loop)
                    });
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / 60.,
                };
                if !amount.is_finite() || amount == 0. {
                    return;
                }
                let wheel = Trigger::Wheel(amount > 0.);
                if self.hotkeys.edit_input(wheel, self.mods()) {
                    self.popups.invalidate();
                    return;
                }
                if self.controls.diplomacy && self.action_for(wheel) == Some(Action::Diplomacy) {
                    self.toggle_diplomacy();
                    return;
                }
                if self.controls.diplomacy {
                    self.popups
                        .scroll((-amount.signum() * amount.abs().ceil().min(8.)) as isize);
                    return;
                }
                if self.input_dialog()
                    || self.canvas.presented_budget_exceeded()
                    || self.display_camera.is_none()
                {
                    return;
                }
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
                {
                    self.device_input(
                        wheel,
                        wheel,
                        ElementState::Pressed,
                        amount.abs(),
                        |app, b, s| app.canvas_pointer(b, s, event_loop),
                    );
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.shift = m.state().shift_key();
                self.control = m.state().control_key();
                self.alt = m.state().alt_key();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Released => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let source = Trigger::Code(code);
                    self.device_input(source, source, event.state, 1., |app, b, s| {
                        app.canvas_pointer(b, s, event_loop)
                    });
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } if event.state == ElementState::Pressed && !event.repeat => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if is_synthetic {
                        return;
                    }
                    let source = Trigger::Code(code);
                    let key =
                        Trigger::keyboard(code, &event.key_without_modifiers()).unwrap_or(source);
                    if self.hotkeys.edit_input(key, self.mods()) {
                        self.popups.invalidate();
                        return;
                    }
                    if self.display.confirming() {
                        match code {
                            KeyCode::Escape => self.finish_display_trial(false),
                            KeyCode::Enter | KeyCode::NumpadEnter => {
                                self.finish_display_trial(true)
                            }
                            _ => {}
                        }
                        return;
                    }
                    if self.controls.confirm_exit {
                        if code == KeyCode::Escape {
                            self.dismiss_popups();
                        }
                        if code == KeyCode::Enter {
                            self.overlay_action(overlay::Action::Exit, event_loop);
                        }
                        return;
                    }
                    if self.controls.diplomacy {
                        if code == KeyCode::Escape
                            || self.action_for(key) == Some(Action::Diplomacy)
                        {
                            self.toggle_diplomacy();
                        } else {
                            match code {
                                KeyCode::ArrowDown => self.popups.scroll(1),
                                KeyCode::ArrowUp => self.popups.scroll(-1),
                                KeyCode::PageDown => self.popups.scroll(8),
                                KeyCode::PageUp => self.popups.scroll(-8),
                                _ => {}
                            }
                        }
                        return;
                    }
                    if code == KeyCode::Escape
                        && let Some(id) = self.canvas.escape_overlay()
                    {
                        self.canvas_toggle(id);
                        return;
                    }
                    match self.mods().reserved(code) {
                        Some(ReservedKey::System) => {}
                        Some(ReservedKey::Help) => self.canvas_command("Help", event_loop),
                        Some(ReservedKey::PathOverlay) => self.debug_overlay = !self.debug_overlay,
                        Some(ReservedKey::Report) => self.bug_report_pending = true,
                        Some(ReservedKey::Inspector) => {
                            self.canvas_command("Inspector", event_loop)
                        }
                        Some(ReservedKey::Reload) => self.canvas_command("Reload", event_loop),
                        Some(ReservedKey::Escape) if self.session.host.spectating() => {
                            event_loop.exit()
                        }
                        Some(ReservedKey::Escape) => match overlay::escape_route(
                            false,
                            self.reload_notice.is_some(),
                            self.active_tool(),
                        ) {
                            EscapeRoute::DismissNotice => self.reload_notice = None,
                            EscapeRoute::CancelTool => self.key(WindowKey::Escape),
                            EscapeRoute::Open => {
                                if let Some(id) = self.canvas.default_overlay() {
                                    self.canvas_toggle(id);
                                }
                            }
                            EscapeRoute::Close => unreachable!(),
                        },
                        None if !self.canvas.modal()
                            && matches!(code, KeyCode::PageUp | KeyCode::PageDown) =>
                        {
                            if let Some(inspector) = &mut self.inspector {
                                inspector.page(code == KeyCode::PageUp);
                            }
                        }
                        None => self.device_input(source, key, event.state, 1., |app, b, s| {
                            app.canvas_pointer(b, s, event_loop)
                        }),
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if !self.display.minimized && self.render_ready() {
                    if let Err(error) = self.flush_view() {
                        return self.fail(event_loop, error);
                    }
                    self.redraw(event_loop);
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
        if let Err(error) = self.finish_present(false) {
            return self.fail(event_loop, error);
        }
        if self.display.seconds_left(Instant::now()) == Some(0) {
            self.finish_display_trial(false);
        }
        if self.auto_exit_ready(Instant::now()) {
            event_loop.exit();
            return;
        }
        if !self.popups.result.finished()
            && (self.overlay.paused
                || ((self.canvas.modal() || self.controls.confirm_exit || self.hotkeys.editing())
                    && self.overlay.policy == super::overlay::ClockPolicy::Local))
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
        let unlimited = self.tick_period.is_zero();
        // Service overdue ticks before the next present. The frozen deadline
        // and advance_deadline's stall reset bound this loop even on a slow GPU.
        while now >= self.next_tick && self.gpu.is_some() {
            if self.session.host.spectating() {
                self.orders.clear();
            }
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
            let human_input = input.is_some();
            if let Some((commands, target)) = input {
                if let Some((step, target)) = target {
                    self.canvas_cast.target_submitted(step, target);
                }
                self.order_rejected = false;
                if let Some(audio) = &self.audio {
                    self.audio_feedback.production(
                        audio.config(),
                        &self.session.host,
                        &commands,
                        &receipts,
                    );
                }
                for (command, rejection) in super::input::submission_feedback(&commands, &receipts)
                {
                    let failed = rejection.is_some();
                    self.order_rejected |= target.is_none() && failed;
                    if let Some(sidebar) = &mut self.sidebar {
                        sidebar.command_submitted(command, &self.session.host, failed);
                    }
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
            }
            if let Some(feedback) = self
                .canvas_cast
                .observe_target_submission(&self.session.host)
                && let Some(sidebar) = &mut self.sidebar
            {
                sidebar.set_feedback(feedback, self.session.host.sim().frame());
            }
            if let Err(error) =
                self.observe_step(human_input || self.frames == Some(self.ticks + 1))
            {
                return self.fail(event_loop, error);
            }
            self.retain_controlled_selection();
            self.ticks += 1;
            if let Some(samples) = &mut self.samples
                && let Some(gpu) = &self.gpu
            {
                samples.step(
                    &self.session.host,
                    self.ticks,
                    gpu.started(),
                    self.frames == Some(self.ticks),
                );
            }
            self.observe_outcome();
            if self.auto_exit_ready(Instant::now()) {
                event_loop.exit();
                return;
            }
            self.next_tick = timing::advance_deadline(self.next_tick, now, self.tick_period);
            if self.frames.is_some_and(|limit| self.ticks >= limit) {
                event_loop.exit();
                return;
            }
            // With no deadline, return to the event pump after each tick.
            // Present independently so vsync does not become the tick rate.
            if unlimited {
                break;
            }
        }
        let now = Instant::now();
        if now >= self.next_redraw {
            self.update_title();
            self.tick_camera(now);
            self.next_redraw =
                timing::advance_deadline(self.next_redraw, now, timing::REDRAW_INTERVAL);
            if !unlimited && let Some(gpu) = &self.gpu {
                gpu.window.request_redraw();
            }
        }
        if unlimited && !self.display.minimized && !self.view_clock.pending {
            if let Err(error) = self.finish_present(false) {
                return self.fail(event_loop, error);
            }
            if let Some(gpu) = &self.gpu
                && gpu.ready()
            {
                gpu.window.request_redraw();
            }
        }
        event_loop.set_control_flow(if self.gpu.is_none() {
            ControlFlow::WaitUntil(self.next_redraw)
        } else if unlimited {
            ControlFlow::Poll
        } else {
            ControlFlow::WaitUntil(self.next_tick.min(self.next_redraw))
        });
    }
}

#[cfg(test)]
mod cursor_tests {
    use super::cursor_has_immediate_work;

    #[test]
    fn idle_motion_waits_for_regular_redraw_but_drags_update_immediately() {
        assert!(!cursor_has_immediate_work(false, false, false, false));
        assert!(cursor_has_immediate_work(true, false, false, false));
        assert!(cursor_has_immediate_work(false, true, false, false));
        assert!(cursor_has_immediate_work(false, false, true, false));
        assert!(cursor_has_immediate_work(false, false, false, true));
    }
}
