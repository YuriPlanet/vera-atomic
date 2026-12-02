// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Window-only RTS targeting modes and local control groups.
use super::{
    support::demo::Order,
    window_input::{PendingInput, queue_cancel},
    window_sidebar::LOCAL_HOUSE,
    window_visuals::select_visible,
};
use engine_client::{
    Camera,
    geometry::{Geometry, Vertex},
};
use engine_map::CellCoord;
use engine_render_proto::Handle;
use engine_sim::{AbilityTarget, Command, EntityId, HouseId};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use winit::keyboard::{Key, KeyCode};

pub(super) fn logical_key(physical: KeyCode, logical: &Key) -> KeyCode {
    if matches!(
        physical,
        KeyCode::Digit0
            | KeyCode::Digit1
            | KeyCode::Digit2
            | KeyCode::Digit3
            | KeyCode::Digit4
            | KeyCode::Digit5
            | KeyCode::Digit6
            | KeyCode::Digit7
            | KeyCode::Digit8
            | KeyCode::Digit9
    ) {
        return physical;
    }
    if let Key::Character(value) = logical {
        return match value.to_ascii_lowercase().as_str() {
            "d" => KeyCode::KeyD,
            "g" => KeyCode::KeyG,
            "k" => KeyCode::KeyK,
            "l" => KeyCode::KeyL,
            "q" => KeyCode::KeyQ,
            "w" => KeyCode::KeyW,
            "e" => KeyCode::KeyE,
            "r" => KeyCode::KeyR,
            "s" => KeyCode::KeyS,
            "z" => KeyCode::KeyZ,
            _ => KeyCode::F24,
        };
    }
    if matches!(
        physical,
        KeyCode::Escape
            | KeyCode::Enter
            | KeyCode::ArrowUp
            | KeyCode::ArrowDown
            | KeyCode::ArrowLeft
            | KeyCode::ArrowRight
    ) {
        physical
    } else {
        KeyCode::F24
    }
}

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

pub struct ControlGroups {
    groups: [BTreeSet<Handle>; 10],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GroupAction {
    Assign,
    Recall,
    Add,
    Center,
}

fn group_action(control: bool, shift: bool, alt: bool, repeat: bool) -> Option<GroupAction> {
    match (control, shift, alt) {
        (true, false, false) => Some(GroupAction::Assign),
        (false, true, false) => Some(GroupAction::Add),
        (false, false, true) => Some(GroupAction::Center),
        (false, false, false) if repeat => Some(GroupAction::Center),
        (false, false, false) => Some(GroupAction::Recall),
        _ => None,
    }
}

fn group_matches_selection(
    group: &mut BTreeSet<Handle>,
    selection: &BTreeSet<Handle>,
    valid: impl Fn(Handle) -> bool,
) -> bool {
    group.retain(|&entity| valid(entity));
    !group.is_empty() && group == selection
}

fn exclusive_pointer(right_button: bool, pressed: bool, right_down: bool, left_down: bool) -> bool {
    if right_button {
        !(pressed && left_down)
    } else {
        !right_down
    }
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

fn command_key_allowed(code: KeyCode, control: bool, shift: bool, alt: bool) -> bool {
    !matches!(
        code,
        KeyCode::KeyD
            | KeyCode::KeyG
            | KeyCode::KeyK
            | KeyCode::KeyL
            | KeyCode::KeyQ
            | KeyCode::KeyW
            | KeyCode::KeyE
            | KeyCode::KeyR
            | KeyCode::KeyS
    ) || !(control || shift || alt)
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
    } else {
        OrdinaryClick::Context
    }
}
impl Default for ControlGroups {
    fn default() -> Self {
        Self {
            groups: std::array::from_fn(|_| BTreeSet::new()),
        }
    }
}
impl ControlGroups {
    fn apply(
        &mut self,
        index: usize,
        action: GroupAction,
        selected: &mut BTreeSet<Handle>,
        valid: impl Fn(Handle) -> bool,
        movable: impl Fn(Handle) -> bool,
    ) {
        let Some(group) = self.groups.get_mut(index) else {
            return;
        };
        if action == GroupAction::Assign {
            *group = selected.iter().copied().filter(|&id| valid(id)).collect();
            return;
        }
        group.retain(|&id| valid(id));
        if action == GroupAction::Recall
            || (action == GroupAction::Center
                && selected
                    .first()
                    .is_some_and(|id| !group.contains(id) || !movable(*id)))
        {
            selected.clear();
        }
        selected.extend(group.iter().copied());
    }
}

/// Draw a physical-pixel targeting crosshair without changing picking or depth.
pub fn append_cursor(geometry: &mut Geometry<'_>, camera: &Camera, cursor: [f32; 2]) {
    let mut vertices = Vec::with_capacity(24);
    let [x, y] = cursor.map(f32::round);
    for [left, top, right, bottom] in [
        [x - 10.0, y - 1.0, x - 4.0, y + 1.0],
        [x + 4.0, y - 1.0, x + 10.0, y + 1.0],
        [x - 1.0, y - 10.0, x + 1.0, y - 4.0],
        [x - 1.0, y + 4.0, x + 1.0, y + 10.0],
    ] {
        let points = [
            camera.world([left, top]),
            camera.world([right, top]),
            camera.world([right, bottom]),
            camera.world([left, bottom]),
        ];
        vertices.extend([0, 1, 2, 0, 2, 3].map(|i| Vertex {
            position: points[i],
            color: [0.2, 1.0, 1.0, 1.0],
            depth: 0.0,
        }));
    }
    geometry.append_overlay(&vertices);
}

/// Show selected owned factories' persistent rally points as small world flags.
pub fn append_rally_points(
    geometry: &mut Geometry<'_>,
    host: &engine_client::session::SessionHost,
    terrain: &engine_client::terrain::TerrainIndex,
    selected: &BTreeSet<Handle>,
) {
    let mut cells = BTreeSet::new();
    for handle in selected {
        let Some(id) = EntityId::from_wire(handle.0) else {
            continue;
        };
        if host.sim().owner(id) == Some(LOCAL_HOUSE)
            && host.sim().position(id).is_some()
            && let Some(cell) = host.sim().factory_rally_point(id)
        {
            cells.insert((cell.x, cell.y));
        }
    }
    let mut vertices = Vec::new();
    for (x, y) in cells {
        let p = engine_client::project_cell(x, y, terrain.height(x, y));
        let points = [
            [p[0] - 1.0, p[1]],
            [p[0] + 1.0, p[1]],
            [p[0] + 1.0, p[1] - 12.0],
            [p[0] - 1.0, p[1]],
            [p[0] + 1.0, p[1] - 12.0],
            [p[0] - 1.0, p[1] - 12.0],
            [p[0] + 1.0, p[1] - 12.0],
            [p[0] + 9.0, p[1] - 9.0],
            [p[0] + 1.0, p[1] - 6.0],
        ];
        vertices.extend(points.map(|position| Vertex {
            position,
            color: [1.0, 0.8, 0.15, 1.0],
            depth: 0.0,
        }));
    }
    geometry.append_overlay(&vertices);
}

/// Persistent original shortcut hints; this overlay does not capture input.
pub fn append_shortcuts(geometry: &mut Geometry<'_>, camera: &Camera) {
    use engine_client::{sidebar::SidebarDraw, sidebar_render::append_sidebar};
    let color = [0.88, 0.94, 0.88, 1.0];
    let draws = [
        SidebarDraw::Rect {
            rect: [0.0, 0.0, camera.size[0], 20.0],
            color: [0.04, 0.06, 0.07, 0.85],
        },
        SidebarDraw::Text {
            origin: [4.0, 2.0],
            text: "S STOP  G GUARD  D DEPLOY  K REPAIR  L SELL  Z ROUTE".into(),
            color,
            scale: 1,
        },
        SidebarDraw::Text {
            origin: [4.0, 11.0],
            text: "CTRL CLICK FORCE  ALT CLICK MOVE  CTRL+SHIFT CLICK ATTACK MOVE  CTRL 1-0 GROUP"
                .into(),
            color,
            scale: 1,
        },
    ];
    append_sidebar(geometry, camera, &draws);
}

impl super::App {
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

    fn pick_entity(&self, camera: &Camera) -> Option<EntityId> {
        select_visible(
            camera,
            &self.terrain_index,
            &self.frame.entities,
            &self.visuals.sprites,
            self.cursor,
            self.cursor,
        )
        .first()
        .and_then(|handle| EntityId::from_wire(handle.0))
    }

    fn issue_move(&mut self, camera: &Camera) -> bool {
        let Some(target) = self.terrain_index.pick_walkable(camera, self.cursor) else {
            return false;
        };
        let entities = self.movable_selected();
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
        true
    }

    fn context_order(&mut self, camera: &Camera) -> bool {
        if let Some(points) = &mut self.patrol {
            if let Some(target) = self.terrain_index.pick_walkable(camera, self.cursor) {
                if points.len() < engine_net::MAX_WAYPOINTS {
                    points.push(target);
                }
                return true;
            }
            return false;
        }
        if self.selected.is_empty() {
            return false;
        }
        if let Some(entity) = self.pick_entity(camera) {
            let sim = self.session.host.sim();
            let Some(owner) = sim.owner(entity) else {
                return false;
            };
            if sim.houses_are_allied(LOCAL_HOUSE, owner) != Some(false) {
                return false;
            }
            let entities = self
                .owned_selected(false)
                .into_iter()
                .filter(|&id| {
                    sim.template(id)
                        .and_then(|template| {
                            self.session
                                .host
                                .rules()
                                .templates()
                                .get(template.0 as usize)
                        })
                        .is_some_and(|def| !def.weapon_slots.is_empty())
                })
                .collect::<Vec<_>>();
            if let Some(command) = attack_order(entities, entity) {
                self.orders.push_back(PendingInput::Ability(command));
            }
            return true;
        }
        let all = self.owned_selected(false);
        if !all.is_empty() && self.owned_selected(true).len() == all.len() {
            self.issue_target(camera, TargetMode::Rally, false)
        } else {
            self.issue_move(camera)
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
                self.world_pressed.is_some() || self.sidebar_pressed.is_some(),
            )
        {
            return;
        }
        if self.sidebar_input(button, state) {
            if button == MouseButton::Right && state == ElementState::Released {
                self.right_pressed = None;
                self.pan = None;
            }
            return;
        }
        let Some(camera) = self.camera else {
            return;
        };
        let target = self.sidebar.as_ref().and_then(|sidebar| sidebar.target);
        let preview = self
            .sidebar
            .as_ref()
            .is_some_and(|sidebar| sidebar.preview.is_some());
        match (button, state) {
            (MouseButton::Left, ElementState::Pressed) => {
                self.world_pressed = target
                    .map(WorldPress::Target)
                    .or_else(|| self.tactical_mode.map(WorldPress::Tactical))
                    .or_else(|| self.target_mode.map(WorldPress::Control))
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
                    WorldPress::Tactical(role) => {
                        if self.tactical_mode == Some(role)
                            && let Some(entity) = self.pick_entity(&camera)
                            && let Some(sidebar) = &mut self.sidebar
                            && let Some(command) =
                                sidebar.tactical_ability(&self.session.host, entity, role)
                        {
                            self.orders.push_back(PendingInput::Ability(command));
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
                    match ordinary_click(
                        self.right_click_orders,
                        false,
                        self.shift,
                        self.pick_entity(&camera).is_some(),
                        self.patrol.is_some(),
                    ) {
                        OrdinaryClick::Context | OrdinaryClick::Patrol
                            if self.shift && !self.selected.is_empty() =>
                        {
                            self.issue_move(&camera);
                            return;
                        }
                        OrdinaryClick::Context | OrdinaryClick::Patrol
                            if self.context_order(&camera) =>
                        {
                            return;
                        }
                        _ => {}
                    }
                }
                let found = select_visible(
                    &camera,
                    &self.terrain_index,
                    &self.frame.entities,
                    &self.visuals.sprites,
                    start,
                    self.cursor,
                );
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
                if target.is_some() || preview || self.tactical_mode.is_some() {
                    self.key(KeyCode::Escape);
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
                        match ordinary_click(
                            true,
                            true,
                            self.shift,
                            self.pick_entity(&camera).is_some(),
                            self.patrol.is_some(),
                        ) {
                            OrdinaryClick::Context | OrdinaryClick::Patrol if self.shift => {
                                self.issue_move(&camera);
                            }
                            OrdinaryClick::Context | OrdinaryClick::Patrol => {
                                self.context_order(&camera);
                            }
                            _ => {}
                        }
                    }
                } else {
                    if self.patrol.is_some() {
                        self.key(KeyCode::Escape);
                    } else {
                        self.selected.clear();
                    }
                }
            }
            _ => {}
        }
    }
    pub(super) fn key(&mut self, code: KeyCode) {
        let group = match code {
            KeyCode::Digit1 => Some(0),
            KeyCode::Digit2 => Some(1),
            KeyCode::Digit3 => Some(2),
            KeyCode::Digit4 => Some(3),
            KeyCode::Digit5 => Some(4),
            KeyCode::Digit6 => Some(5),
            KeyCode::Digit7 => Some(6),
            KeyCode::Digit8 => Some(7),
            KeyCode::Digit9 => Some(8),
            KeyCode::Digit0 => Some(9),
            _ => None,
        };
        if let Some(group) = group {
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
            KeyCode::KeyG => {
                let entities = self.movable_selected();
                if let Some(command) = guard_here(entities) {
                    self.orders.push_back(PendingInput::Ability(command));
                }
            }
            KeyCode::KeyD => {
                self.tactical_selected(engine_client::sidebar::TacticalAbility::Deploy)
            }
            KeyCode::KeyK | KeyCode::KeyL => {
                let role = if code == KeyCode::KeyK {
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
            KeyCode::KeyQ | KeyCode::KeyW | KeyCode::KeyE | KeyCode::KeyR => {
                use engine_client::sidebar::TacticalTab;
                let tab = match code {
                    KeyCode::KeyQ => TacticalTab::Structure,
                    KeyCode::KeyW => TacticalTab::Defense,
                    KeyCode::KeyE => TacticalTab::Infantry,
                    _ => TacticalTab::Unit,
                };
                if let Some(sidebar) = &mut self.sidebar
                    && !sidebar.cast_active()
                    && sidebar.preview.is_none()
                {
                    sidebar.select_tactical_tab(tab);
                }
            }
            KeyCode::KeyS => {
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
            KeyCode::KeyZ => {
                self.target_mode = None;
                if self.patrol.is_some() {
                    self.finish_patrol(false);
                } else {
                    self.patrol = Some(Vec::new());
                }
            }
            KeyCode::Escape => {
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
            KeyCode::Enter => {
                self.finish_patrol(self.shift);
            }
            KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                if let Some(camera) = &mut self.camera {
                    let d = 80.0 / camera.zoom;
                    match code {
                        KeyCode::ArrowUp => camera.center[1] -= d,
                        KeyCode::ArrowDown => camera.center[1] += d,
                        KeyCode::ArrowLeft => camera.center[0] -= d,
                        _ => camera.center[0] += d,
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn owned_selected(&self, factories_only: bool) -> Vec<EntityId> {
        let sim = self.session.host.sim();
        self.selected
            .iter()
            .filter_map(|handle| EntityId::from_wire(handle.0))
            .filter(|&id| {
                if sim.owner(id) != Some(LOCAL_HOUSE) || sim.position(id).is_none() {
                    return false;
                }
                if !factories_only {
                    return true;
                }
                if sim.is_blueprint_pending(id) == Some(true) {
                    return false;
                }
                sim.template(id)
                    .and_then(|template| {
                        self.session
                            .host
                            .rules()
                            .templates()
                            .get(template.0 as usize)
                    })
                    .is_some_and(|def| {
                        def.abilities.iter().any(|ability| {
                            self.session
                                .host
                                .rules()
                                .abilities
                                .get(ability.0 as usize)
                                .is_some_and(|def| def.queue_manager.is_some())
                        })
                    })
            })
            .collect()
    }

    fn movable_selected(&self) -> Vec<EntityId> {
        let host = &self.session.host;
        self.owned_selected(false)
            .into_iter()
            .filter(|&entity| {
                host.sim()
                    .template(entity)
                    .and_then(|template| host.rules().templates().get(template.0 as usize))
                    .and_then(|def| def.locomotor)
                    .and_then(|id| host.rules().locomotors.get(id.0 as usize))
                    .is_some_and(|def| def.mode == Some(engine_schema::LocomotorMode::GroundTrack))
            })
            .collect()
    }

    pub(super) fn issue_target(&mut self, camera: &Camera, mode: TargetMode, append: bool) -> bool {
        let mut entities = match mode {
            TargetMode::Guard | TargetMode::AttackMove => self.movable_selected(),
            _ => self.owned_selected(mode == TargetMode::Rally),
        };
        if mode == TargetMode::ForceAttack {
            entities.retain(|&id| {
                self.session
                    .host
                    .sim()
                    .template(id)
                    .and_then(|template| {
                        self.session
                            .host
                            .rules()
                            .templates()
                            .get(template.0 as usize)
                    })
                    .is_some_and(|def| !def.weapon_slots.is_empty())
            });
        }
        let entity = if mode == TargetMode::ForceAttack {
            select_visible(
                camera,
                &self.terrain_index,
                &self.frame.entities,
                &self.visuals.sprites,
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
        self.order_rejected = false;
        true
    }
}

#[cfg(test)]
#[path = "window_controls/tests.rs"]
mod tests;
