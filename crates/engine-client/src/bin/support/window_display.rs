// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::fx::{Cue, CueKind};
use window_minimap::Minimap;

const SHAKE_TIME: Duration = Duration::from_millis(180);

#[derive(Default)]
pub(super) struct ViewportShake {
    impact: Option<(Instant, u8)>,
    pixels: [f32; 2],
}

impl ViewportShake {
    pub(super) fn advance(&mut self, now: Instant) {
        let Some((start, intensity)) = self.impact else {
            return;
        };
        let age = now.saturating_duration_since(start);
        if age >= SHAKE_TIME {
            *self = Self::default();
            return;
        }
        let progress = age.as_secs_f32() / SHAKE_TIME.as_secs_f32();
        let amplitude = (1.0 - progress) * f32::from(intensity);
        let phase = progress * std::f32::consts::TAU * 2.5;
        self.pixels = [amplitude * phase.sin(), amplitude * phase.cos() * 0.5];
    }

    fn camera(&self, mut base: Camera) -> Camera {
        for (center, delta) in base.center.iter_mut().zip(self.pixels) {
            *center += delta / base.zoom;
        }
        base
    }
}

fn project_point(point: engine_render_proto::fx::Point) -> [f32; 2] {
    let fixed = |value| (value as f64 / 4_294_967_296.0) as f32;
    engine_client::project(fixed(point.x), fixed(point.y), fixed(point.z))
}

impl App {
    pub(super) fn world_camera(&self) -> Option<Camera> {
        self.camera.map(|camera| self.shake.camera(camera))
    }

    pub(super) fn note_heavy_impacts(&mut self, cues: &[Cue]) {
        let (Some(config), Some(camera)) = (self.visuals.config(), self.camera) else {
            return;
        };
        let intensity = cues
            .iter()
            .filter_map(|cue| match cue.kind {
                CueKind::ProjectileArrived { template, pose, .. } => {
                    let intensity = config.definition(template)?.impact_shake;
                    if intensity == 0 {
                        return None;
                    }
                    let [x, y] = camera.screen(project_point(pose.position));
                    let viewport = camera.size.map(|value| value as u32);
                    let right = camera.size[0]
                        - self
                            .sidebar
                            .as_ref()
                            .map_or(0.0, |sidebar| sidebar.width(viewport));
                    (x >= 0.0 && y >= 0.0 && x < right && y < camera.size[1]).then_some(intensity)
                }
                _ => None,
            })
            .max();
        if let Some(intensity) = intensity {
            self.shake.impact = Some((Instant::now(), intensity));
        }
    }
    pub(super) fn title(&self) -> String {
        let mode = self.patrol.as_ref().map_or(String::new(), |points| {
            format!(
                " | Patrol: {} points, Enter to send, Esc to cancel",
                points.len()
            )
        });
        let sidebar_hint = self
            .sidebar_hint()
            .map_or_else(String::new, |(key, fallback)| {
                let text = self
                    .sidebar
                    .as_ref()
                    .map_or(fallback, |sidebar| sidebar.text(key, fallback));
                format!(" | {text}")
            });
        format!(
            "VERA Atomic{} | frame {} | {} TPS (F6/F7) | selected {}{} | shortcuts in HUD | Ctrl+click: fire Alt+click: move | Ctrl+1..0: group | arrows: pan wheel: zoom{}{}",
            match window_outcome::label(self.session.host.sim().house_outcome(LOCAL_HOUSE)) {
                Some("VICTORY") => " | VICTORY",
                Some("DEFEAT") => " | DEFEAT",
                _ => "",
            },
            self.frame.frame,
            self.tps,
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
            sidebar_hint,
            self.target_mode.map_or("", |mode| mode.hint()),
        )
    }

    fn sidebar_hint(&self) -> Option<(&'static str, &'static str)> {
        if let Some(sidebar) = &self.sidebar {
            if let Some(target) = sidebar.target {
                return Some(match target.input {
                    CastInput::Cell => ("UI:TARGETCELLHINT", "Select a target cell, Esc cancels"),
                    CastInput::Entity => {
                        ("UI:TARGETENTITYHINT", "Select a target entity, Esc cancels")
                    }
                });
            }
            if sidebar.preview.is_some() {
                return Some(("UI:FOOTPRINTHINT", "Footprint preview, Esc closes"));
            }
            if sidebar.cast_active() {
                return Some(("UI:SKILLHINT", "Skill in progress"));
            }
        }
        if let Some(mode) = self.tactical_mode {
            return match mode {
                engine_client::sidebar::TacticalAbility::Repair => Some((
                    "UI:REPAIRHINT",
                    "Repair: click an owned entity, Esc cancels",
                )),
                engine_client::sidebar::TacticalAbility::Sell => {
                    Some(("UI:SELLHINT", "Sell: click an owned entity, Esc cancels"))
                }
                engine_client::sidebar::TacticalAbility::Deploy => None,
            };
        }
        None
    }

    pub(super) fn title_state(&self) -> TitleState {
        TitleState {
            frame: self.frame.frame,
            tps: self.tps,
            selected: self.selected.len(),
            patrol_points: self.patrol.as_ref().map(Vec::len),
            order_rejected: self.order_rejected,
            sidebar_hint: self.sidebar_hint().map_or("", |(key, _)| key),
            target_mode: self.target_mode,
            outcome: self.session.host.sim().house_outcome(LOCAL_HOUSE),
        }
    }

    pub(super) fn update_title(&mut self) {
        if self
            .reload_notice
            .as_ref()
            .is_some_and(|notice| notice.failed)
        {
            return;
        }
        let state = self.title_state();
        if self.shown_title != Some(state)
            && let Some(gpu) = &self.gpu
        {
            gpu.window.set_title(&self.title());
            self.shown_title = Some(state);
        }
    }

    pub(super) fn minimap_input(&mut self, state: ElementState) -> bool {
        if state == ElementState::Released {
            if !std::mem::take(&mut self.dragging_minimap) {
                return false;
            }
            self.sidebar_pressed = None;
            return true;
        }
        if self.minimap.is_some()
            && self
                .minimap_rect()
                .is_some_and(|rect| Minimap::contains(rect, self.cursor))
        {
            self.dragging_minimap = true;
            self.world_pressed = None;
            self.sidebar_pressed = Some(SidebarPress {
                button: MouseButton::Left,
                start: self.cursor,
                hit: None,
            });
            self.pan_minimap(self.cursor);
            return true;
        }
        false
    }

    pub(super) fn minimap_rect(&self) -> Option<[f32; 4]> {
        self.sidebar
            .as_ref()?
            .minimap_rect(self.camera?.size.map(|value| value as u32))
    }

    pub(super) fn pan_minimap(&mut self, cursor: [f32; 2]) {
        if let (Some(minimap), Some(rect)) = (&self.minimap, self.minimap_rect()) {
            self.center_tactical(minimap.world_at(rect, cursor));
        }
    }

    pub(super) fn queue_selection_voice(&mut self) {
        let Some(audio) = &mut self.audio else {
            return;
        };
        self.audio_feedback.selected(self.selected.first().copied());
        if waits_for_first_order(
            self.recording,
            self.ticks,
            !self.orders.is_empty() || self.session.host.has_ai(),
        ) {
            let extra = self.audio_feedback.triggers(
                audio.config(),
                &self.session.host,
                &self.previous_frame,
                &self.frame,
                &[],
                Instant::now(),
            );
            if !extra.is_empty() {
                let admitted = audio.advance_combined(self.frame.frame, &[], &extra);
                self.play_admitted(&admitted);
            }
        }
    }

    pub(super) fn play_admitted(
        &mut self,
        admitted: &engine_client::presentation::audio::AudioBatch,
    ) {
        self.audio_started = self.audio_started.saturating_add(admitted.starts.len());
        self.audio_dropped = self.audio_dropped.saturating_add(admitted.dropped);
        if let Some(player) = &mut self.audio_player {
            player.submit(admitted);
        }
    }

    pub(super) fn note_tactical_event(&mut self, cues: &[Cue]) {
        let owned = |entity: Handle| {
            EntityId::from_wire(entity.0).is_some_and(|id| {
                match self.session.host.sim().owner(id) {
                    Some(owner) => owner == LOCAL_HOUSE,
                    None => self
                        .previous_frame
                        .entities
                        .iter()
                        .any(|actor| actor.handle == entity && actor.house == LOCAL_HOUSE.0),
                }
            })
        };
        if let Some(point) = cues.iter().rev().find_map(|cue| {
            let (entity, position) = match cue.kind {
                CueKind::UnitProduced { entity, pose, .. } => (entity, pose.position),
                CueKind::EntityDestroyed { entity, pose, .. }
                | CueKind::DamageApplied { entity, pose, .. } => (entity, pose?.position),
                CueKind::WeaponFired { source, aim, .. } => (source, aim.position),
                _ => return None,
            };
            owned(entity).then_some(position)
        }) {
            self.controls.last_event = Some(project_point(point));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shake_moves_world_but_keeps_pixel_anchored_hud_stable() {
        let start = Instant::now();
        let mut shake = ViewportShake {
            impact: Some((start, 4)),
            pixels: [0.0; 2],
        };
        let base = Camera {
            center: [35.0, 10.0],
            size: [800.0, 600.0],
            zoom: 2.0,
        };
        shake.advance(start);
        let active = shake.camera(base);
        assert_ne!(active.screen([35.0, 10.0]), base.screen([35.0, 10.0]));
        let corner = [790.0, 60.0];
        assert_eq!(active.screen(active.world(corner)), corner);
        shake.advance(start + SHAKE_TIME);
        assert_eq!(shake.camera(base).center, base.center);
    }
}
