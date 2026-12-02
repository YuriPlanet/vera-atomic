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
use winit::keyboard::KeyCode;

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
                target: cell?,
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
    groups: [BTreeSet<Handle>; 9],
}
impl Default for ControlGroups {
    fn default() -> Self {
        Self {
            groups: std::array::from_fn(|_| BTreeSet::new()),
        }
    }
}
impl ControlGroups {
    pub fn apply(
        &mut self,
        index: usize,
        assign: bool,
        selected: &mut BTreeSet<Handle>,
        valid: impl Fn(Handle) -> bool,
    ) {
        let Some(group) = self.groups.get_mut(index) else {
            return;
        };
        if assign {
            *group = selected.iter().copied().filter(|&id| valid(id)).collect();
        } else {
            group.retain(|&id| valid(id));
            *selected = group.clone();
        }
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
            text: "A ATTACK MOVE  S STOP  G GUARD  F FORCE  R RALLY  P PATROL".into(),
            color,
            scale: 1,
        },
        SidebarDraw::Text {
            origin: [4.0, 11.0],
            text: "CTRL CLICK FORCE  ALT RIGHT MOVE  SHIFT APPEND  CTRL 1-9 GROUP".into(),
            color,
            scale: 1,
        },
    ];
    append_sidebar(geometry, camera, &draws);
}

impl super::App {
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
            _ => None,
        };
        if let Some(group) = group {
            let sim = self.session.host.sim();
            self.groups
                .apply(group, self.control, &mut self.selected, |handle| {
                    EntityId::from_wire(handle.0).is_some_and(|id| {
                        sim.owner(id) == Some(LOCAL_HOUSE) && sim.position(id).is_some()
                    })
                });
            return;
        }
        match code {
            KeyCode::KeyA => self.arm_target(TargetMode::AttackMove),
            KeyCode::KeyG => self.arm_target(TargetMode::Guard),
            KeyCode::KeyF => self.arm_target(TargetMode::ForceAttack),
            KeyCode::KeyR => self.arm_target(TargetMode::Rally),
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
            KeyCode::KeyP => {
                self.target_mode = None;
                self.patrol = Some(Vec::new());
            }
            KeyCode::Escape => {
                self.patrol = None;
                self.target_mode = None;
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
                if let Some(points) = self.patrol.take()
                    && !self.selected.is_empty()
                    && points.len() >= 2
                {
                    self.orders.push_back(PendingInput::Map(Order::Patrol {
                        entities: self.selected.iter().copied().collect(),
                        points,
                        append: self.shift,
                    }));
                }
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

    pub(super) fn arm_target(&mut self, mode: TargetMode) {
        if self.sidebar.as_ref().is_some_and(|sidebar| {
            sidebar.cast_active() || sidebar.target.is_some() || sidebar.preview.is_some()
        }) {
            return;
        }
        self.patrol = None;
        self.target_mode = Some(mode);
    }

    pub(super) fn issue_target(&mut self, camera: &Camera, mode: TargetMode) -> bool {
        let mut entities = self.owned_selected(mode == TargetMode::Rally);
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
        let Some(command) = mode.command(LOCAL_HOUSE, entities, cell, entity, self.shift) else {
            self.order_rejected = true;
            return false;
        };
        self.orders.push_back(PendingInput::Ability(command));
        self.order_rejected = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_prune_stale_and_foreign_handles_on_recall() {
        let mut groups = ControlGroups::default();
        let mut selected = BTreeSet::from([Handle(1), Handle(2), Handle(3)]);
        groups.apply(0, true, &mut selected, |_| true);
        selected.clear();
        groups.apply(0, false, &mut selected, |id| id == Handle(2));
        assert_eq!(selected, BTreeSet::from([Handle(2)]));
        groups.apply(0, false, &mut selected, |_| true);
        assert_eq!(selected, BTreeSet::from([Handle(2)]));
    }
    #[test]
    fn empty_targeted_group_never_emits_a_command() {
        assert!(
            TargetMode::Guard
                .command(
                    HouseId(0),
                    vec![],
                    Some(CellCoord { x: 0, y: 0 }),
                    None,
                    false
                )
                .is_none()
        );
    }
    #[test]
    fn targeted_orders_preserve_entity_cell_and_append() {
        let shooter = EntityId::from_wire(1).unwrap();
        let target = EntityId::from_wire(2).unwrap();
        let cell = CellCoord { x: 3, y: 4 };
        assert!(
            matches!(TargetMode::AttackMove.command(HouseId(0), vec![shooter], Some(cell), None, true),
            Some(Command::AttackMove { target, append: true, .. }) if target == cell)
        );
        assert!(
            matches!(TargetMode::ForceAttack.command(HouseId(0), vec![shooter], None, Some(target), false),
            Some(Command::ForceAttack { target: AbilityTarget::Entity(id), .. }) if id == target)
        );
        assert!(
            matches!(TargetMode::ForceAttack.command(HouseId(0), vec![shooter], Some(cell), None, false),
            Some(Command::ForceAttack { target: AbilityTarget::Cell(pos), .. }) if pos == cell)
        );
        assert!(
            TargetMode::ForceAttack
                .command(HouseId(0), vec![shooter], None, None, false)
                .is_none()
        );
    }
}
