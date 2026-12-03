// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::{
    Camera,
    geometry::{CacheStats, StaticGeometry},
    gpu::Gpu,
    presentation::{Handoff, timing},
    sidebar::SidebarHit,
    terrain::TerrainIndex,
};
#[path = "bin/support/mod.rs"]
mod support;
#[path = "bin/support/window_audio.rs"]
mod window_audio;
#[path = "bin/support/window_command_strip.rs"]
mod window_command_strip;
#[path = "bin/support/window_controls.rs"]
mod window_controls;
#[path = "bin/support/window_display.rs"]
mod window_display;
#[path = "bin/support/window_events.rs"]
mod window_events;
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
#[path = "bin/support/window_overlay.rs"]
mod window_overlay;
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
use window_controls::{ControlFeedback, ControlGroups, Hotkeys, TargetMode};
use window_input::{PendingInput, queue_cancel, queue_target};
use window_inspector::Inspector;
use window_reload::{ReloadNotice, SandboxReload};
use window_sidebar::{LOCAL_HOUSE, WaitingTarget, WindowSidebar};
use window_visuals::{SceneVisuals, meter_colors, select_visible};
use winit::{
    event::{ElementState, MouseButton},
    event_loop::{ActiveEventLoop, EventLoop},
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
    overlay: window_overlay::Overlay,
    settings_pressed: bool,
    command_pressed: Option<window_command_strip::Command>,
    strip_pressed: bool,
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
        if self.overlay.open
            || !self.hotkeys.edge_scroll()
            || !self.focused
            || !self.cursor_inside
            || self.pan.is_some()
        {
            return;
        }
        let Some(layout) = self.hud_layout() else {
            return;
        };
        let direction = window_display::tactical_edge(&layout, self.cursor);
        if let Some(camera) = &mut self.camera {
            camera.center[0] += direction[0] * 480.0 * elapsed / camera.zoom;
            camera.center[1] += direction[1] * 480.0 * elapsed / camera.zoom;
        }
    }

    fn change_speed(&mut self, faster: bool) {
        if self.overlay.policy != window_overlay::ClockPolicy::Local {
            return;
        }
        self.tps = window_overlay::next_rate(self.tps, faster);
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
                            if matches!(
                                command,
                                engine_sim::Command::CancelOperation {
                                    operation: engine_sim::OperationId::EntityCast { .. },
                                    ..
                                }
                            ) {
                                queue_cancel(&mut self.orders, command);
                            } else {
                                self.orders.push_back(PendingInput::Ability(command));
                            }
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
