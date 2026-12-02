// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::{
    Camera,
    geometry::{self, CacheStats, StaticGeometry},
    gpu::Gpu,
    presentation::{Handoff, PublishError},
    select,
    terrain::TerrainIndex,
};
#[path = "bin/support/mod.rs"]
mod support;
use engine_net::{MAX_RECORDING_FRAMES, MAX_WAYPOINTS};
use engine_render_proto::{Handle, RenderFramePacket};
use std::{
    collections::{BTreeSet, VecDeque},
    error::Error,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use support::demo::{DemoSession, Order};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

const TICK: Duration = Duration::from_millis(50);
const PRESENTATION_QUEUE_CAPACITY: usize = 65_536;

fn waits_for_first_order(recording: bool, ticks: u64, has_order: bool) -> bool {
    recording && ticks == 0 && !has_order
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TitleState {
    frame: u64,
    selected: usize,
    patrol_points: Option<usize>,
    order_rejected: bool,
}

struct App {
    session: DemoSession,
    window_size: [u32; 2],
    frame: RenderFramePacket,
    presentation: Handoff,
    visual_alpha: Vec<Option<i64>>,
    terrain_index: TerrainIndex,
    terrain_geometry: StaticGeometry,
    cache_stats: CacheStats,
    gpu: Option<Gpu>,
    camera: Option<Camera>,
    selected: BTreeSet<Handle>,
    cursor: [f32; 2],
    drag: Option<[f32; 2]>,
    pan: Option<[f32; 2]>,
    shift: bool,
    patrol: Option<Vec<(i32, i32)>>,
    orders: VecDeque<Order>,
    next_tick: Instant,
    frames: Option<u64>,
    recording: bool,
    ticks: u64,
    error: Option<String>,
    order_rejected: bool,
    shown_title: Option<TitleState>,
}

impl App {
    fn deliver_cues(&mut self) {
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
        // This slice transfers raw cues once; visual/audio playback is a later consumer.
        drop(batch);
    }

    fn title(&self) -> String {
        let mode = self.patrol.as_ref().map_or(String::new(), |points| {
            format!(
                " | Patrol: {} points, Enter to send, Esc to cancel",
                points.len()
            )
        });
        format!(
            "VERA Atomic | frame {} | selected {}{} | drag: select | right: move | Shift: append | P: patrol | wheel: zoom | middle drag/WASD: pan",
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
            )
        )
    }

    fn title_state(&self) -> TitleState {
        TitleState {
            frame: self.frame.frame,
            selected: self.selected.len(),
            patrol_points: self.patrol.as_ref().map(Vec::len),
            order_rejected: self.order_rejected,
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

    fn key(&mut self, code: KeyCode) {
        match code {
            KeyCode::KeyP => {
                self.patrol = Some(Vec::new());
            }
            KeyCode::Escape => {
                self.patrol = None;
                self.drag = None;
            }
            KeyCode::Enter => {
                if let Some(points) = self.patrol.take()
                    && !self.selected.is_empty()
                    && points.len() >= 2
                {
                    self.orders.push_back(Order::Patrol {
                        entities: self.selected.iter().copied().collect(),
                        points,
                        append: self.shift,
                    });
                }
            }
            KeyCode::KeyW
            | KeyCode::ArrowUp
            | KeyCode::KeyS
            | KeyCode::ArrowDown
            | KeyCode::KeyA
            | KeyCode::ArrowLeft
            | KeyCode::KeyD
            | KeyCode::ArrowRight => {
                if let Some(camera) = &mut self.camera {
                    let d = 80.0 / camera.zoom;
                    match code {
                        KeyCode::KeyW | KeyCode::ArrowUp => camera.center[1] -= d,
                        KeyCode::KeyS | KeyCode::ArrowDown => camera.center[1] += d,
                        KeyCode::KeyA | KeyCode::ArrowLeft => camera.center[0] -= d,
                        _ => camera.center[0] += d,
                    }
                }
            }
            _ => {}
        }
    }

    fn click(&mut self, button: MouseButton, state: ElementState) {
        let Some(camera) = self.camera else {
            return;
        };
        match (button, state) {
            (MouseButton::Left, ElementState::Pressed) => self.drag = Some(self.cursor),
            (MouseButton::Left, ElementState::Released) => {
                if let Some(start) = self.drag.take() {
                    let found = select(&camera, &self.frame.entities, start, self.cursor);
                    if !self.shift {
                        self.selected.clear();
                    }
                    let local: BTreeSet<_> = self
                        .frame
                        .entities
                        .iter()
                        .filter(|entity| entity.house == 0)
                        .map(|entity| entity.handle)
                        .collect();
                    self.selected
                        .extend(found.into_iter().filter(|handle| local.contains(handle)));
                }
            }
            (MouseButton::Middle, ElementState::Pressed) => self.pan = Some(self.cursor),
            (MouseButton::Middle, ElementState::Released) => self.pan = None,
            (MouseButton::Right, ElementState::Pressed) => {
                if let Some(target) = self.terrain_index.pick_walkable(&camera, self.cursor) {
                    if let Some(points) = &mut self.patrol {
                        if points.len() < MAX_WAYPOINTS {
                            points.push(target);
                        }
                    } else if !self.selected.is_empty() {
                        self.orders.push_back(Order::Move {
                            entities: self.selected.iter().copied().collect(),
                            target,
                            append: self.shift,
                        });
                    }
                }
            }
            _ => {}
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
        self.camera = Some(Camera::fit(
            self.session.terrain(),
            [size.width.max(1) as f32, size.height.max(1) as f32],
        ));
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
                self.drag = None;
                self.pan = None;
                self.shift = false;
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
                if let (Some(old), Some(camera)) = (&mut self.pan, &mut self.camera) {
                    camera.center[0] -= (next[0] - old[0]) / camera.zoom;
                    camera.center[1] -= (next[1] - old[1]) / camera.zoom;
                    *old = next;
                }
                self.cursor = next;
                if (self.drag.is_some() || self.pan.is_some())
                    && let Some(gpu) = &self.gpu
                {
                    gpu.window.request_redraw();
                }
                return;
            }
            WindowEvent::MouseInput { button, state, .. } => self.click(button, state),
            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 80.0,
                };
                if let Some(camera) = &mut self.camera {
                    camera.zoom_at(self.cursor, 1.2_f32.powf(amount));
                }
            }
            WindowEvent::ModifiersChanged(m) => self.shift = m.state().shift_key(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.key(code);
                }
            }
            WindowEvent::RedrawRequested => {
                self.deliver_cues();
                if let (Some(camera), Some(gpu)) = (&self.camera, &mut self.gpu) {
                    let vertices = geometry::build(
                        camera,
                        &self.terrain_index,
                        &self.terrain_geometry,
                        (&self.frame, &self.visual_alpha),
                        &self.selected,
                        self.drag.map(|start| (start, self.cursor)),
                        self.patrol.as_deref().unwrap_or(&[]),
                    );
                    if let Err(e) = gpu.render(camera, &vertices) {
                        self.fail(event_loop, e);
                        return;
                    }
                }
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
            let order = self.orders.pop_front();
            let submitted = order.is_some();
            if let Err(e) = self.session.step(order) {
                self.fail(event_loop, e);
                return;
            }
            if submitted {
                self.order_rejected = self.session.order_rejected();
            }
            self.frame = self.session.snapshot();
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
                self.deliver_cues();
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
    if is_spawn && args.len() != 1 {
        return Err("-SPAWN does not accept additional arguments".into());
    }
    if !is_spawn && args.len() < 3 {
        return Err(
            "Usage: vera-client <game-directory> <archive> <map-entry> [count] [--frames N] [--record PATH]".into(),
        );
    }
    let mut count = 1000;
    let mut frames = None;
    let mut record = None;
    let mut i = 3;
    while i < args.len() {
        if args[i] == "--frames" {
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
        (DemoSession::from_map(map.map, count)?, [1280, 800], art)
    };
    if record.is_some() {
        session.start_recording()?;
    }
    session.enable_presentation();
    let frame = session.snapshot();
    let visual_alpha = session.visual_alpha();
    let terrain_index = TerrainIndex::with_art(session.terrain(), &art)?;
    let cache_stats = CacheStats::default();
    let terrain_geometry = StaticGeometry::with_art(session.terrain(), &art, &cache_stats)?;
    drop(art);
    let mut app = App {
        window_size,
        session,
        frame,
        presentation: Handoff::new(PRESENTATION_QUEUE_CAPACITY),
        visual_alpha,
        terrain_index,
        terrain_geometry,
        cache_stats,
        gpu: None,
        camera: None,
        selected: BTreeSet::new(),
        cursor: [0.0, 0.0],
        drag: None,
        pan: None,
        shift: false,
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
        let replay = app.session.finish_recording()?;
        if replay.frame_count() == 0 {
            return Err("no orders were recorded; no replay was saved".into());
        }
        replay.write_file(&path)?;
        let progress = app.session.progress();
        println!(
            "selected={} live={} arrived={} cycled={} state_hash={:016x} recorded_frames={} terrain_builds={} terrain_uploads={} path={}",
            app.selected.len(),
            progress.live,
            progress.arrived,
            progress.cycled,
            app.session.state_hash(),
            replay.frame_count(),
            app.cache_stats.builds(),
            app.cache_stats.uploads(),
            path.display(),
        );
    } else {
        println!(
            "ticks={} terrain_builds={} terrain_uploads={}",
            app.ticks,
            app.cache_stats.builds(),
            app.cache_stats.uploads(),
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
