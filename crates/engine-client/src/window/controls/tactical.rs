// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Local command feedback. The renderer only holds clocks and finished
//! messages. Targets, cargo and group membership stay with their owners.
use super::{ControlGroups, LOCAL_HOUSE, rally::rgba};
use crate::{
    Camera, sidebar::SidebarDraw, sidebar_render::measure_scaled_text, visuals::TacticalStyle,
};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fog::FogCell,
    fx::{Cue, CueKind},
};
use engine_sim::Command;
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    time::Instant,
};

mod indicators;
mod lines;
pub(in crate::window) use indicators::RangeContext;
pub(in crate::window) use lines::Orders;

pub(in crate::window) fn disclosed(frame: &RenderFramePacket, entity: &Entity) -> bool {
    !entity.blueprint_pending
        && frame.observer.is_none_or(|owner| owner == LOCAL_HOUSE.0)
        && frame.fog.as_ref().is_none_or(|fog| {
            fog.observer == LOCAL_HOUSE.0
                && fog.get((entity.x >> 32) as i32, (entity.y >> 32) as i32) == FogCell::Visible
        })
}

#[derive(Default)]
pub(in crate::window) struct Feedback {
    pub(in crate::window) examined: Option<engine_render_proto::ObservedKey>,
    amounts: VecDeque<indicators::Amount>,
    confirmed: Option<u64>,
    last_capture_check: Option<u64>,
    last_notice_frame: Option<u64>,
    hover: crate::window::hover::Hover<Handle>,
    messages: VecDeque<(Instant, String)>,
}

impl Feedback {
    pub(in crate::window) fn confirm(&mut self, frame: u64) {
        self.confirmed = Some(frame);
    }
    pub(in crate::window) fn submitted(
        &mut self,
        style: &TacticalStyle,
        command: &Command,
        frame: u64,
        rejected: bool,
        now: Instant,
    ) {
        if rejected {
            if let Some(text) = &style.rejected {
                self.push(style, now, text.clone());
            }
        } else if matches!(
            command,
            Command::Move { .. }
                | Command::MoveOnSurface { .. }
                | Command::Patrol { .. }
                | Command::Attack { .. }
                | Command::ForceAttack { .. }
                | Command::AttackMove { .. }
                | Command::Guard { .. }
        ) {
            self.confirm(frame);
        }
    }

    pub(super) fn push(&mut self, style: &TacticalStyle, now: Instant, text: String) {
        while self.messages.len() >= style.limit {
            self.messages.pop_front();
        }
        self.messages
            .push_back((now, text.chars().take(111).collect()));
    }

    pub(in crate::window) fn observe(
        &mut self,
        style: &TacticalStyle,
        previous: &RenderFramePacket,
        current: &RenderFramePacket,
        cues: &[Cue],
        now: Instant,
    ) {
        if previous.observer != current.observer
            || current.observer.is_some_and(|o| o != LOCAL_HOUSE.0)
        {
            *self = Self::default();
            return;
        }
        if self.examined.is_some_and(|key| {
            !current
                .entities
                .iter()
                .any(|e| e.observed_key() == key && disclosed(current, e))
        }) {
            self.examined = None;
        }
        if style.has_captures()
            && current.observer == Some(LOCAL_HOUSE.0)
            && previous.frame.checked_add(1) == Some(current.frame)
            && self.last_capture_check.replace(current.frame) != Some(current.frame)
        {
            let mut prior = None;
            for entity in &current.entities {
                if !entity.identity.controlled_by(LOCAL_HOUSE.0) {
                    continue;
                }
                let Some(text) = style.capture_message(entity.template_id) else {
                    continue;
                };
                if !disclosed(current, entity) {
                    continue;
                }
                let index = prior.get_or_insert_with(|| {
                    previous
                        .entities
                        .iter()
                        .filter(|e| {
                            style.capture_message(e.template_id).is_some() && disclosed(previous, e)
                        })
                        .filter_map(|e| {
                            Some((e.handle, (e.template_id, e.identity.known_house()?)))
                        })
                        .collect::<HashMap<_, _>>()
                });
                if crate::presentation::tag_edges::gained(
                    LOCAL_HOUSE.0,
                    entity,
                    index.get(&entity.handle).copied(),
                ) {
                    self.push(style, now, text.to_string());
                }
            }
        }
        // Build each index lazily, even when thousands of cues share a tick.
        let owned = |frame: &RenderFramePacket| {
            frame
                .entities
                .iter()
                .filter(|e| e.identity.controlled_by(LOCAL_HOUSE.0) && disclosed(frame, e))
                .map(|e| (e.handle, e.template_id))
                .collect::<HashMap<_, _>>()
        };
        let (mut before, mut after) = (None, None);
        for cue in cues.iter().filter(|cue| style.removals.accepts(&cue.kind)) {
            let (entity, template, label, removed) = match cue.kind {
                CueKind::UnitProduced {
                    entity, template, ..
                } => (entity, template, &style.ready, false),
                CueKind::BlueprintPlaced {
                    entity, template, ..
                } => (entity, template, &style.placed, false),
                CueKind::EntityDestroyed {
                    entity, template, ..
                } => (entity, template, &style.lost, true),
                _ => continue,
            };
            let (Some(prefix), Some(name)) = (label, style.label(template)) else {
                continue;
            };
            let index = if removed {
                before.get_or_insert_with(|| owned(previous))
            } else {
                after.get_or_insert_with(|| owned(current))
            };
            if index.get(&entity) == Some(&template) {
                self.push(style, now, format!("{prefix}  {name}"));
            }
        }
    }

    pub(in crate::window) fn observe_notices(
        &mut self,
        style: &TacticalStyle,
        history: &mut super::EventHistory,
        host: &crate::session::SessionHost,
        frame: &RenderFramePacket,
        now: Instant,
    ) {
        use crate::window::display::{Alert, notices, project_point};
        if self.last_notice_frame.replace(frame.frame) == Some(frame.frame) {
            return;
        }
        for (tag, template, point) in notices(host, frame) {
            if let Some(&(radius, ttl)) = style.locate_notices.get(&tag)
                && history.accept(
                    frame.frame,
                    Alert::Notice(tag),
                    [(point.x >> 32) as i32, (point.y >> 32) as i32],
                    ttl,
                    radius,
                )
            {
                history.push(project_point(point));
            }
            if let Some(message) = style.notice_message(tag, template) {
                self.push(style, now, message.to_owned());
            }
        }
    }

    pub(in crate::window) fn append_text(
        &mut self,
        hud: &mut Hud<'_>,
        now: Instant,
        cursor: [f32; 2],
        hovered: Option<Handle>,
    ) {
        let style = hud.style;
        let [left, top, right, bottom] = hud.clip;
        while self.messages.front().is_some_and(|(at, _)| {
            now.saturating_duration_since(*at).as_millis() >= u128::from(style.message_ms)
        }) {
            self.messages.pop_front();
        }
        for (row, (_, message)) in self.messages.iter().enumerate() {
            hud.label([left + 3., top + row as f32 * 19.], message, [255; 3], 1.5);
        }
        // Revalidate each redraw, even while the pointer is stationary.
        let tip = hovered
            .filter(|h| !hud.hidden.contains(h))
            .and_then(|h| {
                hud.frame.entities.iter().find(|e| {
                    e.handle == h && e.identity.display_house().is_some() && disclosed(hud.frame, e)
                })
            })
            .and_then(|e| style.label(e.template_id).map(|name| (e.handle, name)));
        if !self.hover.visible(
            tip.map(|(h, _)| h),
            cursor,
            now,
            style.delay_ms,
            style.duration_ms,
        ) {
            return;
        }
        let Some((_, name)) = tip else { return };
        append_tip(
            style,
            &mut hud.draws,
            cursor,
            name,
            [left, top, right, bottom],
        );
    }
}
pub(in crate::window) fn append_tip(
    style: &TacticalStyle,
    draws: &mut Vec<SidebarDraw>,
    cursor: [f32; 2],
    name: &str,
    clip: [f32; 4],
) {
    append_tip_lines(style, draws, cursor, [name], clip)
}

pub(in crate::window) fn append_tip_lines<'a>(
    style: &TacticalStyle,
    draws: &mut Vec<SidebarDraw>,
    cursor: [f32; 2],
    lines: impl IntoIterator<Item = &'a str>,
    [left, top, right, bottom]: [f32; 4],
) {
    let scale = f32::from(style.tip_scale) / 100.;
    let stride = (scale * 8.).ceil() + 3.;
    let viewport = (right - left - 10.).max(0.);
    let limit = if style.tip_width == 0 {
        viewport
    } else {
        viewport.min(f32::from(style.tip_width))
    };
    let max_lines = (((bottom - top - 7.) / stride).floor() as usize).min(24);
    if limit < 6. || max_lines == 0 {
        return;
    }
    let mut rows = Vec::with_capacity(max_lines.min(4));
    let mut widest = 0f32;
    'wrap: for line in lines {
        let mut rest = line.trim();
        while !rest.is_empty() {
            if rows.len() == max_lines {
                break 'wrap;
            }
            let mut split = rest.len();
            let mut last_space = 0;
            let mut advance = 0.;
            for (i, ch) in rest.char_indices() {
                let next = i + ch.len_utf8();
                advance += measure_scaled_text(&rest[i..next], 1.);
                if i > 0 && advance * scale > limit {
                    split = if last_space == 0 { i } else { last_space };
                    break;
                }
                if ch.is_whitespace() {
                    last_space = next;
                }
            }
            let row = rest[..split].trim_end();
            widest = widest.max(measure_scaled_text(row, scale));
            rows.push(row);
            rest = rest[split..].trim_start();
        }
    }
    if rows.is_empty() {
        return;
    }
    let width = widest.min(limit) + 10.;
    let height = 7. + stride * rows.len() as f32;
    let x = (cursor[0] + f32::from(style.tip_x))
        .min(right - width)
        .max(left);
    let y = (cursor[1] + f32::from(style.tip_y)).max(top);
    let y = if y + height <= bottom {
        y
    } else {
        (cursor[1] - height - 4.).min(bottom - height).max(top)
    };
    let r = x + width;
    let b = y + height;
    let area = [x + 1., y + 1., r - 1., b - 1.];
    if style.tip_blur > 0 && style.tip_opacity < 100 {
        draws.push(SidebarDraw::Backdrop {
            rect: area,
            sigma: style.tip_blur,
        });
    }
    let mut fill = rgba(style.tip_fill);
    fill[3] = f32::from(style.tip_opacity) / 100.;
    draws.push(SidebarDraw::Rect {
        rect: area,
        color: fill,
    });
    for rect in [
        [x, y, r, y + 1.],
        [x, b - 1., r, b],
        [x, y + 1., x + 1., b - 1.],
        [r - 1., y + 1., r, b - 1.],
    ] {
        draws.push(SidebarDraw::Rect {
            rect,
            color: rgba(style.tip_border),
        });
    }
    for (i, line) in rows.iter().enumerate() {
        paint_label(
            crate::ui_canvas::FontRole::Body,
            draws,
            area,
            [x + 5., y + 4. + stride * i as f32],
            line,
            style.tip_text,
            scale,
        );
    }
}
fn paint_label(
    role: crate::ui_canvas::FontRole,
    draws: &mut Vec<SidebarDraw>,
    clip: [f32; 4],
    [x, y]: [f32; 2],
    value: &str,
    color: [u8; 3],
    scale: f32,
) {
    for (delta, tint) in [(1., [0., 0., 0., 1.]), (0., text_rgba(color))] {
        draws.push(SidebarDraw::ClippedText {
            role,
            origin: [x.round() + delta, y.round() + delta],
            text: value.to_owned(),
            color: tint,
            scale,
            clip,
        });
    }
}

/// Labels use the very same observer predicate that ranks admitted casters.
/// The gauge pass supplies selected or hovered entities, never an extra map scan.
pub(in crate::window) struct ProducerLabel<'a> {
    condition: engine_schema::ConditionId,
    label: &'a str,
    sim: &'a engine_sim::Sim,
    color: [u8; 3],
    scale: f32,
    budget: usize,
}
impl<'a> ProducerLabel<'a> {
    pub(in crate::window) fn new(
        selection: &'a crate::sidebar::SelectionRules,
        sim: &'a engine_sim::Sim,
        config: &crate::visuals::VisualConfig,
        scale: f32,
    ) -> Option<Self> {
        let (condition, label) = selection.preferred_producer.as_ref()?;
        let color = config
            .representative_color(LOCAL_HOUSE.0)
            .unwrap_or([255; 3]);
        Some(Self {
            condition: *condition,
            label,
            sim,
            scale,
            color,
            budget: crate::window::sidebar::MAX_TACTICAL_CONDITION_WORK,
        })
    }
}

pub(in crate::window) struct Hud<'a> {
    pub producer: Option<ProducerLabel<'a>>,
    pub health_numbers: bool,
    pub style: &'a TacticalStyle,
    pub frame: &'a RenderFramePacket,
    pub groups: &'a ControlGroups,
    pub hidden: &'a BTreeSet<Handle>,
    pub clip: [f32; 4],
    pub draws: Vec<SidebarDraw>,
}

fn clock_parts<'a>(
    text: &'a str,
    label: &str,
    frames: u64,
    paused: bool,
    percent: bool,
) -> (&'a str, &'a str) {
    if percent || (frames == 0 && !paused) {
        return (text, "");
    }
    // The producer owns the prefix. A digit in an authored name never becomes a timer.
    text.split_at(label.len() + if paused { 4 } else { 1 })
}

fn clock_text(label: &str, frames: u64, total: u64, paused: bool, percent: bool) -> String {
    let hold = if paused { "|| " } else { "" };
    if percent {
        let value = u128::from(total.saturating_sub(frames)) * 100 / u128::from(total.max(1));
        format!("{label} {hold}{value}%")
    } else if frames == 0 && !paused {
        format!("{label} READY")
    } else {
        let seconds = frames.div_ceil(15);
        format!("{label} {hold}{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

// Glyph cache bytes go straight into an sRGB texture. Only the frame's
// vertex colours need the linear conversion performed by rgba().
pub(super) fn text_rgba([r, g, b]: [u8; 3]) -> [f32; 4] {
    [r, g, b, 255].map(|v| f32::from(v) / 255.)
}

impl Hud<'_> {
    pub(in crate::window) fn append_clocks(
        &mut self,
        sim: &engine_sim::Sim,
        config: &crate::visuals::VisualConfig,
        font_scale: f32,
    ) {
        let [left, top, right, bottom] = self.clip;
        let mut y = bottom - 20. * font_scale;
        for (&binding, label) in &self.style.public_clocks {
            for (owner, timer) in sim
                .public_timers(engine_schema::UiBindingId(binding))
                .into_iter()
                .enumerate()
            {
                let Some((frames, total, paused)) = timer else {
                    continue;
                };
                let owner = owner as u32;
                if y < top {
                    return;
                }
                let color = config.representative_color(owner).unwrap_or([255; 3]);
                let text = clock_text(label, frames, total, paused, self.style.clock_percent);
                let (body, remaining) =
                    clock_parts(&text, label, frames, paused, self.style.clock_percent);
                let advance = measure_scaled_text(body, font_scale);
                let width = advance
                    + crate::sidebar_render::measure_role(
                        crate::ui_canvas::FontRole::Countdown,
                        remaining,
                        font_scale,
                    );
                let x = (right - width - 8. * font_scale).max(left);
                self.label([x, y], body, color, font_scale);
                if !remaining.is_empty() {
                    let role = crate::ui_canvas::FontRole::Countdown;
                    let dy = crate::sidebar_render::measure_height(
                        crate::ui_canvas::FontRole::Body,
                        body,
                        font_scale,
                    ) - crate::sidebar_render::measure_height(role, remaining, font_scale);
                    paint_label(
                        role,
                        &mut self.draws,
                        self.clip,
                        [x + advance, y + dy.max(0.) * 0.5],
                        remaining,
                        color,
                        font_scale,
                    );
                }
                y -= 17. * font_scale;
            }
        }
    }
    fn label(&mut self, [x, y]: [f32; 2], value: &str, color: [u8; 3], scale: f32) {
        paint_label(
            crate::ui_canvas::FontRole::Body,
            &mut self.draws,
            self.clip,
            [x, y],
            value,
            color,
            scale,
        );
    }

    pub(in crate::window) fn producer_label(&mut self, entity: &Entity, [x, y]: [f32; 2]) {
        let Some(mark) = self.producer.as_mut() else {
            return;
        };
        if !entity.identity.controlled_by(LOCAL_HOUSE.0)
            || self.frame.observer != Some(LOCAL_HOUSE.0)
            || !disclosed(self.frame, entity)
            || self.hidden.contains(&entity.handle)
            || !engine_sim::EntityId::from_wire(entity.handle.0).is_some_and(|id| {
                mark.sim
                    .observe_entity_condition(LOCAL_HOUSE, id, mark.condition, &mut mark.budget)
                    .unwrap_or(false)
            })
        {
            return;
        }
        let role = crate::ui_canvas::FontRole::Body;
        let (label, scale, color) = (mark.label, mark.scale, mark.color);
        let w = measure_scaled_text(label, scale);
        let h = crate::sidebar_render::measure_height(role, label, scale);
        let [x0, y0, x1, y1] = self.clip;
        let origin = [(x - w * 0.5).round(), (y + 4. * scale).round()];
        for (padding, tint) in [
            (3. * scale, rgba(color)),
            (2. * scale, rgba(self.style.group_fill)),
        ] {
            let rect = [
                (origin[0] - padding).max(x0),
                (origin[1] - padding).max(y0),
                (origin[0] + w + padding).min(x1),
                (origin[1] + h + padding).min(y1),
            ];
            if rect[0] >= rect[2] || rect[1] >= rect[3] {
                return;
            }
            self.draws.push(SidebarDraw::Rect { rect, color: tint });
        }
        self.label(origin, label, color, scale);
    }

    pub(in crate::window) fn number(
        &mut self,
        camera: &Camera,
        entity: &Entity,
        anchor: [f32; 2],
        offset: Option<[i16; 2]>,
    ) {
        if !self.style.groups
            || !entity.identity.controlled_by(LOCAL_HOUSE.0)
            || !disclosed(self.frame, entity)
            || self.hidden.contains(&entity.handle)
        {
            return;
        }
        let Some(number) = self.groups.number(entity.handle) else {
            return;
        };
        let [dx, dy] = offset.unwrap_or([self.style.group_x, self.style.group_y]);
        // One world-pixel lattice for the board, cargo, rank and group.
        let [x, y] = camera.screen([
            anchor[0].round() + f32::from(dx),
            anchor[1].round() + f32::from(dy),
        ]);
        let z = camera.zoom;
        let digit = char::from(b'0' + number as u8);
        // TechnoClass::Draw_Pips and Drawing_GetTextDimensions use BitFont's
        // native cell with (2, -2) margins. Keep its footprint beside the
        // health board even if Font.Group resolves to a different face.
        let (w, h) = crate::sidebar::bitmap::with_glyph(digit, |glyph, _, unit| {
            (glyph.width as f32, 8. / unit)
        })
        .unwrap_or((5., 17.));
        let [x0, y0, x1, y1] = self.clip;
        let left = x - 3. * z;
        let top = y + 2. * z;
        let right = x + (w + 3.) * z;
        let bottom = y + (h - 2.) * z;
        if right <= x0 || bottom <= y0 || left >= x1 || top >= y1 {
            return;
        }
        let mut panel = |d: f32, color| {
            let rect = [
                (left + d).max(x0),
                (top + d).max(y0),
                (right - d).min(x1),
                (bottom - d).min(y1),
            ];
            if rect[2] <= rect[0] || rect[3] <= rect[1] {
                return None;
            }
            self.draws.push(SidebarDraw::Rect { rect, color });
            Some(rect)
        };
        let _ = panel(0., rgba(self.style.group_color));
        let Some(clip) = panel(z, rgba(self.style.group_fill)) else {
            return;
        };
        let text = digit.to_string();
        let role = crate::ui_canvas::FontRole::Group;
        let (origin, scale) =
            if let Some(scale) = crate::sidebar_render::native_bitmap_scale(role, digit) {
                ([x, y], scale * z)
            } else {
                // Fit before clipping so a partially visible unit never shifts the number.
                let width = crate::sidebar_render::measure_role(role, &text, 1.);
                let height = crate::sidebar_render::measure_height(role, &text, 1.);
                let scale = ((right - left - 2. * z) / width).min((bottom - top - 2. * z) / height);
                (
                    [
                        (left + right - width * scale) * 0.5,
                        (top + bottom - height * scale) * 0.5,
                    ],
                    scale,
                )
            };
        self.draws.push(SidebarDraw::ClippedText {
            role,
            origin,
            text,
            color: text_rgba(self.style.group_color),
            scale,
            clip: clip.map(f32::round),
        });
    }
}

#[test]
fn public_clock_reports_progress_without_early_completion() {
    assert_eq!(clock_text("A", 9000, 9000, false, true), "A 0%");
    assert_eq!(clock_text("A", 4500, 9000, true, true), "A || 50%");
    assert_eq!(clock_text("A", 1, 9000, false, true), "A 99%");
    assert_eq!(clock_text("A", 0, 9000, false, true), "A 100%");
    assert_eq!(clock_text("A", 8999, 9000, false, false), "A 10:00");
    assert_eq!(clock_text("A", 0, 9000, false, false), "A READY");
}

#[test]
fn funds_and_clocks_only_style_the_numeric_reading() {
    for (ticks, paused, percent, expected) in [
        (2355, false, false, ("Nuke 2 ", "02:37")),
        (2355, true, false, ("Nuke 2 || ", "02:37")),
        (0, false, false, ("Nuke 2 READY", "")),
        (0, false, true, ("Nuke 2 100%", "")),
    ] {
        let text = clock_text("Nuke 2", ticks, 9000, paused, percent);
        assert_eq!(
            clock_parts(&text, "Nuke 2", ticks, paused, percent),
            expected
        );
    }
}
