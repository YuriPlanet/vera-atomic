// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::groups::{GroupAction, group_action, group_button_action, group_matches_selection};
use super::*;
use std::time::{Duration, Instant};

fn valid_group_member(sim: &engine_sim::Sim, handle: Handle) -> bool {
    EntityId::from_wire(handle.0).is_some_and(|id| {
        let mut work = crate::window::sidebar::MAX_TACTICAL_CONDITION_WORK;
        sim.owner(id) == Some(LOCAL_HOUSE)
            && sim.position(id).is_some()
            && sim
                .visibility_access(LOCAL_HOUSE, id, &mut work)
                .is_ok_and(|a| a.controllable)
    })
}

fn home_focus_point(
    entities: &[engine_render_proto::Entity],
    hidden: &BTreeSet<Handle>,
    sim: &engine_sim::Sim,
    rules: &engine_schema::Rules,
) -> Option<[f32; 2]> {
    entities
        .iter()
        .filter(|e| {
            e.identity.controlled_by(LOCAL_HOUSE.0)
                && !e.blueprint_pending
                && !hidden.contains(&e.handle)
        })
        .filter(|e| {
            EntityId::from_wire(e.handle.0)
                .and_then(|id| sim.template(id))
                .and_then(|id| rules.templates().get(id.0 as usize))
                .is_some_and(|def| def.locomotor.is_none())
        })
        .min_by_key(|e| e.handle)
        .map(crate::project_entity)
}

impl super::super::App {
    pub(in crate::window) fn retain_controlled_selection(&mut self) {
        let owned: BTreeSet<_> = self
            .frame
            .entities
            .iter()
            .filter(|entity| entity.identity.controlled_by(LOCAL_HOUSE.0))
            .map(|entity| entity.handle)
            .collect();
        self.selected.retain(|handle| owned.contains(handle));
        self.refresh_formation_selection();
        if !self.formation_locks.is_empty() {
            self.formation_locks.retain(&owned);
        }
    }

    fn on_tactical_screen(&self, camera: &Camera, entity: &engine_render_proto::Entity) -> bool {
        let p = camera.screen(crate::project_entity(entity));
        self.hud_layout()
            .is_some_and(|layout| crate::ui_canvas::layout::contains(layout.tactical, p))
    }

    pub(crate) fn center_tactical(&mut self, point: [f32; 2]) {
        let Some(tactical) = self.hud_layout().map(|layout| layout.tactical) else {
            return;
        };
        if let Some(camera) = &mut self.camera {
            camera.center = crate::window::display::center_on_tactical(camera, tactical, point);
        }
    }

    fn navigate_units(&mut self, action: Action) {
        let host = &self.session.host;
        let cfg = self.visuals.config();
        let units = self
            .frame
            .entities
            .iter()
            .filter(|e| {
                e.identity.controlled_by(LOCAL_HOUSE.0)
                    && !e.blueprint_pending
                    && e.health.is_some()
                    && !self.visuals.hidden_entities().contains(&e.handle)
                    && host.rules().templates()[e.template_id as usize]
                        .locomotor
                        .is_some()
                    && valid_group_member(host.sim(), e.handle)
            })
            .collect::<Vec<_>>();
        if units.is_empty() {
            return;
        }
        let focus = self.selected.first().copied();
        if matches!(action, Action::NextUnit | Action::PreviousUnit) {
            let n = units.len();
            let next = action == Action::NextUnit;
            let i = units.iter().position(|e| Some(e.handle) == focus).map_or(
                if next { 0 } else { n - 1 },
                |i| {
                    if next { (i + 1) % n } else { (i + n - 1) % n }
                },
            );
            let e = units[i];
            let point = crate::project_entity(e);
            self.selected = BTreeSet::from([e.handle]);
            self.center_tactical(point);
        } else {
            let candidates = units
                .into_iter()
                .filter_map(|e| {
                    let level = match action {
                        Action::Combat => host.rules().templates()[e.template_id as usize]
                            .abilities
                            .iter()
                            .any(|id| host.rules().abilities[id.0 as usize].search_area.is_some())
                            .then_some(0)?,
                        Action::Health => {
                            let hp = e.health?;
                            let bar = cfg.and_then(|c| c.insignia.health.get(&e.template_id));
                            crate::visuals::HealthBar::category(bar, hp.current, hp.maximum)
                        }
                        Action::Rank => {
                            let id = EntityId::from_wire(e.handle.0)?;
                            let badges = &cfg?.insignia.badges;
                            badges
                                .iter()
                                .filter_map(|b| {
                                    let rank = b.rank?;
                                    host.sim()
                                        .has_tag(engine_sim::ScopeTarget::Entity(id), b.tag)
                                        .then_some(usize::from(rank))
                                })
                                .max()
                                .unwrap_or(0)
                        }
                        _ => return None,
                    };
                    let visible = self
                        .display_camera
                        .as_ref()
                        .is_some_and(|camera| self.on_tactical_screen(camera, e));
                    Some((e.handle, (level, visible)))
                })
                .collect();
            self.controls
                .navigation
                .apply(action, &mut self.selected, candidates, self.shift);
        }
        self.queue_selection_voice()
    }
    fn finish_patrol(&mut self, append: bool) {
        if let Some(points) = self.patrol.take()
            && !self.selected.is_empty()
            && points.len() >= 2
        {
            let ground = points
                .iter()
                .all(|&(x, y)| self.terrain_index.is_walkable_cell(x, y));
            let capability = if ground {
                crate::session::input::InputCapability::Movable
            } else {
                crate::session::input::InputCapability::AirMovable
            };
            let entities: Vec<_> = self
                .selected_capability(capability)
                .into_iter()
                .map(|entity| engine_render_proto::Handle(entity.to_wire()))
                .collect();
            if entities.is_empty() {
                return;
            }
            self.orders.push_back(PendingInput::Map(Order::Patrol {
                entities,
                points,
                append,
            }));
        }
    }

    fn tactical_selected(&mut self, role: crate::sidebar::TacticalAbility) {
        let mut entities = self.owned_selected(false);
        if role == crate::sidebar::TacticalAbility::Deploy {
            self.selection_view().filter_deploy(&mut entities);
        }
        for entity in entities {
            let command = self
                .sidebar
                .as_mut()
                .and_then(|sidebar| sidebar.tactical_ability(&self.session.host, entity, role));
            if let Some(command) = command {
                self.queue_interactive_command(command);
            }
        }
    }

    fn apply_group_action(&mut self, group: usize, action: GroupAction, button: bool) {
        let previous_selection = self.selected.clone();
        let sim = self.session.host.sim();
        let rules = self.session.host.rules();
        if !matches!(action, GroupAction::Assign | GroupAction::Clear) {
            self.tactical_mode = None;
        }
        if !(button && action == GroupAction::Center) {
            self.groups.apply(
                group,
                action,
                &mut self.selected,
                |handle| valid_group_member(sim, handle),
                |handle| {
                    EntityId::from_wire(handle.0)
                        .and_then(|id| sim.template(id))
                        .and_then(|id| rules.templates().get(id.0 as usize))
                        .is_some_and(|def| def.locomotor.is_some())
                },
            );
        }
        if self.selected != previous_selection && !self.selected.is_empty() {
            self.queue_selection_voice();
        }
        if matches!(
            action,
            GroupAction::Recall | GroupAction::Add | GroupAction::Center
        ) {
            self.controls.tactical.confirm(self.frame.frame);
        }
        if action == GroupAction::Center {
            let (sum, count) = self
                .frame
                .entities
                .iter()
                .filter(|entity| {
                    if button {
                        self.groups.groups[group].contains(&entity.handle)
                    } else {
                        self.selected.contains(&entity.handle)
                    }
                })
                .fold(([0.0, 0.0], 0_u32), |(sum, n), entity| {
                    let p = crate::project_entity(entity);
                    ([sum[0] + p[0], sum[1] + p[1]], n + 1)
                });
            if count != 0 {
                self.center_tactical([sum[0] / count as f32, sum[1] / count as f32]);
            }
        }
    }

    pub(crate) fn group_button(&mut self, group: usize, right: bool) {
        let sim = self.session.host.sim();
        let Some(members) = self.groups.groups.get_mut(group) else {
            return;
        };
        let action = group_button_action(
            members,
            &self.selected,
            |handle| valid_group_member(sim, handle),
            right,
        );
        self.apply_group_action(group, action, true);
    }

    pub(super) fn group_key(&mut self, group: usize, requested: Option<GroupAction>) {
        let sim = self.session.host.sim();
        let now = Instant::now();
        let same_selection =
            group_matches_selection(&mut self.groups.groups[group], &self.selected, |handle| {
                valid_group_member(sim, handle)
            });
        let repeat = self.last_group.is_some_and(|(last, at)| {
            last == group && now.duration_since(at) < Duration::from_millis(800)
        }) && same_selection;
        let Some(action) = requested
            .map(|action| {
                if action == GroupAction::Recall && repeat {
                    GroupAction::Center
                } else {
                    action
                }
            })
            .or_else(|| group_action(self.control, self.shift, self.alt, repeat))
        else {
            return;
        };
        if action == GroupAction::Recall {
            self.last_group = Some((group, now));
        }
        self.apply_group_action(group, action, false);
    }

    pub(crate) fn key(&mut self, code: WindowKey) {
        use crate::window::overlay::Action as Local;
        if !matches!(
            code,
            WindowKey::Action(Action::Health | Action::Rank | Action::Combat)
        ) {
            self.controls.navigation = Default::default();
        }
        if let WindowKey::Group(group) = code {
            self.group_key(group, None);
            return;
        }
        if let WindowKey::Action(action) = code
            && let Some(role) = action.tool()
        {
            if !self.canvas_cast.active() {
                self.tactical_mode = self
                    .sidebar
                    .as_ref()
                    .filter(|s| {
                        self.tactical_mode != Some(role)
                            && s.has_tool_target(&self.session.host, &self.frame, role)
                    })
                    .map(|_| role);
                if self.tactical_mode.is_some() {
                    self.patrol = None;
                    self.target_mode = None;
                    self.world_pressed = None;
                }
            }
            return;
        }
        match code {
            WindowKey::Action(
                action @ (Action::NextUnit
                | Action::PreviousUnit
                | Action::Rank
                | Action::Health
                | Action::Combat),
            ) => self.navigate_units(action),
            WindowKey::Action(Action::Select(name)) => self.select_in_view(name),
            WindowKey::Action(Action::Rail(index)) => self.canvas_rail_key(index),
            WindowKey::Action(Action::Beacon) => {
                if self.can_place_beacon() && !self.canvas_cast.active() {
                    self.patrol = None;
                    self.world_pressed = None;
                    self.tactical_mode = None;
                    self.target_mode = (self.target_mode != Some(TargetMode::Beacon))
                        .then_some(TargetMode::Beacon);
                }
            }
            WindowKey::Action(Action::Follow) => {
                self.controls.follow = if self.controls.follow.is_some() {
                    None
                } else {
                    self.selected.first().copied()
                }
            }
            WindowKey::Action(Action::AttackMove) => {
                self.tactical_mode = None;
                self.target_mode = Some(TargetMode::AttackMove)
            }
            WindowKey::Action(Action::FormationLock) => self.toggle_formation_lock(),
            WindowKey::Action(Action::SelectType) => self.key_select_type(),
            WindowKey::Action(Action::SetView(index)) => {
                if let Some((camera, layout)) = self.display_camera.as_ref().zip(self.hud_layout())
                {
                    let point = crate::window::viewport::tactical_midpoint(camera, layout.tactical);
                    self.controls.bookmarks[index] = Some(point);
                }
            }
            WindowKey::Action(Action::View(index)) => {
                if let Some(point) = self.controls.bookmarks[index] {
                    self.controls.follow = None;
                    self.controls.zoom = None;
                    self.center_tactical(point);
                }
            }
            WindowKey::Action(Action::Slower) => self.local_overlay_action(Local::Slower),
            WindowKey::Action(Action::Faster) => self.local_overlay_action(Local::Faster),
            WindowKey::Action(Action::TogglePause) => self.local_overlay_action(Local::Pause),
            WindowKey::Action(Action::ToggleFxMute) => self.local_overlay_action(Local::FxMute),
            WindowKey::Action(Action::ToggleEvaMute) => self.local_overlay_action(Local::EvaMute),
            WindowKey::Action(Action::Confirm | Action::ConfirmSecondary) => {
                if self.patrol.is_some() {
                    self.finish_patrol(self.shift);
                } else {
                    self.begin_comms(true);
                }
            }
            WindowKey::Action(Action::Chat) => self.begin_comms(false),
            WindowKey::Action(Action::BeaconNote) => self.begin_comms(true),
            WindowKey::Action(Action::DeleteBeacon) => self.delete_beacon(),
            WindowKey::Action(Action::Home) => {
                if let Some(base) = home_focus_point(
                    &self.frame.entities,
                    self.visuals.hidden_entities(),
                    self.session.host.sim(),
                    self.session.host.rules(),
                ) {
                    self.center_tactical(base);
                }
            }
            WindowKey::Action(Action::Event) => {
                if let Some(point) = self.controls.events.cycle(Instant::now()) {
                    self.center_tactical(point);
                }
            }
            WindowKey::Action(Action::Cheer) => {
                if let Some(command) = self
                    .visuals
                    .cheer_command(self.session.host.sim(), LOCAL_HOUSE)
                {
                    self.orders.push_back(PendingInput::Ability(command));
                }
            }
            WindowKey::Action(Action::Guard) => {
                let entities = self.ground_movable_selected();
                if let Some(command) = guard_here(entities) {
                    self.orders.push_back(PendingInput::Ability(command));
                }
            }
            WindowKey::Action(Action::Scatter) => {
                let entities = self.ground_movable_selected();
                if !entities.is_empty() {
                    self.orders
                        .push_back(PendingInput::Ability(Command::Scatter {
                            house: LOCAL_HOUSE,
                            entities,
                        }));
                }
                self.target_mode = None;
                self.patrol = None;
            }
            WindowKey::Action(Action::Deploy) => {
                self.tactical_selected(crate::sidebar::TacticalAbility::Deploy)
            }

            WindowKey::Action(Action::Structure)
            | WindowKey::Action(Action::Defense)
            | WindowKey::Action(Action::Infantry)
            | WindowKey::Action(Action::Unit) => {
                use crate::sidebar::TacticalTab;
                let tab = match code {
                    WindowKey::Action(Action::Structure) => TacticalTab::Structure,
                    WindowKey::Action(Action::Defense) => TacticalTab::Defense,
                    WindowKey::Action(Action::Infantry) => TacticalTab::Infantry,
                    _ => TacticalTab::Unit,
                };
                if let Some(sidebar) = &mut self.sidebar
                    && sidebar.preview.is_none()
                    && sidebar
                        .panel_info()
                        .iter()
                        .find(|panel| panel.tactical_tab == Some(tab))
                        .is_some_and(|panel| {
                            sidebar.panel_selectable_now(
                                panel,
                                &self.session.host,
                                &self.frame,
                                &self.selected,
                            )
                        })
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
                self.tactical_mode = None;
                self.target_mode = None;
                if self.patrol.is_some() {
                    self.finish_patrol(false);
                } else {
                    self.patrol = Some(Vec::new());
                }
            }
            WindowKey::Escape => {
                self.controls.tactical.examined = None;
                self.canvas_cast.cancel(&mut self.orders);
                self.patrol = None;
                self.target_mode = None;
                self.tactical_mode = None;
                self.world_pressed = None;
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.preview = None;
                    sidebar.clear_feedback();
                }
            }
            WindowKey::Up | WindowKey::Down | WindowKey::Left | WindowKey::Right => {
                if let Some(camera) = &mut self.camera {
                    let d = if self.shift { 160.0 } else { 80.0 } / camera.zoom;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionHost;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_render_proto::Entity;
    use engine_schema::compile_ini;
    use engine_sim::{Command, HouseSetup, Position};

    #[test]
    fn same_type_and_home_skip_hidden_and_pending_blueprints() {
        let compiled = compile_ini(
            "rules.ini",
            "[Entity:Yard]\nBlueprint=yes\nFootprint=Offset(0,0)\n",
        )
        .unwrap();
        let template = compiled.symbols.template("Yard").unwrap();
        let map = StaticMap::from_cells(
            (0..4)
                .flat_map(|x| {
                    (0..4).map(move |y| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let host = SessionHost::new(
            map,
            compiled.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            vec![
                Command::Spawn {
                    template,
                    house: HouseId(0),
                    position: Position {
                        x: SimFixed::from_bits((1 << 32) + (1 << 31)),
                        y: SimFixed::from_bits((1 << 32) + (1 << 31)),
                    },
                },
                Command::Spawn {
                    template,
                    house: HouseId(0),
                    position: Position {
                        x: SimFixed::from_bits((2 << 32) + (1 << 31)),
                        y: SimFixed::from_bits((2 << 32) + (1 << 31)),
                    },
                },
            ],
        )
        .unwrap();
        let ids: Vec<_> = host.sim().entities().collect();
        assert_eq!(ids.len(), 2);
        let placed_id = ids[1];
        assert!(host.sim().is_blueprint_pending(ids[0]) == Some(true));
        let mut frame = host.snapshot_for(HouseId(0), None);
        let pending_handle = Handle(ids[0].to_wire());
        let placed_handle = Handle(placed_id.to_wire());
        for entity in &mut frame.entities {
            if entity.handle == placed_handle {
                entity.blueprint_pending = false;
            }
        }
        let hidden = BTreeSet::from([pending_handle]);
        let selected = super::super::selection::groups::Selection {
            sim: host.sim(),
            rules: None,
            prefs: Default::default(),
        }
        .expand(
            &frame.entities,
            &hidden,
            &BTreeSet::from([placed_handle]),
            true,
            |_| true,
        );
        assert_eq!(selected, BTreeSet::from([placed_handle]));

        let placed_entity = frame
            .entities
            .iter()
            .find(|entity| entity.handle == placed_handle)
            .copied()
            .unwrap();
        assert_eq!(
            home_focus_point(&frame.entities, &hidden, host.sim(), host.rules()),
            Some(crate::project_entity(&placed_entity))
        );
        let pending_only: Vec<Entity> = frame
            .entities
            .into_iter()
            .filter(|entity| entity.handle == pending_handle)
            .collect();
        assert_eq!(
            home_focus_point(&pending_only, &hidden, host.sim(), host.rules()),
            None
        );
    }
}
