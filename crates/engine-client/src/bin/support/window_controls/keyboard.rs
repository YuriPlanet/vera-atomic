// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::groups::{GroupAction, group_action, group_matches_selection};
use super::*;
use crate::window_input::queue_cancel;
use std::time::{Duration, Instant};

impl super::super::App {
    fn finish_patrol(&mut self, append: bool) {
        if let Some(points) = self.patrol.take()
            && !self.selected.is_empty()
            && points.len() >= 2
        {
            self.orders.push_back(PendingInput::Map(Order::Patrol {
                entities: self.selected.iter().copied().collect(),
                points,
                append,
            }));
        }
    }

    fn tactical_selected(&mut self, role: engine_client::sidebar::TacticalAbility) {
        let entities = self.owned_selected(false);
        if let Some(sidebar) = &mut self.sidebar {
            for entity in entities {
                if let Some(command) = sidebar.tactical_ability(&self.session.host, entity, role) {
                    self.orders.push_back(PendingInput::Ability(command));
                }
            }
        }
    }

    pub(crate) fn key(&mut self, code: WindowKey) {
        if let WindowKey::Group(group) = code {
            let sim = self.session.host.sim();
            let rules = self.session.host.rules();
            let now = Instant::now();
            let same_selection =
                group_matches_selection(&mut self.groups.groups[group], &self.selected, |handle| {
                    EntityId::from_wire(handle.0).is_some_and(|id| {
                        sim.owner(id) == Some(LOCAL_HOUSE) && sim.position(id).is_some()
                    })
                });
            let repeat = self.last_group.is_some_and(|(last, at)| {
                last == group && now.duration_since(at) < Duration::from_millis(800)
            }) && same_selection;
            let Some(action) = group_action(self.control, self.shift, self.alt, repeat) else {
                return;
            };
            if action == GroupAction::Recall {
                self.last_group = Some((group, now));
            }
            if action != GroupAction::Assign {
                self.tactical_mode = None;
            }
            self.groups.apply(
                group,
                action,
                &mut self.selected,
                |handle| {
                    EntityId::from_wire(handle.0).is_some_and(|id| {
                        sim.owner(id) == Some(LOCAL_HOUSE) && sim.position(id).is_some()
                    })
                },
                |handle| {
                    EntityId::from_wire(handle.0)
                        .and_then(|id| sim.template(id))
                        .and_then(|id| rules.templates().get(id.0 as usize))
                        .is_some_and(|def| def.locomotor.is_some())
                },
            );
            if action == GroupAction::Center
                && let Some(camera) = &mut self.camera
            {
                let (sum, count) = self
                    .frame
                    .entities
                    .iter()
                    .filter(|entity| self.selected.contains(&entity.handle))
                    .fold(([0.0, 0.0], 0_u32), |(sum, n), entity| {
                        let p = engine_client::project_entity(entity);
                        ([sum[0] + p[0], sum[1] + p[1]], n + 1)
                    });
                if count != 0 {
                    camera.center = [sum[0] / count as f32, sum[1] / count as f32];
                }
            }
            return;
        }
        if !command_key_allowed(code, self.control, self.shift, self.alt) {
            return;
        }
        match code {
            WindowKey::Action(Action::Guard) => {
                let entities = self.movable_selected();
                if let Some(command) = guard_here(entities) {
                    self.orders.push_back(PendingInput::Ability(command));
                }
            }
            WindowKey::Action(Action::Deploy) => {
                self.tactical_selected(engine_client::sidebar::TacticalAbility::Deploy)
            }
            WindowKey::Action(Action::Repair) | WindowKey::Action(Action::Sell) => {
                let role = if code == WindowKey::Action(Action::Repair) {
                    engine_client::sidebar::TacticalAbility::Repair
                } else {
                    engine_client::sidebar::TacticalAbility::Sell
                };
                if self.sidebar.as_ref().is_some_and(|sidebar| {
                    !sidebar.cast_active()
                        && sidebar.preview.is_none()
                        && sidebar.has_tactical_ability(role)
                }) {
                    self.tactical_mode = (self.tactical_mode != Some(role)).then_some(role);
                }
            }
            WindowKey::Action(Action::Structure)
            | WindowKey::Action(Action::Defense)
            | WindowKey::Action(Action::Infantry)
            | WindowKey::Action(Action::Unit) => {
                use engine_client::sidebar::TacticalTab;
                let tab = match code {
                    WindowKey::Action(Action::Structure) => TacticalTab::Structure,
                    WindowKey::Action(Action::Defense) => TacticalTab::Defense,
                    WindowKey::Action(Action::Infantry) => TacticalTab::Infantry,
                    _ => TacticalTab::Unit,
                };
                if let Some(sidebar) = &mut self.sidebar
                    && !sidebar.cast_active()
                    && sidebar.preview.is_none()
                {
                    sidebar.select_tactical_tab(tab);
                }
            }
            WindowKey::Action(Action::Stop) => {
                let entities = self.owned_selected(false);
                if !entities.is_empty() {
                    self.orders.push_back(PendingInput::Ability(Command::Stop {
                        house: LOCAL_HOUSE,
                        entities,
                    }));
                }
                self.target_mode = None;
                self.patrol = None;
            }
            WindowKey::Action(Action::Route) => {
                self.target_mode = None;
                if self.patrol.is_some() {
                    self.finish_patrol(false);
                } else {
                    self.patrol = Some(Vec::new());
                }
            }
            WindowKey::Escape => {
                self.patrol = None;
                self.target_mode = None;
                self.tactical_mode = None;
                self.world_pressed = None;
                self.sidebar_pressed = None;
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.preview = None;
                    sidebar.clear_feedback();
                    if let Some(request) = sidebar.cancel_pending_cast() {
                        self.orders.retain(|input| {
                            !matches!(input, PendingInput::Ability(command) if *command == request)
                        });
                    }
                    if let Some(cancel) = sidebar.cancel_cast() {
                        queue_cancel(&mut self.orders, cancel);
                    }
                }
            }
            WindowKey::Enter => {
                self.finish_patrol(self.shift);
            }
            WindowKey::Up | WindowKey::Down | WindowKey::Left | WindowKey::Right => {
                if let Some(camera) = &mut self.camera {
                    let d = 80.0 / camera.zoom;
                    match code {
                        WindowKey::Up => camera.center[1] -= d,
                        WindowKey::Down => camera.center[1] += d,
                        WindowKey::Left => camera.center[0] -= d,
                        _ => camera.center[0] += d,
                    }
                }
            }
            _ => {}
        }
    }
}
