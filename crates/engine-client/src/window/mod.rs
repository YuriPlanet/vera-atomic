// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Camera,
    geometry::{CacheStats, StaticGeometry},
    gpu::Gpu,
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
mod reload;
mod sidebar;
mod visuals;
use crate::app as support;
use canvas_cast::TargetPrompt;
use controls::{ControlFeedback, ControlGroups, Hotkeys, TargetMode};
#[cfg(test)]
use engine_map::CellCoord;
use engine_render_proto::{Handle, RenderFramePacket};
use engine_schema::CastInput;
use engine_sim::{AbilityTarget, EntityId};
use input::PendingInput;
use inspector::Inspector;
use reload::{ReloadNotice, SandboxReload};
use sidebar::{LOCAL_HOUSE, WindowSidebar};
use std::{
    collections::{BTreeSet, VecDeque},
    error::Error,
    sync::Arc,
    time::{Duration, Instant},
};
use support::scenario::SceneFile;
use support::session::ScenarioSession;
use visuals::{SceneVisuals, meter_colors, select_visible_excluding};
use winit::event_loop::{ActiveEventLoop, EventLoop};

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
    tactical_tool: Option<crate::sidebar::TacticalAbility>,
    target_mode: Option<TargetMode>,
    outcome: Option<engine_sim::HouseOutcome>,
}

enum WorldPress {
    Select([f32; 2]),
    Formation {
        start: [f32; 2],
        path: formation_line::FormationPath,
        count: usize,
        air_only: bool,
        preview: Vec<[f32; 2]>,
        dirty: bool,
        preview_at: Option<Instant>,
    },
    Target(TargetPrompt),
    Control(TargetMode),
    Chord(TargetMode, [f32; 2]),
    ForceMove([f32; 2]),
    Tactical(crate::sidebar::TacticalAbility),
}

impl WorldPress {
    fn selection_origin(&self) -> Option<[f32; 2]> {
        match self {
            Self::Select(start)
            | Self::Chord(_, start)
            | Self::ForceMove(start)
            | Self::Formation { start, .. } => Some(*start),
            Self::Target(_) | Self::Control(_) | Self::Tactical(_) => None,
        }
    }
}

struct App {
    session: ScenarioSession,
    canvas: hud::CanvasState,
    canvas_cast: canvas_cast::CanvasCast,
    window_size: [u32; 2],
    frame: RenderFramePacket,
    previous_frame: RenderFramePacket,
    display_frame: RenderFramePacket,
    display_sprites: crate::sprite::SpriteScene,
    presentation: Handoff,
    audio: Option<crate::presentation::audio::AudioScheduler>,
    audio_player: Option<crate::session::audio_output::AudioPlayer>,
    audio_feedback: audio::AudioFeedback,
    overlay: overlay::Overlay,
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
    gpu: Option<Gpu>,
    camera: Option<Camera>,
    camera_bounds: Option<camera_bounds::PlayableView>,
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
    subframe_interpolation: bool,
    hotkeys: Hotkeys,
    formation_key: Option<winit::keyboard::KeyCode>,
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
    recording: bool,
    debug_overlay: bool,
    bug_report_pending: bool,
    spawn_inputs: Option<(Vec<u8>, Vec<u8>)>,
    ticks: u64,
    error: Option<String>,
    reload: Option<SandboxReload>,
    reload_notice: Option<ReloadNotice>,
    inspector: Option<Inspector>,
    order_rejected: bool,
    shown_title: Option<TitleState>,
}

impl App {
    fn input_dialog(&self) -> bool {
        self.controls.confirm_exit || self.controls.diplomacy || self.hotkeys.editing()
    }
    fn edge_scroll_direction(&self) -> [f32; 2] {
        if self.canvas.modal()
            || self.input_dialog()
            || !self.hotkeys.edge_scroll()
            || !self.focused
            || !self.cursor_inside
            || self.pan.is_some()
        {
            return [0.0, 0.0];
        }
        let Some(layout) = self.hud_layout() else {
            return [0.0, 0.0];
        };
        display::tactical_edge(layout, self.cursor, self.canvas.hit(self.cursor).is_some())
    }

    fn tick_camera(&mut self, now: Instant) {
        let elapsed = now
            .saturating_duration_since(self.last_camera_tick)
            .as_secs_f32()
            .min(0.1);
        self.last_camera_tick = now;
        let direction = self.edge_scroll_direction();
        if let Some(camera) = &mut self.camera {
            camera.center[0] += direction[0] * 480.0 * elapsed / camera.zoom;
            camera.center[1] += direction[1] * 480.0 * elapsed / camera.zoom;
        }
    }

    fn change_speed(&mut self, faster: bool) {
        if self.overlay.policy != overlay::ClockPolicy::Local {
            return;
        }
        self.tps = overlay::next_rate(self.tps, faster);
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
        if let Some(map) = &mut self.minimap {
            map.observe_events(self.frame.frame, &events, &self.frame, style);
        }
        if let Some(style) = style {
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
                Instant::now(),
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
            CastInput::Entity => select_visible_excluding(
                camera,
                &self.terrain_index,
                &self.display_frame.entities,
                &self.display_sprites,
                self.visuals.hidden_entities(),
                self.cursor,
                self.cursor,
            )
            .first()
            .and_then(|id| EntityId::from_wire(id.0))
            .map(AbilityTarget::Entity),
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
