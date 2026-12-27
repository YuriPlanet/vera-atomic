// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! In-match frontmost dialogs. Only controls from the last successful present can capture a click.
use super::{
    App,
    controls::{Action, Trigger},
    hud::dialog::{accent, caption, highlight, panel},
    outcome, overlay,
    sidebar::LOCAL_HOUSE,
};
use crate::{
    sidebar::SidebarDraw,
    ui_canvas::{
        DialogTheme,
        assets::CanvasAssets,
        budget::HudBudget,
        layout::{Rect, contains},
    },
};
use engine_sim::HouseId;
use winit::{
    event::{ElementState, MouseButton},
    event_loop::ActiveEventLoop,
    keyboard::KeyCode,
};

const PAGE: usize = 8;

#[derive(Debug, PartialEq)]
pub(super) struct Participant {
    pub house: u32,
    slot: usize,
    name: Option<String>,
}

impl Participant {
    fn relationship(&self, sim: &engine_sim::Sim) -> (&'static str, [f32; 4]) {
        relation(
            self.house,
            sim.houses_are_allied(LOCAL_HOUSE, HouseId(self.house)),
        )
    }

    fn display_name(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| format!("玩家 {}", self.slot + 1))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Button {
    Close,
    Leave,
    Resume,
    KeepDisplay(bool),
    Next,
    Previous,
    Bind(usize),
    Editor(KeyCode),
}

#[derive(Default)]
pub(super) struct Popups {
    pub roster: Vec<Participant>,
    first: usize,
    pub result: outcome::ResultDisplay,
    pub presented: Vec<(Rect, Button)>,
    held: Option<Button>,
}

impl Popups {
    /// The launch adapter has already removed empty slots and packed players in House order.
    pub fn roster(
        houses: usize,
        neutral: Option<u32>,
        slots: Option<Vec<usize>>,
        local: Option<String>,
    ) -> Self {
        let mut roster = if let Some(slots) = slots {
            slots
                .into_iter()
                .take(houses)
                .enumerate()
                .filter(|(i, _)| Some(*i as u32) != neutral)
                .map(|(i, slot)| Participant {
                    house: i as u32,
                    slot,
                    name: None,
                })
                .collect::<Vec<_>>()
        } else {
            (0..houses)
                .filter(|&i| Some(i as u32) != neutral)
                .map(|slot| Participant {
                    house: slot as u32,
                    slot,
                    name: None,
                })
                .collect()
        };
        if let Some(i) = roster.iter().position(|row| row.house == LOCAL_HOUSE.0) {
            roster[i].name = local;
            roster[..=i].rotate_right(1);
        }
        Self {
            roster,
            ..Default::default()
        }
    }
    pub fn invalidate(&mut self) {
        self.held = None;
        self.presented.clear();
    }
    fn hit(&self, point: [f32; 2]) -> Option<Button> {
        self.presented
            .iter()
            .rev()
            .find_map(|(rect, b)| contains(*rect, point).then_some(*b))
    }
    fn click(&mut self, point: [f32; 2], state: ElementState) -> Option<Button> {
        let button = self.hit(point);
        if state == ElementState::Pressed {
            self.held = button;
            None
        } else {
            self.held.take().filter(|b| Some(*b) == button)
        }
    }
    pub fn scroll(&mut self, rows: isize) {
        self.first = self
            .first
            .saturating_add_signed(rows)
            .min(self.roster.len().saturating_sub(PAGE));
        self.invalidate();
    }
}

#[derive(Default)]
pub(super) struct PopupDraws {
    pub draws: Vec<SidebarDraw>,
    pub buttons: Vec<(Rect, Button)>,
}

struct Dialog<'a> {
    out: PopupDraws,
    assets: &'a mut CanvasAssets,
    theme: Option<&'a DialogTheme>,
    clip: Rect,
    scale: f32,
    font: f32,
    budget: HudBudget,
    cursor: [f32; 2],
    held: Option<Button>,
}
const TEXT: [f32; 4] = [0.98, 0.97, 0.89, 1.];

impl Dialog<'_> {
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let [l, t, _, _] = self.clip;
        [
            l + x * self.scale,
            t + y * self.scale,
            l + (x + w) * self.scale,
            t + (y + h) * self.scale,
        ]
        .map(f32::round)
    }
    fn label(&mut self, rect: Rect, text: &str, scale: f32, color: [f32; 4]) {
        caption(
            &mut self.out.draws,
            rect,
            self.clip,
            text,
            self.font * scale,
            color,
            &mut self.budget,
        )
    }
    fn fill(&mut self, rect: Rect, color: [f32; 4]) {
        self.out.draws.push(SidebarDraw::Rect { rect, color });
    }
    fn button(&mut self, rect: Rect, action: Button, text: &str) {
        let hot = contains(rect, self.cursor);
        let frame = if !hot {
            0
        } else if self.held == Some(action) {
            1
        } else {
            2
        };
        if let Some(image) = self.theme.and_then(|t| t.button.as_ref()) {
            self.out.draws.extend(self.assets.draw_budgeted(
                image,
                Some(frame),
                rect,
                self.clip,
                self.scale,
                &mut self.budget,
            ));
        } else {
            self.fill(rect, accent(self.theme));
        }
        self.label(
            rect,
            text,
            1.4,
            if hot { highlight(self.theme) } else { TEXT },
        );
        self.out.buttons.push((rect, action));
    }
    fn title(&mut self, text: &str) {
        self.label(
            self.rect(55., 25., 540., 41.),
            text,
            1.8,
            highlight(self.theme),
        )
    }
    fn key_editor(&mut self, lines: &[String], start: usize) {
        self.title("键盘与鼠标");
        self.fill(self.rect(54., 70., 542., 307.), [0.02, 0.035, 0.05, 0.84]);
        for (i, line) in lines.iter().take(3).enumerate() {
            self.label(
                self.rect(59., 72. + i as f32 * 23., 532., 23.),
                line,
                1.18,
                if i == 2 { highlight(self.theme) } else { TEXT },
            );
        }
        for (i, line) in lines.iter().skip(3).take(7).enumerate() {
            let rect = self.rect(60., 147. + i as f32 * 32., 530., 31.);
            let selected = line.starts_with('>');
            if selected || contains(rect, self.cursor) {
                let [r, g, b, a] = accent(self.theme);
                self.fill(rect, [r, g, b, if selected { a * 0.62 } else { a * 0.35 }]);
            }
            self.label(
                rect,
                line.trim_start_matches('>').trim_start(),
                1.4,
                if selected {
                    highlight(self.theme)
                } else {
                    TEXT
                },
            );
            self.out.buttons.push((rect, Button::Bind(start + i)));
        }
        for (i, (key, text)) in [
            (KeyCode::PageUp, "上页"),
            (KeyCode::PageDown, "下页"),
            (KeyCode::Backspace, "恢复默认"),
            (KeyCode::Escape, "取消"),
            (KeyCode::Enter, "保存"),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                self.rect(55. + 109. * i as f32, 388., 102., 35.),
                Button::Editor(key),
                text,
            );
        }
    }
}

fn relation(house: u32, allied: Option<bool>) -> (&'static str, [f32; 4]) {
    if house == LOCAL_HOUSE.0 {
        ("本方", TEXT)
    } else if allied == Some(true) {
        ("盟友", [0.56, 1., 0.71, 1.])
    } else if allied == Some(false) {
        ("对手", [1., 0.66, 0.58, 1.])
    } else {
        ("未知", TEXT)
    }
}

impl App {
    pub(super) fn dismiss_popups(&mut self) {
        self.popups.invalidate();
        self.finish_display_trial(false);
        self.controls.confirm_exit = false;
        self.controls.diplomacy = false;
        self.hotkeys.cancel_edit();
        self.canvas.close_modals();
        self.overlay.close();
        self.apply_audio_levels();
        self.clear_pointer_capture();
        self.next_tick = std::time::Instant::now() + self.tick_period;
    }

    pub(super) fn popup_pointer(
        &mut self,
        button: MouseButton,
        state: ElementState,
        event_loop: &ActiveEventLoop,
    ) -> bool {
        let editing = self.hotkeys.editing();
        if !(editing
            || self.controls.confirm_exit
            || self.controls.diplomacy
            || self.display.confirming())
        {
            return false;
        }
        if !self.focused || !self.cursor_inside {
            self.popups.held = None;
            return true;
        }
        let source = Trigger::Button(button);
        if editing
            && state == ElementState::Pressed
            && (self.hotkeys.capturing()
                || button != MouseButton::Left
                || self.popups.hit(self.cursor).is_none())
        {
            self.hotkeys.edit_input(source, self.mods());
            self.popups.invalidate();
            return true;
        }
        if self.controls.diplomacy
            && self.action_for(source) == Some(Action::Diplomacy)
            && state == ElementState::Pressed
        {
            self.toggle_diplomacy();
            return true;
        }
        if button != MouseButton::Left {
            return true;
        }
        let Some(action) = self.popups.click(self.cursor, state) else {
            return true;
        };
        self.popups.invalidate();
        match action {
            Button::KeepDisplay(keep) => self.finish_display_trial(keep),
            Button::Close if self.controls.diplomacy => self.toggle_diplomacy(),
            Button::Leave if self.controls.confirm_exit => {
                self.overlay_action(overlay::Action::Exit, event_loop)
            }
            Button::Resume if self.controls.confirm_exit => self.dismiss_popups(),
            Button::Next if self.controls.diplomacy => self.popups.scroll(PAGE as isize),
            Button::Previous if self.controls.diplomacy => self.popups.scroll(-(PAGE as isize)),
            Button::Bind(index) if editing => self.hotkeys.capture_index(index),
            Button::Editor(key) if editing => {
                self.hotkeys
                    .edit_input(Trigger::Code(key), Default::default());
            }
            _ => {}
        }
        true
    }

    pub(super) fn popup_draws(&mut self) -> PopupDraws {
        let mut out = PopupDraws::default();
        let (Some(camera), Some(layout)) = (self.camera, self.canvas.layout.as_ref()) else {
            return out;
        };
        let config = &self.canvas.config;
        let scale = layout.scale;
        let font = config.display.font_scale(scale);
        if let Some(value) = self.popups.result.visible(self.ticks, self.result_delay()) {
            out.draws = outcome::result_draws(
                value,
                config.match_end.as_ref(),
                &mut self.canvas.assets,
                layout.tactical,
                scale,
                font,
            );
            return out;
        }
        if self.popups.result.finished() {
            return out;
        }
        let lines = self
            .hotkeys
            .instructions(self.sidebar.as_ref().map(|s| s.model()), &config.nodes);
        let confirmation = self.display.seconds_left(std::time::Instant::now());
        if confirmation.is_none()
            && lines.is_none()
            && !self.controls.confirm_exit
            && !self.controls.diplomacy
        {
            return out;
        }
        let host = &self.session.host;
        let theme = host
            .houses()
            .get(LOCAL_HOUSE.0 as usize)
            .and_then(|house| config.layout_for_side(house.side))
            .map(|layout| &layout.dialog);
        let scale = scale.min(camera.size[0] / 650.).min(camera.size[1] / 470.);
        let [w, h] = camera.size;
        let clip = [
            w * 0.5 - 325. * scale,
            h * 0.5 - 235. * scale,
            w * 0.5 + 325. * scale,
            h * 0.5 + 235. * scale,
        ]
        .map(f32::round);
        let mut budget = HudBudget::default();
        out.draws.push(SidebarDraw::Rect {
            rect: clip,
            color: [0.035, 0.05, 0.065, 1.],
        });
        panel(
            &mut out.draws,
            clip,
            theme,
            &mut self.canvas.assets,
            scale,
            &mut budget,
        );
        let mut dialog = Dialog {
            out,
            assets: &mut self.canvas.assets,
            theme,
            clip,
            scale,
            font,
            budget,
            cursor: self.cursor,
            held: self.popups.held,
        };
        if let Some(seconds) = confirmation {
            dialog.title("显示设置");
            dialog.label(
                dialog.rect(55., 115., 540., 56.),
                &format!("保留当前显示设置吗？  {} × {}", w as u32, h as u32),
                1.55,
                TEXT,
            );
            dialog.label(
                dialog.rect(55., 189., 540., 42.),
                &format!("{seconds} 秒后自动恢复"),
                1.45,
                highlight(theme),
            );
            dialog.button(
                dialog.rect(79., 311., 225., 43.),
                Button::KeepDisplay(true),
                "保留",
            );
            dialog.button(
                dialog.rect(346., 311., 225., 43.),
                Button::KeepDisplay(false),
                "恢复",
            );
        } else if let Some(lines) = lines {
            dialog.key_editor(&lines, self.hotkeys.page_start());
        } else if self.controls.confirm_exit {
            dialog.title("放弃对局");
            dialog.label(
                dialog.rect(55., 147., 540., 80.),
                "确定要放弃当前对局吗？",
                1.6,
                TEXT,
            );
            dialog.button(dialog.rect(79., 311., 225., 43.), Button::Leave, "放弃对局");
            dialog.button(
                dialog.rect(346., 311., 225., 43.),
                Button::Resume,
                "继续游戏",
            );
        } else {
            dialog.title("外交");
            dialog.fill(dialog.rect(54., 71., 542., 308.), [0.02, 0.035, 0.05, 0.84]);
            for (x, w, label) in [
                (66., 72., "阵营"),
                (159., 235., "玩家"),
                (414., 157., "同盟关系"),
            ] {
                dialog.label(dialog.rect(x, 74., w, 27.), label, 1.32, highlight(theme));
            }
            for (i, row) in self
                .popups
                .roster
                .iter()
                .skip(self.popups.first)
                .take(PAGE)
                .enumerate()
            {
                let y = 106. + i as f32 * 33.;
                if i % 2 == 0 {
                    dialog.fill(dialog.rect(59., y, 532., 32.), [0.3, 0.35, 0.4, 0.22]);
                }
                if let Some(house) = host.houses().get(row.house as usize)
                    && let Some(flag) = config.flags.get(&house.side)
                {
                    let area = dialog.rect(80., y + 3., 44., 26.);
                    dialog.out.draws.extend(dialog.assets.draw_budgeted(
                        flag,
                        None,
                        area,
                        clip,
                        scale,
                        &mut dialog.budget,
                    ));
                }
                if let Some(rgb) = self
                    .visuals
                    .config()
                    .and_then(|c| c.representative_color(row.house))
                {
                    let [r, g, b] = rgb.map(|v| v as f32 / 255.);
                    dialog.fill(dialog.rect(147., y + 8., 16., 16.), [r, g, b, 1.]);
                }
                dialog.label(
                    dialog.rect(172., y, 227., 31.),
                    &row.display_name(),
                    1.32,
                    TEXT,
                );
                let (relation, color) = row.relationship(host.sim());
                dialog.label(
                    dialog.rect(414., y, 157., 31.),
                    relation,
                    1.32,
                    if row.house == LOCAL_HOUSE.0 {
                        highlight(theme)
                    } else {
                        color
                    },
                );
            }
            if self.popups.first > 0 {
                dialog.button(dialog.rect(55., 388., 104., 35.), Button::Previous, "上页");
            }
            if self.popups.first + PAGE < self.popups.roster.len() {
                dialog.button(dialog.rect(165., 388., 104., 35.), Button::Next, "下页");
            }
            dialog.button(
                dialog.rect(426., 388., 170., 35.),
                Button::Close,
                "返回游戏",
            );
        }
        dialog.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roster_preserves_public_slots_while_omitting_empty_and_neutral() {
        let room = Popups::roster(4, Some(3), Some(vec![0, 4, 7]), Some("指挥官".into()));
        assert_eq!(
            room.roster
                .iter()
                .map(Participant::display_name)
                .collect::<Vec<_>>(),
            ["指挥官", "玩家 5", "玩家 8"]
        );
        assert_eq!(room.roster[2].house, 2);
        let local = Popups::roster(4, Some(1), None, None);
        assert_eq!(
            local.roster.iter().map(|r| r.house).collect::<Vec<_>>(),
            [0, 2, 3]
        );
        assert_eq!(relation(0, Some(true)).0, "本方");
        assert_eq!(relation(1, Some(true)).0, "盟友");
        assert_eq!(relation(1, Some(false)).0, "对手");
    }
    #[test]
    fn diplomacy_reads_trusted_changes_live_and_respects_locked_alliances() {
        use engine_sim::{Command, Sim};
        let menu = Popups::roster(3, Some(2), Some(vec![0, 7, 12]), None);
        assert_eq!(menu.roster.len(), 2);
        let other = &menu.roster[1];
        assert_eq!(other.display_name(), "玩家 8");
        for allowed in [true, false] {
            let ini = format!(
                "[Counter:Unlocked]\nScope=Global\nMin=0\nMax=1\nInitial={}\n[Diplomacy]\nChangeCondition=Allowed\nMinimumAlliances=2\n[Condition:Allowed]\nOp=Cond_ValueGT(Counter(Global,Unlocked),0)\n",
                u8::from(allowed)
            );
            let mut sim = Sim::try_new(
                engine_schema::compile_ini("diplomacy", &ini).unwrap().rules,
                3,
            )
            .unwrap();
            assert_eq!(other.relationship(&sim).0, "对手");
            assert_eq!(sim.can_change_alliance(HouseId(1), 0), allowed);
            sim.step(&[Command::SetAlliance {
                house: HouseId(1),
                alliance: 0,
            }])
            .unwrap();
            assert_eq!(
                other.relationship(&sim).0,
                if allowed { "盟友" } else { "对手" }
            );
            sim.step(&[Command::SetAlliance {
                house: HouseId(1),
                alliance: 1,
            }])
            .unwrap();
            assert_eq!(other.relationship(&sim).0, "对手");
        }
    }

    #[test]
    fn diplomacy_bounds_32_rows_and_discards_stale_buttons() {
        let mut p = Popups::roster(32, None, None, None);
        p.presented.push(([20., 10., 50., 40.], Button::Close));
        assert_eq!(p.click([22., 12.], ElementState::Pressed), None);
        assert_eq!(p.click([60., 12.], ElementState::Released), None);
        p.click([22., 12.], ElementState::Pressed);
        p.scroll(100);
        assert_eq!(p.first, 24);
        assert_eq!(p.click([22., 12.], ElementState::Released), None);
        p.scroll(-100);
        assert_eq!(p.first, 0);
    }
}
