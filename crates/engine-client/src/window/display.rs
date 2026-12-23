// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::fx::{Cue, CueKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Alert {
    Combat,
    Base,
    Collector,
}
pub(super) fn attack_class(rules: &engine_schema::Rules, template: u32) -> Alert {
    let Some(def) = rules.templates().get(template as usize) else {
        return Alert::Combat;
    };
    if def.route_cycle.is_some() {
        Alert::Collector
    } else if def.locomotor.is_none() && !def.footprint.is_empty() {
        Alert::Base
    } else {
        Alert::Combat
    }
}

const PRESENTATION_HZ: f32 = 15.;

pub(super) fn tactical_edge(
    layout: &crate::ui_canvas::layout::CanvasLayout,
    cursor: [f32; 2],
    over_control: bool,
) -> [f32; 2] {
    if !crate::ui_canvas::layout::contains(layout.tactical, cursor) || over_control {
        return [0.0, 0.0];
    }
    let rect = layout.tactical;
    timing::edge_direction(
        [cursor[0] - rect[0], cursor[1] - rect[1]],
        [rect[2] - rect[0], rect[3] - rect[1]],
    )
}

pub(super) fn center_on_tactical(camera: &Camera, rect: [f32; 4], point: [f32; 2]) -> [f32; 2] {
    [
        point[0] + (camera.size[0] - rect[0] - rect[2]) * 0.5 / camera.zoom,
        point[1] + (camera.size[1] - rect[1] - rect[3]) * 0.5 / camera.zoom,
    ]
}

#[derive(Default)]
pub(super) struct ViewportShake {
    impact: Option<(Instant, crate::visuals::Shake, [f32; 2])>,
    pixels: [f32; 2],
}

impl ViewportShake {
    fn start(&mut self, now: Instant, style: crate::visuals::Shake, seed: u32) {
        let mut rng = seed;
        let amplitude = style.amplitude.map(|[lo, hi]| {
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            f32::from(lo) + ((rng >> 16) % u32::from(hi - lo + 1)) as f32
        });
        self.impact = Some((now, style, amplitude));
        self.advance(now);
    }

    pub(super) fn advance(&mut self, now: Instant) {
        let Some((start, style, amplitude)) = self.impact else {
            return;
        };
        let age = now.saturating_duration_since(start).as_secs_f32() * PRESENTATION_HZ;
        if age >= f32::from(style.ticks) {
            *self = Self::default();
            return;
        }
        let envelope = (1. - age / f32::from(style.ticks)).powf(style.decay);
        let (x, y) = (age * std::f32::consts::TAU / f32::from(style.period)).sin_cos();
        self.pixels = [amplitude[0] * envelope * x, amplitude[1] * envelope * y];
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
    crate::project(fixed(point.x), fixed(point.y), fixed(point.z))
}

impl App {
    pub(super) fn clear_pointer_capture(&mut self) {
        self.world_pressed = None;
        self.formation_key = None;
        self.right_pressed = None;
        self.right_dragged = false;
        self.pan = None;
        self.dragging_minimap = false;
        self.canvas.clear_capture();
    }
    pub(super) fn hud_layout(&self) -> Option<&crate::ui_canvas::layout::CanvasLayout> {
        self.canvas
            .presented_layout()
            .or(self.canvas.layout.as_deref())
    }
    pub(super) fn refresh_canvas(&mut self) -> Result<(), String> {
        let screen = self
            .camera
            .ok_or("canvas has no camera")?
            .size
            .map(|value| value.max(1.0) as u32);
        let side = self
            .session
            .host
            .houses()
            .get(LOCAL_HOUSE.0 as usize)
            .ok_or("missing observer house")?
            .side;
        self.canvas
            .resolve_for_side(
                &self.session.host,
                &self.selected,
                screen,
                side,
                self.sidebar.as_ref(),
            )
            .ok_or_else(|| "no canvas layout for observer side".to_owned())?;
        Ok(())
    }
    pub(super) fn world_camera(&self) -> Option<Camera> {
        self.camera.map(|camera| self.shake.camera(camera))
    }

    pub(super) fn note_heavy_impacts(&mut self) {
        if self.frame.observer != self.previous_frame.observer
            || self.frame.frame < self.previous_frame.frame
        {
            self.shake = ViewportShake::default();
        }
        let Some(camera) = self.camera else { return };
        let clip = self.hud_layout().map(|l| l.tactical);
        let best = self
            .visuals
            .camera_impacts()
            .filter(|(point, _, _)| {
                let [x, y] = camera.screen(project_point(*point));
                clip.map_or_else(
                    || (0.0..camera.size[0]).contains(&x) && (0.0..camera.size[1]).contains(&y),
                    |r| crate::ui_canvas::layout::contains(r, [x, y]),
                )
            })
            .max_by_key(|(_, style, _)| style.amplitude.map(|a| a[1]).into_iter().max());
        if let Some((_, style, seed)) = best {
            self.shake.start(Instant::now(), style, seed);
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
                if let Some(crate::sidebar::TacticalAbility::PickSelf(name)) = self.tactical_mode
                    && let Some((_, label)) = self.sidebar.as_ref().and_then(|s| s.tool(name))
                {
                    return format!(" | {label} · {text}");
                }
                format!(" | {text}")
            });
        format!(
            concat!(
                "VERA Atomic ",
                env!("VERA_GIT_HASH"),
                "{} | frame {} | {} TPS (F6/F7) | selected {}{} | shortcuts in HUD | Ctrl+click: fire Alt+click: move | Ctrl+1..0: group | arrows: pan wheel: zoom{}{}"
            ),
            match outcome::label(self.session.host.sim().house_outcome(LOCAL_HOUSE)) {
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
        if let Some(target) = self.canvas_cast.prompt(&self.session.host) {
            return Some(match target.input {
                CastInput::Cell => ("UI:TARGETCELLHINT", "Select a target cell, Esc cancels"),
                CastInput::Entity => ("UI:TARGETENTITYHINT", "Select a target entity, Esc cancels"),
            });
        }
        if let Some(sidebar) = &self.sidebar
            && sidebar.preview.is_some()
        {
            return Some(("UI:FOOTPRINTHINT", "Footprint preview, Esc closes"));
        }
        if self.canvas_cast.active() {
            return Some(("UI:SKILLHINT", "Skill in progress"));
        }
        if self.tactical_mode.is_some() {
            return Some(("UI:PICKSELFHINT", "Click a controlled object, Esc cancels"));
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
            tactical_tool: self.tactical_mode,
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

    pub(super) fn pan_minimap(&mut self, cursor: [f32; 2]) {
        if let Some(capture) = self.canvas.capture.as_ref()
            && let Some(point) = self.minimap_point(capture.node, cursor, true)
        {
            self.center_tactical(point);
        }
    }

    pub(super) fn minimap_point(
        &self,
        id: crate::ui_canvas::NodeId,
        cursor: [f32; 2],
        clamp: bool,
    ) -> Option<[f32; 2]> {
        let crate::ui_canvas::Widget::Minimap(map) = &self.canvas.config.node(id)?.widget else {
            return None;
        };
        let unavailable = map
            .disabled_when
            .as_ref()
            .and_then(|condition| condition.id)
            .is_some_and(|id| {
                let mut budget = 16_384;
                self.session
                    .host
                    .sim()
                    .observe_house_condition(LOCAL_HOUSE, id, &mut budget)
                    .unwrap_or(true)
            });
        if !radar_drag_allowed(
            self.canvas.presented_disabled(id),
            unavailable,
            self.frame.radar_enabled,
        ) || !self.canvas.eligible_now_with_frame(
            &self.session.host,
            &self.frame,
            &self.selected,
            id,
            self.sidebar.as_ref(),
        ) {
            return None;
        }
        let minimap = self.minimap.as_ref()?;
        let layout = self.canvas.presented_layout()?;
        let rect = map.content_rect(layout.node(id)?.rect, layout.scale);
        (rect[0] < rect[2] && rect[1] < rect[3] && (clamp || minimap.contains_map(rect, cursor)))
            .then(|| minimap.world_at(rect, cursor))
    }

    pub(super) fn queue_selection_voice(&mut self) {
        self.controls.tactical.confirm(self.frame.frame);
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
                self.play_audio(&[], &extra);
            }
        }
    }

    pub(super) fn tactical_events(&mut self, cues: &[Cue]) -> Vec<Cue> {
        if self.frame.observer != self.previous_frame.observer
            || self.frame.observer.is_some_and(|o| o != LOCAL_HOUSE.0)
        {
            self.controls.events = Default::default();
            return Vec::new();
        }
        let style = self.visuals.config().and_then(|cfg| cfg.tactical.as_ref());
        let mut before = None;
        let mut events = Vec::new();
        for &cue in cues {
            let (id, p) = match cue.kind {
                CueKind::UnitProduced { entity, pose, .. }
                | CueKind::BlueprintPlaced { entity, pose, .. }
                | CueKind::EntityDestroyed {
                    entity,
                    pose: Some(pose),
                    ..
                }
                | CueKind::DamageApplied {
                    hit:
                        engine_render_proto::fx::Hit {
                            environmental: false,
                            ..
                        },
                    entity,
                    pose: Some(pose),
                    ..
                } => (entity, pose.position),
                CueKind::WeaponFired {
                    source,
                    source_pose,
                    ..
                } => (source, source_pose.position),
                _ => continue,
            };
            let Some(handle) = EntityId::from_wire(id.0) else {
                continue;
            };
            let owned = self.session.host.sim().owner(handle).map_or_else(
                || {
                    before
                        .get_or_insert_with(|| {
                            self.previous_frame
                                .entities
                                .iter()
                                .filter(|e| e.house == LOCAL_HOUSE.0 && !e.blueprint_pending)
                                .map(|e| e.handle)
                                .collect::<std::collections::HashSet<_>>()
                        })
                        .contains(&id)
                },
                |o| o == LOCAL_HOUSE,
            );
            if !owned || !super::minimap::point_visible(self.frame.fog.as_ref(), p) {
                continue;
            }
            if let Some(s) = style {
                let alert = match cue.kind {
                    CueKind::DamageApplied { template, .. } => {
                        Some(attack_class(self.session.host.rules(), template))
                    }
                    CueKind::WeaponFired { .. } => Some(Alert::Combat),
                    _ => None,
                };
                if let Some(class) = alert
                    && !self.controls.events.accept(
                        cue.frame,
                        class,
                        [(p.x >> 32) as i32, (p.y >> 32) as i32],
                        s.suppress_ticks,
                        s.radius,
                    )
                {
                    continue;
                }
            }
            if style.is_none_or(|s| s.removals.accepts(&cue.kind))
                && self.session.host.sim().is_blueprint_pending(handle) != Some(true)
            {
                self.controls.events.push(project_point(p));
            }
            events.push(cue);
        }
        events
    }
}

fn radar_drag_allowed(previously_disabled: bool, disabled_now: bool, radar_enabled: bool) -> bool {
    radar_enabled && !previously_disabled && !disabled_now
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_scrolling_uses_tactical_viewport_and_excludes_controls() {
        let layout = crate::ui_canvas::layout::CanvasLayout {
            viewport: [800, 600],
            scale: 1.0,
            tactical: [0.0, 0.0, 560.0, 568.0],
            nodes: Vec::new(),
            layout_budget_exceeded: None,
            slot_work: 0,
        };
        assert_eq!(
            tactical_edge(&layout, [300.0, layout.tactical[3] - 1.0], false),
            [0.0, 1.0]
        );
        assert_eq!(
            tactical_edge(&layout, [300.0, layout.tactical[3] + 1.0], false),
            [0.0, 0.0]
        );
        assert_eq!(tactical_edge(&layout, [799.0, 300.0], false), [0.0, 0.0]);
        assert_eq!(tactical_edge(&layout, [300.0, 567.0], true), [0.0, 0.0]);
    }

    #[test]
    fn camera_centers_map_point_in_visible_tactical_region() {
        let layout = crate::ui_canvas::layout::CanvasLayout {
            viewport: [800, 600],
            scale: 1.0,
            tactical: [0.0, 0.0, 560.0, 568.0],
            nodes: Vec::new(),
            layout_budget_exceeded: None,
            slot_work: 0,
        };
        let mut camera = Camera {
            center: [0.0, 0.0],
            size: [800.0, 600.0],
            zoom: 2.0,
        };
        let target = [120.0, -40.0];
        camera.center = center_on_tactical(&camera, layout.tactical, target);
        let rect = layout.tactical;
        let actual = camera.world([(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0]);
        assert!((actual[0] - target[0]).abs() < 0.001 && (actual[1] - target[1]).abs() < 0.001);
    }

    #[test]
    fn radar_drag_stops_when_power_condition_changes() {
        assert!(radar_drag_allowed(false, false, true));
        assert!(!radar_drag_allowed(false, true, true));
        assert!(!radar_drag_allowed(true, false, true));
        assert!(!radar_drag_allowed(false, false, false));
    }

    #[test]
    fn shake_moves_world_but_keeps_pixel_anchored_hud_stable() {
        let start = Instant::now();
        let mut shake = ViewportShake::default();
        shake.start(
            start,
            crate::visuals::Shake {
                amplitude: [[4, 4], [7, 7]],
                ticks: 6,
                period: 2,
                decay: 1.,
            },
            0,
        );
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
        assert_eq!(shake.pixels, [0., 7.]);
        shake.advance(start + Duration::from_millis(33));
        assert!((3.5..4.).contains(&shake.pixels[0]));
        assert!(shake.pixels[1].abs() < 0.2);
        shake.advance(start + Duration::from_millis(400));
        assert_eq!(shake.camera(base).center, base.center);
    }
}
