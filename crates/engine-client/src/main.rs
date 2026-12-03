// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::{
    Camera,
    geometry::{self, CacheStats, StaticGeometry},
    gpu::Gpu,
    presentation::{Handoff, PublishError, timing},
    project_entity,
    sidebar::SidebarHit,
    sidebar_render::{append_footprint, append_sidebar, append_sidebar_with_font},
    terrain::TerrainIndex,
};
#[path = "bin/support/mod.rs"]
mod support;
#[path = "bin/support/window_audio.rs"]
mod window_audio;
#[path = "bin/support/window_controls.rs"]
mod window_controls;
#[path = "bin/support/window_display.rs"]
mod window_display;
#[path = "bin/support/window_input.rs"]
mod window_input;
#[path = "bin/support/window_inspector.rs"]
mod window_inspector;
#[path = "bin/support/window_launch.rs"]
mod window_launch;
#[path = "bin/support/window_minimap.rs"]
mod window_minimap;
#[path = "bin/support/window_outcome.rs"]
mod window_outcome;
#[path = "bin/support/window_reload.rs"]
mod window_reload;
#[path = "bin/support/window_sidebar.rs"]
mod window_sidebar;
mod window_visuals;
use engine_map::CellCoord;
use engine_render_proto::{Handle, RenderFramePacket};
use engine_schema::CastInput;
use engine_sim::{AbilityTarget, EntityId};
use std::{
    collections::{BTreeSet, VecDeque},
    error::Error,
    sync::Arc,
    time::{Duration, Instant},
};
use support::demo::DemoSession;
use support::scene::SceneFile;
use window_controls::{
    ControlFeedback, ControlGroups, Hotkeys, TargetMode, append_context_cursor, append_order_flash,
    append_rally_points, append_shortcuts,
};
use window_input::{PendingInput, queue_target, skill_rejected};
use window_inspector::Inspector;
use window_reload::{ReloadNotice, SandboxReload};
use window_sidebar::{LOCAL_HOUSE, WaitingTarget, WindowSidebar};
use window_visuals::{
    SceneVisuals, append_effects, append_meters, append_target_indicator, meter_colors,
    select_visible,
};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    platform::modifier_supplement::KeyEventExtModifierSupplement,
    window::{Window, WindowId},
};

const PRESENTATION_QUEUE_CAPACITY: usize = 65_536;
fn waits_for_first_order(recording: bool, ticks: u64, has_order: bool) -> bool {
    recording && ticks == 0 && !has_order
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TitleState {
    frame: u64,
    tps: u32,
    selected: usize,
    patrol_points: Option<usize>,
    order_rejected: bool,
    sidebar_hint: &'static str,
    target_mode: Option<TargetMode>,
    outcome: Option<engine_sim::HouseOutcome>,
}

enum WorldPress {
    Select([f32; 2]),
    Target(WaitingTarget),
    Control(TargetMode),
    Chord(TargetMode, [f32; 2]),
    ForceMove([f32; 2]),
    Tactical(engine_client::sidebar::TacticalAbility),
}

struct SidebarPress {
    button: MouseButton,
    start: [f32; 2],
    hit: Option<SidebarHit>,
}

impl SidebarPress {
    fn matches(&self, cursor: [f32; 2], hit: Option<SidebarHit>) -> bool {
        self.hit.is_some()
            && self.hit == hit
            && (self.start[0] - cursor[0]).hypot(self.start[1] - cursor[1]) < 5.0
    }
}

impl WorldPress {
    fn selection_origin(&self) -> Option<[f32; 2]> {
        match self {
            Self::Select(start) | Self::Chord(_, start) | Self::ForceMove(start) => Some(*start),
            Self::Target(_) | Self::Control(_) | Self::Tactical(_) => None,
        }
    }
}

struct App {
    session: DemoSession,
    window_size: [u32; 2],
    frame: RenderFramePacket,
    previous_frame: RenderFramePacket,
    display_frame: RenderFramePacket,
    display_sprites: engine_client::sprite::SpriteScene,
    presentation: Handoff,
    audio: Option<engine_client::presentation::audio::AudioScheduler>,
    audio_player: Option<engine_client::session::audio_output::AudioPlayer>,
    audio_feedback: window_audio::AudioFeedback,
    audio_muted: bool,
    audio_started: usize,
    audio_dropped: usize,
    visuals: SceneVisuals,
    shake: window_display::ViewportShake,
    sidebar: Option<WindowSidebar>,
    sidebar_pressed: Option<SidebarPress>,
    minimap: Option<window_minimap::Minimap>,
    dragging_minimap: bool,
    visual_alpha: Vec<Option<i64>>,
    meter_colors: Vec<[f32; 3]>,
    terrain_index: TerrainIndex,
    terrain_geometry: StaticGeometry,
    cache_stats: CacheStats,
    gpu: Option<Gpu>,
    camera: Option<Camera>,
    display_camera: Option<Camera>,
    selected: BTreeSet<Handle>,
    cursor: [f32; 2],
    cursor_inside: bool,
    focused: bool,
    world_pressed: Option<WorldPress>,
    pan: Option<[f32; 2]>,
    right_pressed: Option<[f32; 2]>,
    right_dragged: bool,
    right_click_orders: bool,
    hotkeys: Hotkeys,
    controls: ControlFeedback,
    center_on_observer: bool,
    tactical_mode: Option<engine_client::sidebar::TacticalAbility>,
    shift: bool,
    control: bool,
    alt: bool,
    target_mode: Option<TargetMode>,
    groups: ControlGroups,
    last_group: Option<(usize, Instant)>,
    patrol: Option<Vec<(i32, i32)>>,
    orders: VecDeque<PendingInput>,
    next_tick: Instant,
    next_redraw: Instant,
    last_camera_tick: Instant,
    tick_period: Duration,
    tps: u32,
    frames: Option<u64>,
    recording: bool,
    ticks: u64,
    error: Option<String>,
    reload: Option<SandboxReload>,
    reload_notice: Option<ReloadNotice>,
    inspector: Option<Inspector>,
    order_rejected: bool,
    shown_title: Option<TitleState>,
}

impl App {
    fn tick_camera(&mut self, now: Instant) {
        let elapsed = now
            .saturating_duration_since(self.last_camera_tick)
            .as_secs_f32()
            .min(0.1);
        self.last_camera_tick = now;
        if !self.hotkeys.edge_scroll() || !self.focused || !self.cursor_inside || self.pan.is_some()
        {
            return;
        }
        if let Some(camera) = &mut self.camera {
            if self
                .sidebar
                .as_ref()
                .is_some_and(|sidebar| sidebar.contains(camera.size.map(|v| v as u32), self.cursor))
            {
                return;
            }
            let direction = timing::edge_direction(self.cursor, camera.size);
            camera.center[0] += direction[0] * 480.0 * elapsed / camera.zoom;
            camera.center[1] += direction[1] * 480.0 * elapsed / camera.zoom;
        }
    }

    fn change_speed(&mut self, faster: bool) {
        let index = timing::RATES
            .iter()
            .position(|&rate| rate == self.tps)
            .unwrap_or(0);
        let next = if faster {
            (index + 1).min(timing::RATES.len() - 1)
        } else {
            index.saturating_sub(1)
        };
        self.tps = timing::RATES[next];
        self.tick_period = timing::tick_interval(self.tps).expect("supported rate");
        self.next_tick = Instant::now() + self.tick_period;
        self.previous_frame = self.frame.clone();
    }

    fn deliver_cues(&mut self) -> Result<(), engine_client::visuals::VisualError> {
        let batch = self.presentation.take();
        if batch.dropped != 0 {
            eprintln!("presentation cues dropped: {}", batch.dropped);
        }
        if batch.missed_frames != 0 {
            eprintln!(
                "presentation producer frames missed: {}",
                batch.missed_frames
            );
        }
        if let Some(audio) = &mut self.audio {
            let extra = self.audio_feedback.triggers(
                audio.config(),
                &self.session.host,
                &self.previous_frame,
                &self.frame,
                &batch.cues,
                Instant::now(),
            );
            let admitted = audio.advance_combined(self.frame.frame, &batch.cues, &extra);
            self.play_admitted(&admitted);
        }
        self.note_tactical_event(&batch.cues);
        self.note_heavy_impacts(&batch.cues);
        let dropped = self
            .visuals
            .update(&self.frame, &batch.cues, &self.visual_alpha)?;
        self.visuals.observe_cloak(&self.frame, &self.session.host);
        if dropped != 0 {
            eprintln!("presentation effects dropped: {dropped}");
        }
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: impl std::fmt::Display) {
        self.error = Some(error.to_string());
        event_loop.exit();
    }

    fn sidebar_input(&mut self, button: MouseButton, state: ElementState) -> bool {
        if button == MouseButton::Left && self.minimap_input(state) {
            return true;
        }
        let (Some(sidebar), Some(camera)) = (&mut self.sidebar, &self.camera) else {
            return false;
        };
        let over_panel = sidebar.contains(camera.size.map(|value| value as u32), self.cursor);
        let hit = sidebar.layout.as_ref().and_then(|layout| {
            if button == MouseButton::Right {
                layout
                    .production_action_at(self.cursor)
                    .map(SidebarHit::Button)
            } else {
                layout.identity_at(self.cursor)
            }
        });
        match (button, state) {
            (MouseButton::Left | MouseButton::Right, ElementState::Pressed) if over_panel => {
                self.sidebar_pressed = Some(SidebarPress {
                    button,
                    start: self.cursor,
                    hit,
                });
                self.world_pressed = None;
                true
            }
            (MouseButton::Left | MouseButton::Right, ElementState::Released)
                if self
                    .sidebar_pressed
                    .as_ref()
                    .is_some_and(|pressed| pressed.button == button)
                    || over_panel =>
            {
                let clicked_in_panel = over_panel
                    && self.sidebar_pressed.as_ref().is_some_and(|pressed| {
                        pressed.button == button && pressed.matches(self.cursor, hit)
                    });
                if self
                    .sidebar_pressed
                    .as_ref()
                    .is_some_and(|pressed| pressed.button == button)
                {
                    self.sidebar_pressed = None;
                }
                self.world_pressed = None;
                if clicked_in_panel {
                    self.target_mode = None;
                    self.tactical_mode = None;
                    if button == MouseButton::Right {
                        if let Some(command) = sidebar.right_click(self.cursor) {
                            self.orders.push_back(PendingInput::Ability(command));
                        }
                    } else {
                        for command in
                            sidebar.click_batch(self.cursor, &self.session.host, self.shift)
                        {
                            self.orders.push_back(PendingInput::Ability(command));
                        }
                    }
                }
                true
            }
            (MouseButton::Middle, ElementState::Released) if over_panel => {
                self.pan = None;
                true
            }
            _ => over_panel,
        }
    }

    fn refresh_sidebar(&mut self) -> Result<(), Box<dyn Error>> {
        if let (Some(sidebar), Some(camera)) = (&mut self.sidebar, &self.camera) {
            sidebar.refresh(
                &self.session.host,
                &self.frame,
                &self.selected,
                camera.size.map(|value| value as u32),
            )?;
        }
        Ok(())
    }

    fn pick_active_target(&mut self, camera: &Camera, target: WaitingTarget) {
        let picked = match target.input {
            CastInput::Cell => self
                .terrain_index
                .pick_cell(camera, self.cursor)
                .map(|(x, y)| AbilityTarget::Cell(CellCoord { x, y })),
            CastInput::Entity => select_visible(
                camera,
                &self.terrain_index,
                &self.display_frame.entities,
                &self.display_sprites,
                self.cursor,
                self.cursor,
            )
            .first()
            .and_then(|id| EntityId::from_wire(id.0))
            .map(AbilityTarget::Entity),
        };
        if let Some(picked) = picked {
            queue_target(&mut self.orders, target, picked);
        } else if let Some(sidebar) = &mut self.sidebar {
            sidebar.note_target_miss(self.frame.frame);
        }
    }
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
                self.world_pressed = None;
                self.pan = None;
                self.right_pressed = None;
                self.right_dragged = false;
                self.shift = false;
                self.control = false;
                self.alt = false;
                self.sidebar_pressed = None;
                self.dragging_minimap = false;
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
            }
            WindowEvent::CursorMoved { position, .. } => {
                let next = [position.x as f32, position.y as f32];
                if next == self.cursor {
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
                if let Err(error) = self.refresh_sidebar() {
                    self.fail(event_loop, error);
                    return;
                }
                self.click(button, state);
            }
            WindowEvent::MouseWheel { delta, .. } => {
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
                    match code {
                        KeyCode::F6 => self.change_speed(false),
                        KeyCode::F7 => self.change_speed(true),
                        KeyCode::F3 if self.reload.is_some() => self.toggle_inspector(),
                        KeyCode::F5 if self.reload.is_some() => self.reload_sandbox(),
                        KeyCode::Escape if self.reload_notice.is_some() => {
                            self.reload_notice = None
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
                let over_world = self.cursor_inside
                    && self.camera.as_ref().is_some_and(|camera| {
                        !self.sidebar.as_ref().is_some_and(|sidebar| {
                            sidebar.contains(camera.size.map(|value| value as u32), self.cursor)
                        })
                    });
                let picked = world_camera
                    .as_ref()
                    .filter(|_| over_world)
                    .and_then(|camera| self.pick_at(camera, &display_frame, &display_sprites));
                let context = world_camera
                    .as_ref()
                    .filter(|_| over_world)
                    .map(|camera| self.context_cursor(camera, picked));
                let hovered = picked.map(|id| Handle(id.to_wire()));
                let minimap_rect = self.minimap_rect();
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
                            .map(|start| (start, self.cursor)),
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
                        if sidebar.preview.is_some()
                            && !sidebar.contains(camera.size.map(|value| value as u32), self.cursor)
                        {
                            let anchor = self.terrain_index.pick_cell(camera, self.cursor);
                            let cells =
                                sidebar.footprint(&self.session.host, &self.terrain_index, anchor);
                            append_footprint(&mut draws, &cells);
                        }
                        if let Some(layout) = &sidebar.layout {
                            append_sidebar_with_font(
                                &mut draws,
                                camera,
                                &layout.draws,
                                sidebar.font_path(),
                            );
                            if let (Some(minimap), Some(rect)) = (&mut self.minimap, minimap_rect) {
                                append_sidebar(
                                    &mut draws,
                                    camera,
                                    &minimap.draws(rect, camera, &display_frame),
                                );
                            }
                            append_sidebar_with_font(
                                &mut draws,
                                camera,
                                &layout.tooltip(self.cursor),
                                sidebar.font_path(),
                            );
                        }
                    }
                    if let Some(kind) = context {
                        append_context_cursor(&mut draws, camera, self.cursor, kind);
                    }
                    window_outcome::append(&mut draws, camera, outcome);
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

fn main() -> Result<(), Box<dyn Error>> {
    window_launch::run()
}

#[cfg(test)]
mod tests {
    use super::waits_for_first_order;

    #[test]
    fn recording_waits_only_until_the_first_order() {
        assert!(waits_for_first_order(true, 0, false));
        assert!(!waits_for_first_order(true, 0, true));
        assert!(!waits_for_first_order(true, 1, false));
        assert!(!waits_for_first_order(false, 0, false));
    }
}
