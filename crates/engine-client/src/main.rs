// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::{
    Camera,
    geometry::{self, CacheStats, StaticGeometry},
    gpu::Gpu,
    presentation::{Handoff, PublishError},
    project_entity,
    sidebar::SidebarHit,
    sidebar_render::{append_footprint, append_sidebar},
    terrain::TerrainIndex,
};
#[path = "bin/support/mod.rs"]
mod support;
#[path = "bin/support/window_controls.rs"]
mod window_controls;
#[path = "bin/support/window_input.rs"]
mod window_input;
#[path = "bin/support/window_sidebar.rs"]
mod window_sidebar;
mod window_visuals;
use engine_map::CellCoord;
use engine_net::MAX_RECORDING_FRAMES;
use engine_render_proto::{Handle, RenderFramePacket};
use engine_schema::CastInput;
use engine_sim::{AbilityTarget, EntityId};
use std::{
    collections::{BTreeSet, VecDeque},
    error::Error,
    io::Read,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use support::demo::{DemoSession, RuleLayerFile};
use window_controls::{
    ControlGroups, TargetMode, append_cursor, append_rally_points, append_shortcuts,
};
use window_input::{PendingInput, queue_target, skill_rejected};
use window_sidebar::{LOCAL_HOUSE, WaitingTarget, WindowSidebar};
use window_visuals::{
    SceneVisuals, append_effects, append_meters, append_target_indicator, meter_colors,
    select_visible,
};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::PhysicalKey,
    platform::modifier_supplement::KeyEventExtModifierSupplement,
    window::{Window, WindowId},
};

const TICK: Duration = Duration::from_millis(50);
const PRESENTATION_QUEUE_CAPACITY: usize = 65_536;
const MAX_VISUAL_CONFIG_BYTES: usize = 1024 * 1024;

fn read_visual_config(
    path: &Path,
    host: &engine_client::session::SessionHost,
) -> Result<engine_client::visuals::VisualConfig, Box<dyn Error>> {
    let mut content = String::new();
    std::fs::File::open(path)?
        .take(MAX_VISUAL_CONFIG_BYTES as u64 + 1)
        .read_to_string(&mut content)?;
    if content.len() > MAX_VISUAL_CONFIG_BYTES {
        return Err(format!(
            "visual configuration exceeds the size limit: {}",
            path.display()
        )
        .into());
    }
    Ok(engine_client::visuals::VisualConfig::compile(
        &path.to_string_lossy(),
        &content,
        host.rules(),
        host.symbols(),
    )?)
}

fn waits_for_first_order(recording: bool, ticks: u64, has_order: bool) -> bool {
    recording && ticks == 0 && !has_order
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TitleState {
    frame: u64,
    selected: usize,
    patrol_points: Option<usize>,
    order_rejected: bool,
    sidebar_hint: &'static str,
    target_mode: Option<TargetMode>,
}

enum WorldPress {
    Select([f32; 2]),
    Target(WaitingTarget),
    Control(TargetMode),
    Chord(TargetMode, [f32; 2]),
    ForceMove([f32; 2]),
    Tactical(engine_client::sidebar::TacticalAbility),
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
    presentation: Handoff,
    visuals: SceneVisuals,
    sidebar: Option<WindowSidebar>,
    sidebar_pressed: Option<([f32; 2], Option<SidebarHit>)>,
    visual_alpha: Vec<Option<i64>>,
    meter_colors: Vec<[f32; 3]>,
    terrain_index: TerrainIndex,
    terrain_geometry: StaticGeometry,
    cache_stats: CacheStats,
    gpu: Option<Gpu>,
    camera: Option<Camera>,
    selected: BTreeSet<Handle>,
    cursor: [f32; 2],
    world_pressed: Option<WorldPress>,
    pan: Option<[f32; 2]>,
    right_pressed: Option<[f32; 2]>,
    right_dragged: bool,
    right_click_orders: bool,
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
    frames: Option<u64>,
    recording: bool,
    ticks: u64,
    error: Option<String>,
    order_rejected: bool,
    shown_title: Option<TitleState>,
}

impl App {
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
        let dropped = self
            .visuals
            .update(&self.frame, &batch.cues, &self.visual_alpha)?;
        if dropped != 0 {
            eprintln!("presentation effects dropped: {dropped}");
        }
        Ok(())
    }

    fn title(&self) -> String {
        let mode = self.patrol.as_ref().map_or(String::new(), |points| {
            format!(
                " | Patrol: {} points, Enter to send, Esc to cancel",
                points.len()
            )
        });
        format!(
            "VERA Atomic | frame {} | selected {}{} | S: stop G: guard D: deploy K: repair L: sell Z: route | Ctrl+click: fire Alt+click: move | Ctrl+1..0: group | arrows: pan wheel: zoom{}{}",
            self.frame.frame,
            self.selected.len(),
            format_args!(
                "{}{}",
                mode,
                if self.order_rejected {
                    " | order rejected"
                } else {
                    ""
                }
            ),
            self.sidebar_hint(),
            self.target_mode.map_or("", |mode| mode.hint()),
        )
    }

    fn sidebar_hint(&self) -> &'static str {
        if let Some(sidebar) = &self.sidebar {
            if let Some(target) = sidebar.target {
                return match target.input {
                    CastInput::Cell => " | Select a target cell, Esc cancels",
                    CastInput::Entity => " | Select a target entity, Esc cancels",
                };
            }
            if sidebar.preview.is_some() {
                return " | Footprint preview, Esc closes";
            }
            if sidebar.cast_active() {
                return " | Skill in progress";
            }
        }
        if let Some(mode) = self.tactical_mode {
            return match mode {
                engine_client::sidebar::TacticalAbility::Repair => {
                    " | Repair: click an owned entity, Esc cancels"
                }
                engine_client::sidebar::TacticalAbility::Sell => {
                    " | Sell: click an owned entity, Esc cancels"
                }
                engine_client::sidebar::TacticalAbility::Deploy => "",
            };
        }
        ""
    }

    fn title_state(&self) -> TitleState {
        TitleState {
            frame: self.frame.frame,
            selected: self.selected.len(),
            patrol_points: self.patrol.as_ref().map(Vec::len),
            order_rejected: self.order_rejected,
            sidebar_hint: self.sidebar_hint(),
            target_mode: self.target_mode,
        }
    }

    fn update_title(&mut self) {
        let state = self.title_state();
        if self.shown_title != Some(state)
            && let Some(gpu) = &self.gpu
        {
            gpu.window.set_title(&self.title());
            self.shown_title = Some(state);
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: impl std::fmt::Display) {
        self.error = Some(error.to_string());
        event_loop.exit();
    }

    fn sidebar_input(&mut self, button: MouseButton, state: ElementState) -> bool {
        let (Some(sidebar), Some(camera)) = (&mut self.sidebar, &self.camera) else {
            return false;
        };
        let over_panel = sidebar.contains(camera.size.map(|value| value as u32), self.cursor);
        let hit = sidebar
            .layout
            .as_ref()
            .and_then(|layout| layout.identity_at(self.cursor));
        match (button, state) {
            (MouseButton::Left, ElementState::Pressed) if over_panel => {
                self.sidebar_pressed = Some((self.cursor, hit));
                self.world_pressed = None;
                true
            }
            (MouseButton::Left, ElementState::Released)
                if self.sidebar_pressed.is_some() || over_panel =>
            {
                let clicked_in_panel = over_panel
                    && self.sidebar_pressed.take().is_some_and(|(start, armed)| {
                        armed.is_some()
                            && hit == armed
                            && (start[0] - self.cursor[0]).hypot(start[1] - self.cursor[1]) < 5.0
                    });
                self.sidebar_pressed = None;
                self.world_pressed = None;
                if clicked_in_panel {
                    self.target_mode = None;
                    self.tactical_mode = None;
                    if let Some(command) = sidebar.click(self.cursor, &self.session.host) {
                        self.orders.push_back(PendingInput::Ability(command));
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
                &self.frame.entities,
                &self.visuals.sprites,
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
        if self.sidebar.is_some()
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
                self.next_tick = Instant::now() + TICK;
            }
            Err(e) => self.fail(event_loop, e),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                self.world_pressed = None;
                self.pan = None;
                self.right_pressed = None;
                self.right_dragged = false;
                self.shift = false;
                self.control = false;
                self.alt = false;
                self.sidebar_pressed = None;
            }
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
                    self.key(window_controls::logical_key(
                        code,
                        &event.key_without_modifiers(),
                    ));
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.refresh_sidebar() {
                    self.fail(event_loop, error);
                    return;
                }
                if let (Some(camera), Some(gpu)) = (&self.camera, &mut self.gpu) {
                    let mut draws = geometry::build_with_sprites(
                        camera,
                        &self.terrain_index,
                        &self.terrain_geometry,
                        (&self.frame, &self.visual_alpha, &self.visuals.sprites),
                        &self.selected,
                        self.world_pressed
                            .as_ref()
                            .and_then(WorldPress::selection_origin)
                            .map(|start| (start, self.cursor)),
                        self.patrol.as_deref().unwrap_or(&[]),
                    );
                    append_effects(&mut draws, self.visuals.effects(), self.frame.frame);
                    append_meters(
                        &mut draws,
                        camera,
                        &self.frame,
                        &self.visuals.sprites,
                        &self.meter_colors,
                        &self.selected,
                    );
                    append_rally_points(
                        &mut draws,
                        &self.session.host,
                        &self.terrain_index,
                        &self.selected,
                    );
                    append_shortcuts(&mut draws, camera);
                    if let Some(sidebar) = &self.sidebar {
                        if let Some(entity) = sidebar.target_marker(self.frame.frame) {
                            append_target_indicator(&mut draws, &self.frame, entity);
                        }
                        if sidebar.preview.is_some()
                            && !sidebar.contains(camera.size.map(|value| value as u32), self.cursor)
                        {
                            let anchor = self.terrain_index.pick_cell(camera, self.cursor);
                            let cells =
                                sidebar.footprint(&self.session.host, &self.terrain_index, anchor);
                            append_footprint(&mut draws, &cells);
                        }
                        if self.target_mode.is_some()
                            || self.tactical_mode.is_some()
                            || sidebar.target.is_some()
                        {
                            append_cursor(&mut draws, camera, self.cursor);
                        }
                        if let Some(layout) = &sidebar.layout {
                            append_sidebar(&mut draws, camera, &layout.draws);
                        }
                    } else if self.target_mode.is_some() || self.tactical_mode.is_some() {
                        append_cursor(&mut draws, camera, self.cursor);
                    }
                    if let Err(e) = gpu.render(camera, &draws) {
                        self.fail(event_loop, e);
                        return;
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
        if waits_for_first_order(self.recording, self.ticks, !self.orders.is_empty()) {
            self.next_tick = Instant::now() + TICK;
            event_loop.set_control_flow(ControlFlow::Wait);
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
            }
            if let Some(sidebar) = &mut self.sidebar {
                sidebar.observe_target_submission(&self.session.host);
            }
            self.frame = self.session.host.snapshot();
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
            let live: BTreeSet<_> = self
                .frame
                .entities
                .iter()
                .map(|entity| entity.handle)
                .collect();
            self.selected.retain(|handle| live.contains(handle));
            self.ticks += 1;
            self.next_tick = now + TICK;
            self.update_title();
            if self.recording && self.frames.is_some_and(|limit| self.ticks >= limit) {
                event_loop.exit();
                return;
            }
            if let Some(gpu) = &self.gpu {
                gpu.window.request_redraw();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_tick));
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() == 1 && args[0] == "--version" {
        println!(
            "VERA Atomic {} - VERA Atomic Contributors (GPL-3.0-only)",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    let is_spawn = args
        .first()
        .is_some_and(|a| a.eq_ignore_ascii_case("-SPAWN"));
    if !is_spawn && args.len() < 3 {
        return Err(
            "Usage: vera-client <game-directory> <archive> <map-entry> [count] [--frames N] [--record PATH] [--visuals INI] [--rules INI] [--sidebar INI] [--right-click-orders]".into(),
        );
    }
    let mut count = 1000;
    let mut frames = None;
    let mut record = None;
    let mut visual_file = None;
    let mut rules_file = None;
    let mut sidebar_file = None;
    let mut right_click_orders = false;
    let mut i = if is_spawn { 1 } else { 3 };
    while i < args.len() {
        if args[i] == "--right-click-orders" {
            right_click_orders = true;
        } else if args[i] == "--visuals" {
            i += 1;
            if visual_file.is_some() {
                return Err("--visuals may only be specified once".into());
            }
            visual_file = Some(Path::new(args.get(i).ok_or("--visuals requires a path")?));
        } else if args[i] == "--sidebar" {
            i += 1;
            if sidebar_file.is_some() {
                return Err("--sidebar may only be specified once".into());
            }
            sidebar_file = Some(Path::new(args.get(i).ok_or("--sidebar requires a path")?));
        } else if is_spawn {
            return Err(
                "-SPAWN accepts --visuals INI, --sidebar INI and --right-click-orders".into(),
            );
        } else if args[i] == "--rules" {
            i += 1;
            if rules_file.is_some() {
                return Err("--rules may only be specified once".into());
            }
            rules_file = Some(Path::new(args.get(i).ok_or("--rules requires a path")?));
        } else if args[i] == "--frames" {
            i += 1;
            frames = Some(
                args.get(i)
                    .ok_or("--frames requires a value")?
                    .parse::<u64>()?,
            );
        } else if args[i] == "--record" {
            i += 1;
            if record.is_some() {
                return Err("--record may only be specified once".into());
            }
            record = Some(std::path::PathBuf::from(
                args.get(i).ok_or("--record requires a path")?,
            ));
        } else {
            count = args[i].parse()?;
        }
        i += 1;
    }
    if record.is_some() {
        let limit = frames.get_or_insert(1000);
        if *limit == 0 || *limit > MAX_RECORDING_FRAMES as u64 {
            return Err(format!("recording frame count must be 1..={MAX_RECORDING_FRAMES}").into());
        }
    }
    let (mut session, window_size, art) = if is_spawn {
        let (config, session, art) = support::cncnet::load_session_with_art(Path::new("."))?;
        support::cncnet::report(&config, &session);
        (session, config.video, art)
    } else {
        let (map, art) =
            support::retail::load_retail_map_with_art(Path::new(&args[0]), &args[1], &args[2])?;
        let rules = rules_file.map(RuleLayerFile::read).transpose()?;
        (
            DemoSession::from_map_with_layer(map.map, count, rules.as_ref())?,
            [1280, 800],
            art,
        )
    };
    if record.is_some() {
        session.host.start_recording()?;
    }
    session.host.enable_presentation();
    let frame = session.host.snapshot();
    let visual_alpha = session.host.visual_alpha();
    let meter_colors = meter_colors(session.host.rules());
    let sidebar = sidebar_file
        .map(|path| WindowSidebar::load(path, &session.host))
        .transpose()?;
    let mut visuals = if let Some(path) = visual_file {
        SceneVisuals::load(
            read_visual_config(path, &session.host)?,
            art.source(),
            session.host.map().bounds(),
        )?
    } else {
        SceneVisuals::new(session.host.map().bounds())
    };
    visuals.update(&frame, &frame.transient_fx.cues, &visual_alpha)?;
    let terrain_index = TerrainIndex::with_art(session.host.terrain(), &art.terrain)?;
    let cache_stats = CacheStats::default();
    let terrain_geometry =
        StaticGeometry::with_art(session.host.terrain(), &art.terrain, &cache_stats)?;
    drop(art);
    let mut app = App {
        window_size,
        session,
        frame,
        presentation: Handoff::new(PRESENTATION_QUEUE_CAPACITY),
        visuals,
        sidebar,
        sidebar_pressed: None,
        visual_alpha,
        meter_colors,
        terrain_index,
        terrain_geometry,
        cache_stats,
        gpu: None,
        camera: None,
        selected: BTreeSet::new(),
        cursor: [0.0, 0.0],
        world_pressed: None,
        pan: None,
        right_pressed: None,
        right_dragged: false,
        right_click_orders,
        tactical_mode: None,
        shift: false,
        control: false,
        alt: false,
        target_mode: None,
        groups: ControlGroups::default(),
        last_group: None,
        patrol: None,
        orders: VecDeque::new(),
        next_tick: Instant::now() + TICK,
        frames,
        recording: record.is_some(),
        ticks: 0,
        error: None,
        order_rejected: false,
        shown_title: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    if let Some(error) = app.error {
        return Err(error.into());
    }
    if let Some(path) = record {
        let replay = app.session.host.finish_recording()?;
        if replay.frame_count() == 0 {
            return Err("no orders were recorded; no replay was saved".into());
        }
        replay.write_file(&path)?;
        let progress = app.session.progress();
        println!(
            "selected={} live={} arrived={} cycled={} state_hash={:016x} recorded_frames={} terrain_builds={} terrain_uploads={} sprite_instances={} authored_sprites={} path={}",
            app.selected.len(),
            progress.live,
            progress.arrived,
            progress.cycled,
            app.session.host.sim().state_hash(),
            replay.frame_count(),
            app.cache_stats.builds(),
            app.cache_stats.uploads(),
            app.visuals.sprites.instances.len(),
            app.visuals.authored_sprites,
            path.display(),
        );
    } else {
        println!(
            "ticks={} terrain_builds={} terrain_uploads={} sprite_instances={} authored_sprites={}",
            app.ticks,
            app.cache_stats.builds(),
            app.cache_stats.uploads(),
            app.visuals.sprites.instances.len(),
            app.visuals.authored_sprites,
        );
    }
    Ok(())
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
