// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Window-only RTS targeting modes and local control groups.
use super::{
    input::PendingInput, sidebar::LOCAL_HOUSE, support::session::Order,
    visuals::select_visible_excluding,
};
use crate::Camera;
use engine_map::CellCoord;
use engine_render_proto::Handle;
use engine_sim::{AbilityTarget, Command, EntityId, HouseId};
use std::collections::BTreeSet;

mod feedback;
mod groups;
mod hotkeys;
mod keyboard;
mod movement;
mod navigation;
mod overlay;
mod radar;
mod rally;
mod selection;
mod surface_pick;
pub(super) mod tactical;
pub use feedback::{ControlFeedback, CursorKind};
pub use groups::ControlGroups;
#[cfg(test)]
use groups::{GroupAction, group_action, group_matches_selection};
pub use hotkeys::Hotkeys;
pub(super) use hotkeys::{Action, WindowKey};
pub(super) use hotkeys::{action_named, command_named};
pub(crate) use overlay::append_order_flash;
pub use overlay::{append_formation_preview, append_shortcuts};
pub use rally::append_rally_points;
pub(super) use selection::clipped_drag;
pub(crate) use selection::is_drag;
use selection::select_drag;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetMode {
    AttackMove,
    Guard,
    ForceAttack,
    Rally,
}

impl TargetMode {
    pub(super) fn control_click(shift: bool, alt: bool) -> Self {
        if shift {
            Self::AttackMove
        } else if alt {
            Self::Guard
        } else {
            Self::ForceAttack
        }
    }

    /// Force-fire command for a visible entity or an explicit layered surface point.
    pub fn force_attack_command(
        self,
        house: HouseId,
        mut entities: Vec<EntityId>,
        target: AbilityTarget,
    ) -> Option<Command> {
        debug_assert_eq!(self, Self::ForceAttack);
        if let AbilityTarget::Entity(aim) = target {
            entities.retain(|&id| id != aim);
        }
        if entities.is_empty() {
            return None;
        }
        Some(Command::ForceAttack {
            house,
            entities,
            target,
        })
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::AttackMove => " | Select attack-move destination",
            Self::Guard => " | Select guard area",
            Self::ForceAttack => " | Select force-attack target",
            Self::Rally => " | Select rally point",
        }
    }
    pub fn command(
        self,
        house: HouseId,
        mut entities: Vec<EntityId>,
        cell: Option<CellCoord>,
        entity: Option<EntityId>,
        append: bool,
    ) -> Option<Command> {
        if self == Self::ForceAttack
            && let Some(aim) = entity
        {
            entities.retain(|&id| id != aim);
        }
        if entities.is_empty() {
            return None;
        }
        Some(match self {
            Self::AttackMove => Command::AttackMove {
                house,
                entities,
                target: cell?,
                append,
            },
            Self::Guard => Command::Guard {
                house,
                entities,
                target: Some(cell?),
            },
            Self::ForceAttack => Command::ForceAttack {
                house,
                entities,
                target: match entity {
                    Some(entity) => AbilityTarget::Entity(entity),
                    None => AbilityTarget::Cell(cell?),
                },
            },
            Self::Rally => Command::SetRallyPoint {
                house,
                factories: entities,
                target: cell?,
            },
        })
    }
}

pub(super) fn exclusive_pointer(
    right_button: bool,
    pressed: bool,
    right_down: bool,
    left_down: bool,
) -> bool {
    if right_button {
        !(pressed && left_down)
    } else {
        !right_down
    }
}

fn gatherers<'a>(
    host: &'a crate::session::SessionHost,
    selected: impl Iterator<Item = EntityId> + Clone + 'a,
    cell: CellCoord,
) -> impl Iterator<
    Item = (
        engine_schema::TileResourceId,
        impl Iterator<Item = EntityId> + 'a,
    ),
> + 'a {
    let sim = host.sim();
    let visible = sim.fog_mode().is_none()
        || sim.fog_at(LOCAL_HOUSE, cell) == Some(engine_sim::FogCell::Visible);
    let count = if visible {
        host.rules().tile_resources.len()
    } else {
        0
    };
    (0..count).filter_map(move |index| {
        let resource = engine_schema::TileResourceId(index as u32);
        if sim.tile_resource(cell, resource)? <= 0 {
            return None;
        }
        let eligible = selected.clone().filter(move |&entity| {
            if sim.owner(entity) != Some(LOCAL_HOUSE) {
                return false;
            }
            let cycle = sim.template(entity)
                .and_then(|id| host.rules().templates().get(id.0 as usize))
                .and_then(|def| def.route_cycle.as_ref());
            matches!(cycle.map(|c| &c.source),
                Some(engine_schema::RouteCycleSource::TileResources(ids)) if ids.contains(&resource))
        });
        Some((resource, eligible))
    })
}

fn gather_order(
    host: &crate::session::SessionHost,
    selected: Vec<EntityId>,
    cell: CellCoord,
) -> Option<Command> {
    gatherers(host, selected.iter().copied(), cell).find_map(|(resource, ids)| {
        let entities: Vec<_> = ids.collect();
        (!entities.is_empty()).then_some(Command::Gather {
            house: LOCAL_HOUSE,
            entities,
            resource,
            target: Some(cell),
        })
    })
}

fn guard_here(entities: Vec<EntityId>) -> Option<Command> {
    (!entities.is_empty()).then_some(Command::Guard {
        house: LOCAL_HOUSE,
        entities,
        target: None,
    })
}

fn attack_order(entities: Vec<EntityId>, target: EntityId) -> Option<Command> {
    (!entities.is_empty()).then_some(Command::Attack {
        house: LOCAL_HOUSE,
        entities,
        target,
    })
}

fn command_key_allowed(code: WindowKey, control: bool, shift: bool, alt: bool) -> bool {
    match code {
        WindowKey::Action(Action::Route) => true,
        WindowKey::Action(Action::Combat | Action::Rank | Action::Health) => !control && !alt,
        WindowKey::Action(_) => !(control || shift || alt),
        _ => true,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Chord {
    Order(TargetMode),
    ForceMove,
}

fn click_chord(control: bool, shift: bool, alt: bool) -> Option<Chord> {
    if control {
        Some(Chord::Order(TargetMode::control_click(shift, alt)))
    } else if alt && !shift {
        Some(Chord::ForceMove)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OrdinaryClick {
    Select,
    Ignore,
    Cancel,
    Context,
    Patrol,
    Move,
}

#[derive(Debug, PartialEq, Eq)]
enum RightAction {
    Pan,
    CancelTool,
    Deselect,
    Order,
}

fn right_action(dragged: bool, armed: bool, right_orders: bool) -> RightAction {
    if dragged {
        RightAction::Pan
    } else if armed {
        RightAction::CancelTool
    } else if right_orders {
        RightAction::Order
    } else {
        RightAction::Deselect
    }
}

fn ordinary_click(
    right_orders: bool,
    right_button: bool,
    shift: bool,
    entity: bool,
    patrol: bool,
) -> OrdinaryClick {
    if right_button != right_orders {
        return if right_button {
            OrdinaryClick::Cancel
        } else {
            OrdinaryClick::Select
        };
    }
    if shift && entity {
        return if right_button {
            OrdinaryClick::Ignore
        } else {
            OrdinaryClick::Select
        };
    }
    if patrol {
        OrdinaryClick::Patrol
    } else if shift {
        OrdinaryClick::Move
    } else {
        OrdinaryClick::Context
    }
}
impl super::App {
    fn movement_summary(&self) -> Option<crate::session::input::InputSummary> {
        self.session
            .host
            .input_frame(&self.frame, LOCAL_HOUSE)
            .map(|input| input.selection_summary(&self.selected, None))
    }

    fn issue_gather_order(&mut self, camera: &Camera, picked: Option<EntityId>) -> bool {
        if let Some(depot) = picked {
            let sim = self.session.host.sim();
            let Some(target) = sim.position(depot).map(|p| p.cell_floor()) else {
                return false;
            };
            let mut groups = std::collections::BTreeMap::<_, Vec<_>>::new();
            for entity in self.movable_selected() {
                if let Some(id) = sim.delivery_resource(entity, depot) {
                    groups.entry(id).or_default().push(entity);
                }
            }
            if groups.is_empty() {
                return false;
            }
            for (resource, entities) in groups {
                self.orders
                    .push_back(PendingInput::Ability(Command::Gather {
                        house: LOCAL_HOUSE,
                        entities,
                        resource,
                        target: Some(target),
                    }));
            }
            self.controls
                .flash(camera.world(self.cursor), CursorKind::Gather);
            return true;
        }
        let Some((x, y)) = self.terrain_index.pick_walkable(camera, self.cursor) else {
            return false;
        };
        let Some(command) = gather_order(
            &self.session.host,
            self.movable_selected(),
            CellCoord { x, y },
        ) else {
            return false;
        };
        self.orders.push_back(PendingInput::Ability(command));
        self.controls
            .flash(camera.world(self.cursor), CursorKind::Move);
        true
    }

    fn context_order(&mut self, camera: &Camera, picked: Option<EntityId>) -> bool {
        if self.patrol.is_some() {
            let target = self
                .movement_summary()
                .and_then(|summary| self.pick_flat_movement_target(camera, summary));
            if let (Some((target, _)), Some(points)) = (target, self.patrol.as_mut()) {
                if points.len() < engine_net::MAX_WAYPOINTS {
                    points.push(target);
                }
                return true;
            }
            return false;
        }
        match self.context_cursor(camera, picked) {
            CursorKind::Skill => {
                if let Some(target) = picked
                    && let Some((caster, ability)) = self.approach_input(target)
                    && self.queue_interactive_command(Command::RequestAbility {
                        house: LOCAL_HOUSE,
                        caster: caster.into(),
                        ability,
                    })
                {
                    self.canvas_cast.aim_after_admission(target);
                    return true;
                }
                false
            }
            CursorKind::Attack => {
                let Some(entity) = picked else {
                    return false;
                };
                let entities =
                    self.selected_capability(crate::session::input::InputCapability::Armed);
                if let Some(command) = attack_order(entities, entity) {
                    self.orders.push_back(PendingInput::Ability(command));
                    self.controls
                        .flash(camera.world(self.cursor), CursorKind::Attack);
                }
                true
            }
            CursorKind::Deploy => {
                self.issue_tactical(camera, picked, crate::sidebar::TacticalAbility::Deploy);
                true
            }
            CursorKind::Gather => self.issue_gather_order(camera, picked),
            CursorKind::Rally => self.issue_target(camera, TargetMode::Rally, false),
            CursorKind::Move => self.issue_move(camera),
            CursorKind::Blocked | CursorKind::NoDeploy => true,
            _ => false,
        }
    }

    fn apply_ordinary_order(
        &mut self,
        camera: &Camera,
        route: OrdinaryClick,
        picked: Option<EntityId>,
    ) -> bool {
        match route {
            OrdinaryClick::Context | OrdinaryClick::Patrol => self.context_order(camera, picked),
            OrdinaryClick::Move => self.issue_move(camera),
            _ => false,
        }
    }

    fn issue_tactical(
        &mut self,
        camera: &Camera,
        picked: Option<EntityId>,
        role: crate::sidebar::TacticalAbility,
    ) {
        if let Some(entity) = picked
            && let Some(sidebar) = &mut self.sidebar
            && let Some(command) = sidebar.tactical_ability(&self.session.host, entity, role)
            && self.queue_interactive_command(command)
        {
            let kind = CursorKind::for_tactical(role);
            self.controls.flash(camera.world(self.cursor), kind);
        }
    }

    fn tool_armed(&self) -> bool {
        self.canvas_cast.active()
            || self.sidebar.as_ref().is_some_and(|s| s.preview.is_some())
            || self.tactical_mode.is_some()
            || self.target_mode.is_some()
            || self.patrol.is_some()
    }

    fn release_right(&mut self, camera: &Camera, dragged: bool) {
        match right_action(dragged, self.tool_armed(), self.right_click_orders) {
            RightAction::Pan => (),
            RightAction::CancelTool => self.key(WindowKey::Escape),
            RightAction::Deselect => self.selected.clear(),
            RightAction::Order => self.issue_context_click(camera, true),
        }
    }

    fn issue_context_click(&mut self, camera: &Camera, right: bool) {
        match click_chord(self.control, self.shift, self.alt) {
            Some(Chord::Order(mode)) => {
                self.issue_target(camera, mode, false);
            }
            Some(Chord::ForceMove) => {
                self.issue_move(camera);
            }
            None => {
                let picked = self.pick_entity(camera);
                let route = ordinary_click(
                    self.right_click_orders,
                    right,
                    self.shift,
                    picked.is_some(),
                    self.patrol.is_some(),
                );
                self.apply_ordinary_order(camera, route, picked);
            }
        }
    }

    pub(super) fn click(
        &mut self,
        button: winit::event::MouseButton,
        state: winit::event::ElementState,
    ) {
        use super::WorldPress;
        use winit::event::{ElementState, MouseButton};
        if matches!(button, MouseButton::Left | MouseButton::Right)
            && !exclusive_pointer(
                button == MouseButton::Right,
                state == ElementState::Pressed,
                self.right_pressed.is_some(),
                self.world_pressed.is_some() || self.dragging_minimap,
            )
        {
            return;
        }
        let Some(camera) = self.display_camera else {
            return;
        };
        let target = self.canvas_cast.refresh_prompt(&self.session.host);
        let preview = self
            .sidebar
            .as_ref()
            .is_some_and(|sidebar| sidebar.preview.is_some());
        match (button, state) {
            (MouseButton::Left, ElementState::Pressed) => {
                self.world_pressed = target
                    .map(WorldPress::Target)
                    .or_else(|| {
                        self.tactical_mode
                            .filter(|_| !preview)
                            .map(WorldPress::Tactical)
                    })
                    .or_else(|| self.target_mode.map(WorldPress::Control))
                    .or_else(|| {
                        (self.formation_key.is_some()
                            && !preview
                            && !self.control
                            && !self.alt
                            && self.patrol.is_none()
                            && self
                                .formation_units(crate::session::input::InputCapability::Movable)
                                .len()
                                >= 2)
                            .then(|| {
                                let path = crate::window::formation_line::FormationPath::new(
                                    camera.world(self.cursor),
                                    self.shift,
                                );
                                let (count, air_only) = self.formation_composition();
                                WorldPress::Formation {
                                    start: self.cursor,
                                    path,
                                    count,
                                    air_only,
                                    preview: Vec::new(),
                                    dirty: true,
                                    preview_at: None,
                                }
                            })
                    })
                    .or_else(|| {
                        (!preview && !self.right_click_orders)
                            .then(|| click_chord(self.control, self.shift, self.alt))
                            .flatten()
                            .map(|chord| match chord {
                                Chord::Order(mode) => WorldPress::Chord(mode, self.cursor),
                                Chord::ForceMove => WorldPress::ForceMove(self.cursor),
                            })
                    })
                    .or_else(|| (!preview).then_some(WorldPress::Select(self.cursor)));
            }
            (MouseButton::Left, ElementState::Released) => {
                let Some(pressed) = self.world_pressed.take() else {
                    return;
                };
                let start = match pressed {
                    WorldPress::Formation { mut path, .. } => {
                        path.push(camera.world(self.cursor));
                        match crate::window::formation_lock::release(
                            &path,
                            target.is_none() && !preview,
                        ) {
                            crate::window::formation_lock::Release::Order => {
                                self.issue_formation_path(&camera, &path);
                                return;
                            }
                            crate::window::formation_lock::Release::Cancel => return,
                            crate::window::formation_lock::Release::Ordinary => self.cursor,
                        }
                    }
                    WorldPress::Tactical(role) => {
                        if self.tactical_mode == Some(role) && target.is_none() && !preview {
                            self.issue_tactical(&camera, self.pick_entity(&camera), role);
                        }
                        return;
                    }
                    WorldPress::Target(step) => {
                        if target == Some(step) {
                            self.pick_active_target(&camera, step);
                        }
                        return;
                    }
                    WorldPress::Control(mode) => {
                        if self.target_mode == Some(mode)
                            && self.issue_target(&camera, mode, self.shift)
                        {
                            self.target_mode = None;
                        }
                        return;
                    }
                    WorldPress::Chord(mode, start) if target.is_none() && !preview => {
                        if (start[0] - self.cursor[0]).hypot(start[1] - self.cursor[1]) < 5.0 {
                            self.issue_target(&camera, mode, false);
                            return;
                        }
                        start
                    }
                    WorldPress::ForceMove(start) if target.is_none() && !preview => {
                        if (start[0] - self.cursor[0]).hypot(start[1] - self.cursor[1]) < 5.0 {
                            self.issue_move(&camera);
                            return;
                        }
                        start
                    }
                    WorldPress::Select(start) if target.is_none() && !preview => start,
                    _ => return,
                };
                let click = (start[0] - self.cursor[0]).hypot(start[1] - self.cursor[1]) < 5.0;
                if click {
                    let picked = self.pick_entity(&camera);
                    if self.right_click_orders
                        && !self.shift
                        && !self.control
                        && !self.alt
                        && self.patrol.is_none()
                        && let Some(entity) = picked
                            .filter(|&id| self.session.host.sim().owner(id) == Some(LOCAL_HOUSE))
                    {
                        let handle = Handle(entity.to_wire());
                        if self
                            .controls
                            .double_click(handle, std::time::Instant::now())
                        {
                            self.controls.navigation = Default::default();
                            self.controls.last_type = None;
                            self.select_same_type(&camera, handle, false);
                            return;
                        }
                    } else {
                        self.controls.last_click = None;
                    }
                    let route = ordinary_click(
                        self.right_click_orders,
                        false,
                        self.shift,
                        picked.is_some(),
                        self.patrol.is_some(),
                    );
                    if self.apply_ordinary_order(&camera, route, picked) {
                        return;
                    }
                }
                let found = if click {
                    select_visible_excluding(
                        &camera,
                        &self.terrain_index,
                        &self.display_frame.entities,
                        &self.display_sprites,
                        self.visuals.hidden_entities(),
                        start,
                        self.cursor,
                    )
                } else if let Some(layout) = self.hud_layout() {
                    select_drag(
                        &camera,
                        &self.display_frame.entities,
                        &self.display_sprites,
                        self.visuals.hidden_entities(),
                        layout.tactical,
                        start,
                        self.cursor,
                    )
                } else {
                    BTreeSet::new()
                };
                let previous_selection = self.selected.clone();
                self.controls.navigation = Default::default();
                self.controls.last_type = None;
                if !self.shift {
                    self.selected.clear();
                }
                let local: BTreeSet<_> = self
                    .frame
                    .entities
                    .iter()
                    .filter(|entity| entity.house == LOCAL_HOUSE.0)
                    .map(|entity| entity.handle)
                    .collect();
                for handle in found.into_iter().filter(|handle| local.contains(handle)) {
                    if self.shift && click && self.selected.remove(&handle) {
                        continue;
                    }
                    self.selected.insert(handle);
                }
                if !self.selected.is_empty() {
                    if self.selected != previous_selection {
                        self.queue_selection_voice();
                    } else {
                        self.controls.tactical.confirm(self.frame.frame);
                    }
                }
            }
            (MouseButton::Right, ElementState::Pressed) => {
                self.right_pressed = Some(self.cursor);
                self.right_dragged = false;
            }
            (MouseButton::Right, ElementState::Released) => {
                if self.right_pressed.take().is_none() {
                    return;
                }
                self.pan = None;
                self.controls.last_click = None;
                let dragged = std::mem::take(&mut self.right_dragged);
                self.release_right(&camera, dragged);
            }
            _ => {}
        }
    }
    pub(super) fn owned_selected(&self, factories_only: bool) -> Vec<EntityId> {
        use crate::session::input::InputCapability;
        let capability = if factories_only {
            InputCapability::Factory
        } else {
            InputCapability::Any
        };
        self.selected_capability(capability)
    }

    fn movable_selected(&self) -> Vec<EntityId> {
        self.selected_capability(crate::session::input::InputCapability::Movable)
    }

    fn ground_movable_selected(&self) -> Vec<EntityId> {
        self.selected_capability(crate::session::input::InputCapability::GroundMovable)
    }

    fn selected_capability(
        &self,
        capability: crate::session::input::InputCapability,
    ) -> Vec<EntityId> {
        self.session
            .host
            .input_frame(&self.frame, LOCAL_HOUSE)
            .map(|input| input.selected(&self.selected, capability))
            .unwrap_or_default()
    }

    pub(super) fn issue_target(&mut self, camera: &Camera, mode: TargetMode, append: bool) -> bool {
        let entities = match mode {
            TargetMode::Guard | TargetMode::AttackMove => self.ground_movable_selected(),
            TargetMode::Rally => self.owned_selected(true),
            TargetMode::ForceAttack => {
                self.selected_capability(crate::session::input::InputCapability::Armed)
            }
        };
        let command = if mode == TargetMode::ForceAttack {
            let target = (mode == TargetMode::ForceAttack)
                .then(|| self.pick_force_attack_target(camera))
                .flatten();
            let Some(target) = target else {
                self.order_rejected = true;
                return false;
            };
            mode.force_attack_command(LOCAL_HOUSE, entities, target)
        } else {
            let cell = match mode {
                TargetMode::Guard | TargetMode::AttackMove => {
                    self.terrain_index.pick_walkable(camera, self.cursor)
                }
                TargetMode::Rally => self.terrain_index.pick_cell(camera, self.cursor),
                TargetMode::ForceAttack => None,
            }
            .map(|(x, y)| CellCoord { x, y });
            mode.command(LOCAL_HOUSE, entities, cell, None, append)
        };
        let Some(command) = command else {
            self.order_rejected = true;
            return false;
        };
        self.orders.push_back(PendingInput::Ability(command));
        let kind = match mode {
            TargetMode::Guard => CursorKind::Guard,
            TargetMode::AttackMove => CursorKind::AttackMove,
            TargetMode::Rally => CursorKind::Rally,
            TargetMode::ForceAttack => CursorKind::ForceAttack,
        };
        self.controls.flash(camera.world(self.cursor), kind);
        self.order_rejected = false;
        true
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fog;
