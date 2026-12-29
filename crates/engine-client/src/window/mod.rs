// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Camera,
    geometry::{CacheStats, StaticGeometry},
    presentation::{Handoff, timing},
    terrain::TerrainIndex,
};
mod audio;
mod bug_report;
mod camera_bounds;
mod canvas_cast;
mod controls;
mod debug_overlay;
#[cfg(test)]
mod diagnostic_tests;
mod display;
mod formation_line;
mod formation_lock;
mod hover;
mod hud;
mod input;
mod inspector;
mod launch;
mod loop_events;
mod minimap;
mod outcome;
mod overlay;
#[cfg(test)]
#[path = "../../tests/fixtures/pack_hud.rs"]
mod pack_hud;
mod popups;
mod presenter;
mod reload;
mod samples;
mod settings;
mod sidebar;
mod viewport;
mod visuals;
use crate::app as support;
use canvas_cast::TargetPrompt;
use controls::{ControlFeedback, ControlGroups, Hotkeys, TargetMode};
#[cfg(test)]
use engine_map::CellCoord;
use engine_render_proto::{Handle, RenderFramePacket};
use engine_schema::CastInput;
use engine_sim::AbilityTarget;
use input::PendingInput;
use inspector::Inspector;
use reload::{ReloadNotice, ScenarioReload};
use sidebar::{LOCAL_HOUSE, WindowSidebar};
use std::{
    collections::{BTreeSet, VecDeque},
    error::Error,
    sync::Arc,
    time::{Duration, Instant},
};
use support::scenario::SceneFile;
use support::session::ScenarioSession;
use visuals::{SceneVisuals, meter_colors};
use winit::event_loop::{ActiveEventLoop, EventLoop};

fn profile_path(name: &str) -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .map(|p| p.join("VERA-Atomic").join(name))
}

// Leave space for one maximal producer frame while coalescing earlier ones.
const PRESENTATION_QUEUE_CAPACITY: usize = 2 * engine_sim::MAX_PRESENTATION_EVENTS_PER_FRAME;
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
    tactical_tool: Option<crate::sidebar::TacticalAbility>,
    target_mode: Option<TargetMode>,
    outcome: Option<engine_sim::HouseOutcome>,
}

enum WorldPress {
    Select {
        start: [f32; 2],
        dragged: bool,
        by_type: bool,
        chord: Option<controls::Chord>,
    },
    Formation {
        path: formation_line::FormationPath,
        count: usize,
        air_only: bool,
        preview: Vec<[f32; 2]>,
        dirty: bool,
        preview_at: Option<Instant>,
    },
    Target(TargetPrompt),
    Control(TargetMode),
    Tactical(crate::sidebar::TacticalAbility),
}

impl WorldPress {
    fn sample_selection(&mut self, point: [f32; 2]) {
        if let Self::Select { start, dragged, .. } = self {
            *dragged |= controls::is_drag(*start, point);
        }
    }

    fn drag_origin(&self, end: [f32; 2]) -> Option<[f32; 2]> {
        match self {
            Self::Select { start, dragged, .. } if *dragged || controls::is_drag(*start, end) => {
                Some(*start)
            }
            _ => None,
        }
    }
}

struct App {
    session: ScenarioSession,
    canvas: hud::CanvasState,
    canvas_cast: canvas_cast::CanvasCast,
    window_size: [u32; 2],
    display: viewport::Viewport,
    frame: RenderFramePacket,
    previous_frame: RenderFramePacket,
    view_clock: loop_events::ViewClock,
    display_frame: RenderFramePacket,
    display_sprites: crate::sprite::SpriteScene,
    presentation: Handoff,
    audio: Option<crate::presentation::audio::AudioScheduler>,
    audio_player: Option<crate::session::audio_output::AudioPlayer>,
    audio_feedback: audio::AudioFeedback,
    overlay: overlay::Overlay,
    popups: popups::Popups,
    audio_started: usize,
    audio_dropped: usize,
    visuals: SceneVisuals,
    lighting: visuals::SceneLighting,
    shake: display::ViewportShake,
    sidebar: Option<WindowSidebar>,
    minimap: Option<minimap::Minimap>,
    dragging_minimap: bool,
    visual_alpha: Vec<Option<i64>>,
    meter_colors: Vec<[f32; 3]>,
    terrain_index: TerrainIndex,
    terrain_geometry: StaticGeometry,
    terrain_shadows: support::retail::TerrainShadows,
    cache_stats: CacheStats,
    gpu: Option<presenter::Presenter>,
    camera: Option<Camera>,
    camera_bounds: Option<camera_bounds::PlayableView>,
    display_camera: Option<Camera>,
    selected: BTreeSet<Handle>,
    cursor: [f32; 2],
    cursor_inside: bool,
    focused: bool,
    world_pressed: Option<WorldPress>,
    subframe_interpolation: bool,
    hotkeys: Hotkeys,
    selection_preferences: crate::sidebar::SelectionPreferences,
    formation_key: Option<controls::Trigger>,
    formation_locks: formation_lock::FormationLocks,
    controls: ControlFeedback,
    center_on_observer: bool,
    tactical_mode: Option<crate::sidebar::TacticalAbility>,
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
    samples: Option<samples::Samples>,
    recording: bool,
    debug_overlay: bool,
    bug_report_pending: bool,
    spawn_inputs: Option<(Vec<u8>, Vec<u8>)>,
    ticks: u64,
    error: Option<String>,
    reload: Option<ScenarioReload>,
    reload_notice: Option<ReloadNotice>,
    inspector: Option<Inspector>,
    order_rejected: bool,
    shown_title: Option<TitleState>,
}

impl App {
    fn toggle_diplomacy(&mut self) {
        self.clear_pointer_capture();
        self.controls.diplomacy = !self.controls.diplomacy;
        self.popups.scroll(isize::MIN);
    }

    fn input_dialog(&self) -> bool {
        self.popups.result.finished()
            || self.display.confirming()
            || self.controls.confirm_exit
            || self.controls.diplomacy
            || self.hotkeys.editing()
            || self.controls.comms.editing()
    }
    fn change_speed(&mut self, faster: bool) {
        self.set_rate(overlay::next_rate(self.tps, faster));
    }
    fn set_rate(&mut self, rate: u32) {
        if self.overlay.policy != overlay::ClockPolicy::Local {
            return;
        }
        self.tps = rate;
        self.tick_period = timing::tick_interval(self.tps).expect("supported rate");
        self.next_tick = Instant::now() + self.tick_period;
        self.previous_frame = self.frame.clone();
    }

    fn deliver_cues(&mut self) -> Result<(), crate::visuals::VisualError> {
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

        if let Some(role) = self.tactical_mode
            && !self
                .sidebar
                .as_ref()
                .is_some_and(|s| s.has_tool_target(&self.session.host, &self.frame, role))
        {
            self.tactical_mode = None;
        }
        self.visuals.set_animation_rate(self.tps);
        let dropped = self.visuals.update_with_terrain(
            &self.frame,
            &batch.cues,
            &self.visual_alpha,
            Some(&self.terrain_index),
            Some(&self.session.host),
        )?;
        let events = self.tactical_events(&batch.cues);
        let style = self.visuals.config().and_then(|c| c.tactical.as_ref());
        if let Some(style) = style
            && !self.session.host.spectating()
        {
            self.controls.tactical.receipts(
                style,
                &self.frame,
                self.session.host.sim().counter_receipts(),
            );
            self.controls.tactical.observe(
                style,
                &self.previous_frame,
                &self.frame,
                &events,
                Instant::now(),
            );
        }
        self.note_heavy_impacts();
        let mut animation_audio = self.visuals.take_animation_audio(
            self.audio.as_ref().map(|audio| audio.config()),
            self.frame.frame,
        );
        if let Some(audio) = &mut self.audio {
            let mut extra = self.audio_feedback.triggers(
                audio.config(),
                &self.session.host,
                &self.previous_frame,
                &self.frame,
                &events,
                self.visuals.config().and_then(|c| c.tactical.as_ref()),
            );
            extra.append(&mut animation_audio);
            self.play_audio(&batch.cues, &extra);
        }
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

    fn pick_active_target(&mut self, camera: &Camera, target: TargetPrompt) {
        let picked = match target.input {
            CastInput::Cell => self.pick_surface(camera).map(AbilityTarget::Surface),
            CastInput::Entity => self.pick_entity(camera).map(AbilityTarget::Entity),
        };
        if let Some(AbilityTarget::Surface(at)) = picked
            && !self.session.host.sim().known_target_possible(
                LOCAL_HOUSE,
                target.ability,
                target.stage(),
                at.node.cell,
            )
        {
            if let Some(sidebar) = &mut self.sidebar {
                sidebar.set_feedback(sidebar::Feedback::NoTerrain, self.frame.frame);
            }
            return;
        }
        if let Some(picked) = picked {
            self.canvas_cast
                .choose(&self.session.host, picked, &mut self.orders);
        } else if let Some(sidebar) = &mut self.sidebar {
            sidebar.note_target_miss(self.frame.frame);
        }
    }
}

/// Run the in-match window client.
pub fn run() -> Result<(), Box<dyn Error>> {
    launch::run()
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
