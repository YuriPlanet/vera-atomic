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
    amounts: VecDeque<indicators::Amount>,
    confirmed: Option<u64>,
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

    fn push(&mut self, style: &TacticalStyle, now: Instant, text: String) {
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
        // Build each index lazily, even when thousands of cues share a tick.
        let owned = |frame: &RenderFramePacket| {
            frame
                .entities
                .iter()
                .filter(|e| e.house == LOCAL_HOUSE.0 && disclosed(frame, e))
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
            hud.label([left + 3., top + row as f32 * 19.], message, [1.; 4], 1.5);
        }
        // Revalidate each redraw, even while the pointer is stationary.
        let tip = hovered
            .filter(|h| !hud.hidden.contains(h))
            .and_then(|h| {
                hud.frame
                    .entities
                    .iter()
                    .find(|e| e.handle == h && disclosed(hud.frame, e))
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
    [left, top, right, bottom]: [f32; 4],
) {
    let scale = f32::from(style.tip_scale) / 100.;
    let width = (measure_scaled_text(name, scale) + 10.).min(right - left);
    let height = (10. + scale * 8.).min(bottom - top);
    if width < 10. || height < 16. {
        return;
    }
    let x = (cursor[0] + f32::from(style.tip_x))
        .min(right - width)
        .max(left);
    let y = if cursor[1] + f32::from(style.tip_y) + height <= bottom {
        cursor[1] + f32::from(style.tip_y)
    } else {
        (cursor[1] - height - 4.).max(top)
    };
    draws.push(SidebarDraw::Rect {
        rect: [x, y, x + width, y + height],
        color: rgba(style.tip_border),
    });
    draws.push(SidebarDraw::Rect {
        rect: [x + 1., y + 1., x + width - 1., y + height - 1.],
        color: rgba(style.tip_fill),
    });
    paint_label(
        draws,
        [left, top, right, bottom],
        [x + 5., y + 4.],
        name,
        rgba(style.tip_text),
        scale,
    );
}

fn paint_label(
    draws: &mut Vec<SidebarDraw>,
    clip: [f32; 4],
    [x, y]: [f32; 2],
    value: &str,
    color: [f32; 4],
    scale: f32,
) {
    for (delta, tint) in [(1., [0., 0., 0., 1.]), (0., color)] {
        draws.push(SidebarDraw::ClippedText {
            origin: [x.round() + delta, y.round() + delta],
            text: value.to_owned(),
            color: tint,
            scale,
            clip,
        });
    }
}

pub(in crate::window) struct Hud<'a> {
    pub style: &'a TacticalStyle,
    pub frame: &'a RenderFramePacket,
    pub groups: &'a ControlGroups,
    pub hidden: &'a BTreeSet<Handle>,
    pub clip: [f32; 4],
    pub draws: Vec<SidebarDraw>,
}

impl Hud<'_> {
    pub(in crate::window) fn append_clocks(
        &mut self,
        sim: &engine_sim::Sim,
        config: &crate::visuals::VisualConfig,
    ) {
        let [left, top, right, bottom] = self.clip;
        let mut y = bottom - 20.;
        for (&binding, label) in &self.style.public_clocks {
            for owner in 0..32 {
                let Some((frames, paused)) = sim.public_timer(
                    engine_schema::UiBindingId(binding),
                    engine_sim::HouseId(owner),
                ) else {
                    continue;
                };
                if y < top {
                    return;
                }
                let color = config.representative_color(owner).unwrap_or([255; 3]);
                let seconds = frames.div_ceil(15);
                let text = if frames == 0 && !paused {
                    format!("{label} READY")
                } else {
                    format!(
                        "{label} {}{:02}:{:02}",
                        if paused { "|| " } else { "" },
                        seconds / 60,
                        seconds % 60
                    )
                };
                let x = (right - measure_scaled_text(&text, 1.) - 8.).max(left);
                self.label(
                    [x, y],
                    &text,
                    [
                        f32::from(color[0]) / 255.,
                        f32::from(color[1]) / 255.,
                        f32::from(color[2]) / 255.,
                        1.,
                    ],
                    1.,
                );
                y -= 17.;
            }
        }
    }
    fn label(&mut self, [x, y]: [f32; 2], value: &str, color: [f32; 4], scale: f32) {
        paint_label(&mut self.draws, self.clip, [x, y], value, color, scale);
    }

    pub(in crate::window) fn number(
        &mut self,
        camera: &Camera,
        entity: &Entity,
        anchor: [f32; 2],
        offset: Option<[i16; 2]>,
    ) {
        if !self.style.groups
            || entity.house != LOCAL_HOUSE.0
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
        // Use the native cell, not the HUD's normalized eight-pixel line.
        // Its advance includes a trailing column. The opaque frame has
        // two-pixel text insets and one extra column on the left.
        let digit = char::from(b'0' + number as u8);
        let (w, h, scale) = crate::sidebar::bitmap::with_glyph(digit, |glyph, _, unit| {
            (glyph.width as f32, 8. / unit, 1. / unit)
        })
        .unwrap_or((6., 8., 1.));
        let pad = if h >= 12. { 2. } else { -2. };
        let color = rgba(self.style.group_color);
        let [x0, y0, x1, y1] = self.clip;
        let left = x - 3. * z;
        let top = y + pad * z;
        let right = x + (w + 3.) * z;
        let bottom = y + (h - pad) * z;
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
            if rect[2] > rect[0] && rect[3] > rect[1] {
                self.draws.push(SidebarDraw::Rect { rect, color });
            }
        };
        panel(0., color);
        panel(z, rgba(self.style.group_fill));
        self.draws.push(SidebarDraw::ClippedText {
            origin: [x, y],
            text: digit.to_string(),
            color,
            scale: scale * z,
            clip: self.clip,
        });
    }
}
