// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::fx::{Cue, CueKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Alert {
    Combat,
    Base,
    Collector,
    AlliedBase,
    Detected,
    Notice(u32),
}

pub(super) fn attack_class(
    rules: &engine_schema::Rules,
    template: u32,
    allied: bool,
    style: Option<&crate::visuals::TacticalStyle>,
) -> Option<Alert> {
    let def = rules.templates().get(template as usize)?;
    let building = def.locomotor.is_none() && !def.footprint.is_empty();
    if allied {
        return building.then_some(Alert::AlliedBase);
    }
    let collector = style
        .filter(|s| !s.collector_templates.is_empty())
        .map_or_else(
            || def.route_cycle.is_some(),
            |s| s.collector_templates.contains(&template),
        );
    Some(if collector {
        Alert::Collector
    } else if building {
        Alert::Base
    } else {
        Alert::Combat
    })
}

/// Consult tags only for authorized, visible entities in the listener's snapshot.
pub(super) fn sensed_contact(
    host: &crate::session::SessionHost,
    frame: &RenderFramePacket,
    e: &engine_render_proto::Entity,
) -> bool {
    let Some(tag) = host
        .rules()
        .templates()
        .get(e.template_id as usize)
        .and_then(|d| d.visibility_hidden_tag)
    else {
        return false;
    };
    frame.observer == Some(LOCAL_HOUSE.0)
        && frame.radar_enabled
        && !e.blueprint_pending
        && e.identity.known_house().is_some_and(|owner| {
            host.sim()
                .houses_are_allied(LOCAL_HOUSE, engine_sim::HouseId(owner))
                == Some(false)
        })
        && super::minimap::point_visible(
            frame.fog.as_ref(),
            engine_render_proto::fx::Point {
                x: e.x,
                y: e.y,
                z: e.z,
            },
        )
        && engine_sim::EntityId::from_wire(e.handle.0)
            .is_some_and(|id| host.sim().has_tag(engine_sim::ScopeTarget::Entity(id), tag))
}

const PRESENTATION_HZ: f32 = 15.;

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

pub(super) fn notices<'a>(
    host: &'a crate::session::SessionHost,
    frame: &RenderFramePacket,
) -> impl Iterator<Item = (u32, u32, engine_render_proto::fx::Point)> + 'a {
    let allowed = frame.observer == Some(LOCAL_HOUSE.0)
        && frame.frame == host.sim().frame()
        && frame
            .fog
            .as_ref()
            .is_none_or(|fog| fog.observer == LOCAL_HOUSE.0);
    host.sim()
        .notices(LOCAL_HOUSE)
        .filter(move |_| allowed)
        .map(|notice| {
            let pose = notice.pose;
            (
                notice.tag.0,
                notice.template.0,
                engine_render_proto::fx::Point {
                    x: pose.position.x.to_bits(),
                    y: pose.position.y.to_bits(),
                    z: pose.z.to_bits(),
                },
            )
        })
}

pub(super) fn project_point(point: engine_render_proto::fx::Point) -> [f32; 2] {
    let fixed = |value| (value as f64 / 4_294_967_296.0) as f32;
    crate::project(fixed(point.x), fixed(point.y), fixed(point.z))
}

impl App {
    pub(super) fn clear_pointer_capture(&mut self) {
        self.popups.invalidate();
        self.world_pressed = None;
        self.formation_key = None;
        self.controls.pointer = None;
        self.controls.type_key = Default::default();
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
        if self.session.host.spectating() {
            return format!(
                "VERA Atomic | 观战 | {} AI | {} | 帧 {} | {} / {} 变速 | Esc 退出",
                self.popups.roster.len(),
                timing::rate_label(self.tps, "帧/秒"),
                self.frame.frame,
                self.hotkeys.label(controls::Action::Slower),
                self.hotkeys.label(controls::Action::Faster)
            );
        }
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
                "{} | frame {} | {} ({}/{}) | selected {}{} | {} fire | {} move | {} scroll | {}/{} zoom{}{}"
            ),
            match outcome::label(self.session.host.sim().house_outcome(LOCAL_HOUSE)) {
                Some("VICTORY") => " | VICTORY",
                Some("DEFEAT") => " | DEFEAT",
                _ => "",
            },
            self.frame.frame,
            timing::rate_label(self.tps, "TPS"),
            self.hotkeys.label(controls::Action::Slower),
            self.hotkeys.label(controls::Action::Faster),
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
            self.hotkeys.label(controls::Action::ForceAttack),
            self.hotkeys.label(controls::Action::ForceMove),
            self.hotkeys.label(controls::Action::Scroll),
            self.hotkeys.label(controls::Action::ZoomIn),
            self.hotkeys.label(controls::Action::ZoomOut),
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
            outcome: (!self.session.host.spectating())
                .then(|| self.session.host.sim().house_outcome(LOCAL_HOUSE))
                .flatten(),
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
                self.visuals.config().and_then(|cfg| cfg.tactical.as_ref()),
            );
            if !extra.is_empty() {
                self.play_audio(&[], &extra);
            }
        }
    }

    pub(super) fn tactical_events(&mut self, cues: &[Cue]) -> Vec<Cue> {
        let style = self.visuals.config().and_then(|cfg| cfg.tactical.as_ref());
        let viewport = self.camera.as_ref().map(|c| {
            (
                c,
                self.hud_layout()
                    .map_or([0., 0., c.size[0], c.size[1]], |l| l.tactical),
            )
        });
        let events = collect_events(
            &mut self.controls.events,
            &self.previous_frame,
            &self.frame,
            self.session.host.rules(),
            style,
            viewport,
            cues,
        );
        if self.frame.observer == self.previous_frame.observer
            && let Some(style) = style
        {
            self.controls.tactical.observe_notices(
                style,
                &mut self.controls.events,
                &self.session.host,
                &self.frame,
                Instant::now(),
            );
        }
        if let Some(map) = &mut self.minimap {
            map.observe_events(self.frame.frame, &events, &self.frame, style);
            if self.frame.observer == self.previous_frame.observer
                && let Some(style) = style
            {
                map.observe_signals(
                    &mut self.controls.events,
                    &self.session.host,
                    &self.frame,
                    style,
                );
            }
        }
        events
    }
}

/// The session already restricted cues to this observer. Ordinary combat
/// notifications additionally require control of the affected unit. Emissions
/// are public at a visible point and opt into location history and radar separately.
pub(super) fn collect_events(
    history: &mut controls::EventHistory,
    previous: &RenderFramePacket,
    frame: &RenderFramePacket,
    rules: &engine_schema::Rules,
    style: Option<&crate::visuals::TacticalStyle>,
    viewport: Option<(&Camera, [f32; 4])>,
    cues: &[Cue],
) -> Vec<Cue> {
    if frame.observer != previous.observer
        || frame.observer.is_some_and(|o| o != LOCAL_HOUSE.0)
        || frame
            .fog
            .as_ref()
            .is_some_and(|view| Some(view.observer) != frame.observer)
    {
        *history = Default::default();
        return Vec::new();
    }
    let owners = |packet: &engine_render_proto::RenderFramePacket| {
        packet
            .entities
            .iter()
            .map(|e| {
                (
                    e.handle,
                    (e.identity.controlled_by(LOCAL_HOUSE.0), e.blueprint_pending),
                )
            })
            .collect::<std::collections::HashMap<_, _>>()
    };
    let (mut before, mut current) = (None, None);
    let mut events = Vec::new();
    for &cue in cues {
        if let CueKind::Emitted { template, pose, .. } = cue.kind {
            if let Some(style) = style
                && super::minimap::point_visible(frame.fog.as_ref(), pose.position)
            {
                if style.locate_events.contains(&template) {
                    history.push(project_point(pose.position));
                }
                if style.radar_events.contains(&template) {
                    events.push(cue);
                }
            }
            continue;
        }
        let (id, p) = match cue.kind {
            CueKind::UnitProduced { entity, pose, .. }
            | CueKind::BlueprintPlaced { entity, pose, .. }
            | CueKind::EntityDestroyed {
                entity,
                pose: Some(pose),
                ..
            } => (entity, pose.position),
            CueKind::DamageApplied {
                hit,
                entity,
                pose: Some(pose),
                ..
            } if hit.alerts_owner || hit.alerts_ally => (entity, pose.position),
            CueKind::WeaponFired {
                source,
                source_pose,
                ..
            } => (source, source_pose.position),
            _ => continue,
        };
        // A lethal hit and removal can share a frame. Prefer the live
        // disclosure (including an ownership change), then the last
        // authorized owner for already removed, fielded objects.
        let Some(&(owned, pending)) = current
            .get_or_insert_with(|| owners(frame))
            .get(&id)
            .or_else(|| {
                before
                    .get_or_insert_with(|| owners(previous))
                    .get(&id)
                    .filter(|(_, pending)| !pending)
            })
        else {
            continue;
        };
        let allied = matches!(cue.kind, CueKind::DamageApplied { hit, .. } if hit.alerts_ally && !hit.alerts_owner);
        if owned == allied
            || (allied && pending)
            || !super::minimap::point_visible(frame.fog.as_ref(), p)
        {
            continue;
        }
        if let Some(s) = style {
            let alert = match cue.kind {
                CueKind::DamageApplied { template, .. } => {
                    let Some(class) = attack_class(rules, template, allied, style) else {
                        continue;
                    };
                    match class {
                        Alert::Combat => {
                            let Some((camera, rect)) = viewport else {
                                continue;
                            };
                            if pending
                                || !history.accept_offscreen_hit(
                                    cue.frame,
                                    s.combat_alert_interval,
                                    camera.screen(project_point(p)),
                                    rect,
                                )
                            {
                                continue;
                            }
                            None
                        }
                        class => Some(class),
                    }
                }
                CueKind::WeaponFired { .. } => Some(Alert::Combat),
                _ => None,
            };
            if let Some(class) = alert
                && !history.accept(
                    cue.frame,
                    class,
                    [(p.x >> 32) as i32, (p.y >> 32) as i32],
                    if matches!(class, Alert::Base | Alert::AlliedBase) {
                        s.base_suppress_ticks
                    } else {
                        s.suppress_ticks
                    },
                    s.radius,
                )
            {
                continue;
            }
        }
        if !pending && style.is_none_or(|s| s.removals.accepts(&cue.kind)) {
            history.push(project_point(p));
        }
        events.push(cue);
    }
    events
}

fn radar_drag_allowed(previously_disabled: bool, disabled_now: bool, radar_enabled: bool) -> bool {
    radar_enabled && !previously_disabled && !disabled_now
}

#[cfg(test)]
mod tests {
    use super::*;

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
