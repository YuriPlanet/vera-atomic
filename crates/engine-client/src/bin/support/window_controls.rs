// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Window-only RTS targeting modes and local control groups.
use super::{
    support::demo::Order, window_input::PendingInput, window_sidebar::LOCAL_HOUSE,
    window_visuals::select_visible,
};
use engine_client::Camera;
use engine_map::CellCoord;
use engine_render_proto::Handle;
use engine_sim::{AbilityTarget, Command, EntityId, HouseId};
use std::collections::BTreeSet;

#[path = "window_controls/feedback.rs"]
mod feedback;
#[path = "window_controls/groups.rs"]
mod groups;
#[path = "window_controls/hotkeys.rs"]
mod hotkeys;
#[path = "window_controls/keyboard.rs"]
mod keyboard;
#[path = "window_controls/overlay.rs"]
mod overlay;
#[path = "window_controls/selection.rs"]
mod selection;
pub use feedback::{ControlFeedback, CursorKind};
pub use groups::ControlGroups;
#[cfg(test)]
use groups::{GroupAction, group_action, group_matches_selection};
pub use hotkeys::Hotkeys;
pub(super) use hotkeys::action_named;
pub(super) use hotkeys::{Action, WindowKey};
pub use overlay::{
    append_context_cursor, append_formation_preview, append_order_flash, append_rally_points,
    append_shortcuts,
};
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
        entities: Vec<EntityId>,
        cell: Option<CellCoord>,
        entity: Option<EntityId>,
        append: bool,
    ) -> Option<Command> {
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

fn gather_order(
    host: &engine_client::session::SessionHost,
    selected: Vec<EntityId>,
    cell: CellCoord,
) -> Option<Command> {
    let sim = host.sim();
    for index in 0..host.rules().tile_resources.len() {
        let resource = engine_schema::TileResourceId(index as u32);
        if sim
            .tile_resource(cell, resource)
            .is_none_or(|amount| amount <= 0)
        {
            continue;
        }
        let entities: Vec<_> = selected
            .iter()
            .copied()
            .filter(|&entity| {
                sim.owner(entity) == Some(LOCAL_HOUSE)
                    && sim
                        .template(entity)
                        .and_then(|id| host.rules().templates().get(id.0 as usize))
                        .and_then(|def| def.route_cycle.as_ref())
                        .is_some_and(|cycle| matches!(&cycle.source, engine_schema::RouteCycleSource::TileResources(resources) if resources.contains(&resource)))
            })
            .collect();
        if !entities.is_empty() {
            return Some(Command::Gather {
                house: LOCAL_HOUSE,
                entities,
                resource,
                target: Some(cell),
            });
        }
    }
    None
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
    !matches!(code, WindowKey::Action(action) if action != Action::Route)
        || !(control || shift || alt)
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
    fn pick_movement_target(
        &self,
        camera: &Camera,
        summary: engine_client::session::input::InputSummary,
    ) -> Option<((i32, i32), engine_client::session::input::InputCapability)> {
        let target = self.terrain_index.pick_cell(camera, self.cursor)?;
        let walkable = self.terrain_index.pick_walkable(camera, self.cursor) == Some(target);
        Some((target, summary.movement_capability(walkable)?))
    }

    fn movement_summary(&self) -> Option<engine_client::session::input::InputSummary> {
        self.session
            .host
            .input_frame(&self.frame, LOCAL_HOUSE)
            .map(|input| input.selection_summary(&self.selected, None))
    }

    pub(crate) fn pick_entity(&self, camera: &Camera) -> Option<EntityId> {
        self.pick_at(camera, &self.display_frame, &self.display_sprites)
    }

    pub(crate) fn pick_at(
        &self,
        camera: &Camera,
        frame: &engine_render_proto::RenderFramePacket,
        sprites: &engine_client::sprite::SpriteScene,
    ) -> Option<EntityId> {
        select_visible(
            camera,
            &self.terrain_index,
            &frame.entities,
            sprites,
            self.cursor,
            self.cursor,
        )
        .first()
        .and_then(|handle| EntityId::from_wire(handle.0))
    }

    fn issue_move(&mut self, camera: &Camera) -> bool {
        let Some((target, capability)) = self
            .movement_summary()
            .and_then(|summary| self.pick_movement_target(camera, summary))
        else {
            return false;
        };
        if let Some(result) = self.issue_locked_formation(
            CellCoord {
                x: target.0,
                y: target.1,
            },
            capability,
        ) {
            return result;
        }
        let entities = self.selected_capability(capability);
        if entities.is_empty() {
            return false;
        }
        self.orders.push_back(PendingInput::Map(Order::Move {
            entities: entities
                .into_iter()
                .map(|entity| Handle(entity.to_wire()))
                .collect(),
            target,
            append: false,
        }));
        self.controls
            .flash(camera.world(self.cursor), CursorKind::Move);
        true
    }

    fn issue_gather_order(&mut self, camera: &Camera) -> bool {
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

    fn context_order(&mut self, camera: &Camera) -> bool {
        if self.patrol.is_some() {
            let target = self
                .movement_summary()
                .and_then(|summary| self.pick_movement_target(camera, summary));
            if let (Some((target, _)), Some(points)) = (target, self.patrol.as_mut()) {
                if points.len() < engine_net::MAX_WAYPOINTS {
                    points.push(target);
                }
                return true;
            }
            return false;
        }
        let picked = self.pick_entity(camera);
        if picked.is_none() && self.issue_gather_order(camera) {
            return true;
        }
        match self.context_cursor(camera, picked) {
            CursorKind::Attack => {
                let Some(entity) = picked else {
                    return false;
                };
                let entities =
                    self.selected_capability(engine_client::session::input::InputCapability::Armed);
                if let Some(command) = attack_order(entities, entity) {
                    self.orders.push_back(PendingInput::Ability(command));
                    self.controls
                        .flash(camera.world(self.cursor), CursorKind::Attack);
                }
                true
            }
            CursorKind::Rally => self.issue_target(camera, TargetMode::Rally, false),
            CursorKind::Move => self.issue_move(camera),
            CursorKind::Blocked => true,
            _ => false,
        }
    }

    fn apply_ordinary_order(&mut self, camera: &Camera, route: OrdinaryClick) -> bool {
        match route {
            OrdinaryClick::Context | OrdinaryClick::Patrol => self.context_order(camera),
            OrdinaryClick::Move => self.issue_move(camera),
            _ => false,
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
        let target = self.canvas_cast.refresh(&self.session.host);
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
                                .formation_units(
                                    engine_client::session::input::InputCapability::Movable,
                                )
                                .len()
                                >= 2)
                            .then(|| {
                                let path = crate::formation_line::FormationPath::new(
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
                        (!preview)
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
                        match crate::formation_lock::release(&path, target.is_none() && !preview) {
                            crate::formation_lock::Release::Order => {
                                self.issue_formation_path(&camera, &path);
                                return;
                            }
                            crate::formation_lock::Release::Cancel => return,
                            crate::formation_lock::Release::Ordinary => self.cursor,
                        }
                    }
                    WorldPress::Tactical(role) => {
                        if self.tactical_mode == Some(role)
                            && target.is_none()
                            && !preview
                            && let Some(entity) = self.pick_entity(&camera)
                            && let Some(sidebar) = &mut self.sidebar
                            && let Some(command) =
                                sidebar.tactical_ability(&self.session.host, entity, role)
                        {
                            if !self.queue_interactive_command(command) {
                                return;
                            }
                            let kind = match role {
                                engine_client::sidebar::TacticalAbility::Deploy => {
                                    CursorKind::Deploy
                                }
                                engine_client::sidebar::TacticalAbility::Repair => {
                                    CursorKind::Repair
                                }
                                engine_client::sidebar::TacticalAbility::Sell => CursorKind::Sell,
                            };
                            self.controls.flash(camera.world(self.cursor), kind);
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
                    if let Some(entity) = self.pick_entity(&camera) {
                        let handle = Handle(entity.to_wire());
                        if self.session.host.sim().owner(entity) == Some(LOCAL_HOUSE) {
                            if self
                                .controls
                                .double_click(handle, std::time::Instant::now())
                            {
                                self.controls.last_type = None;
                                self.select_same_type(&camera, handle, false);
                                return;
                            }
                            if !self.shift
                                && self.selected.contains(&handle)
                                && let Some(sidebar) = &mut self.sidebar
                                && let Some(command) = sidebar.tactical_ability(
                                    &self.session.host,
                                    entity,
                                    engine_client::sidebar::TacticalAbility::Deploy,
                                )
                            {
                                if !self.queue_interactive_command(command) {
                                    return;
                                }
                                self.controls
                                    .flash(camera.world(self.cursor), CursorKind::Deploy);
                                return;
                            }
                        }
                    }
                    let route = ordinary_click(
                        self.right_click_orders,
                        false,
                        self.shift,
                        self.pick_entity(&camera).is_some(),
                        self.patrol.is_some(),
                    );
                    if self.apply_ordinary_order(&camera, route) {
                        return;
                    }
                }
                let found = if click {
                    select_visible(
                        &camera,
                        &self.terrain_index,
                        &self.display_frame.entities,
                        &self.display_sprites,
                        start,
                        self.cursor,
                    )
                } else if let Some(layout) = self.hud_layout() {
                    select_drag(
                        &camera,
                        &self.display_frame.entities,
                        &self.display_sprites,
                        layout.tactical,
                        start,
                        self.cursor,
                    )
                } else {
                    BTreeSet::new()
                };
                let previous_selection = self.selected.clone();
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
                self.selected
                    .extend(found.into_iter().filter(|handle| local.contains(handle)));
                if self.selected != previous_selection && !self.selected.is_empty() {
                    self.queue_selection_voice();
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
                if self.right_dragged {
                    self.right_dragged = false;
                    return;
                }
                if self.canvas_cast.active()
                    || target.is_some()
                    || preview
                    || self.tactical_mode.is_some()
                {
                    self.key(WindowKey::Escape);
                } else if self.patrol.is_none()
                    && click_chord(self.control, self.shift, self.alt).is_none()
                    && self.pick_entity(&camera).is_none()
                    && self.issue_gather_order(&camera)
                {
                    // The gathering order consumed this click.
                } else if self.right_click_orders {
                    if let Some(chord) = click_chord(self.control, self.shift, self.alt) {
                        match chord {
                            Chord::Order(mode) => {
                                self.issue_target(&camera, mode, false);
                            }
                            Chord::ForceMove => {
                                self.issue_move(&camera);
                            }
                        }
                    } else {
                        let route = ordinary_click(
                            true,
                            true,
                            self.shift,
                            self.pick_entity(&camera).is_some(),
                            self.patrol.is_some(),
                        );
                        self.apply_ordinary_order(&camera, route);
                    }
                } else {
                    if self.patrol.is_some() {
                        self.key(WindowKey::Escape);
                    } else {
                        self.selected.clear();
                    }
                }
            }
            _ => {}
        }
    }
    pub(super) fn owned_selected(&self, factories_only: bool) -> Vec<EntityId> {
        use engine_client::session::input::InputCapability;
        let capability = if factories_only {
            InputCapability::Factory
        } else {
            InputCapability::Any
        };
        self.selected_capability(capability)
    }

    fn movable_selected(&self) -> Vec<EntityId> {
        self.selected_capability(engine_client::session::input::InputCapability::Movable)
    }

    fn ground_movable_selected(&self) -> Vec<EntityId> {
        self.selected_capability(engine_client::session::input::InputCapability::GroundMovable)
    }

    fn selected_capability(
        &self,
        capability: engine_client::session::input::InputCapability,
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
                self.selected_capability(engine_client::session::input::InputCapability::Armed)
            }
        };
        let entity = if mode == TargetMode::ForceAttack {
            select_visible(
                camera,
                &self.terrain_index,
                &self.display_frame.entities,
                &self.display_sprites,
                self.cursor,
                self.cursor,
            )
            .first()
            .and_then(|handle| EntityId::from_wire(handle.0))
        } else {
            None
        };
        let cell = if mode == TargetMode::ForceAttack && entity.is_some() {
            None
        } else {
            match mode {
                TargetMode::ForceAttack => self.terrain_index.pick_cell(camera, self.cursor),
                _ => self.terrain_index.pick_walkable(camera, self.cursor),
            }
            .map(|(x, y)| CellCoord { x, y })
        };
        let Some(command) = mode.command(LOCAL_HOUSE, entities, cell, entity, append) else {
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
#[path = "window_controls/tests.rs"]
mod tests;
