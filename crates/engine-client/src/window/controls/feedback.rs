// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Transient local feedback, deliberately outside the simulation state.
use super::*;
use std::time::{Duration, Instant};

mod pointer;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CursorKind {
    Select,
    Move,
    Blocked,
    Attack,
    ForceAttack,
    AttackMove,
    Guard,
    Gather,
    Rally,
    Deploy,
    NoDeploy,
    Tool,
    Skill,
}
impl CursorKind {
    pub(super) fn for_tactical(action: crate::sidebar::TacticalAbility) -> Self {
        match action {
            crate::sidebar::TacticalAbility::Deploy
            | crate::sidebar::TacticalAbility::ClickSelf => Self::Deploy,
            crate::sidebar::TacticalAbility::PickSelf(_) => Self::Tool,
        }
    }
}

#[derive(Default)]
pub struct ControlFeedback {
    pub(in crate::window) pointer: Option<super::dispatch::Pointer>,
    pub(in crate::window) zoom: Option<super::camera::Zoom>,
    pub(in crate::window) comms: super::comms::Feedback,
    pub(super) navigation: super::navigation::Navigation,
    pub(in crate::window) type_key: super::selection::groups::TypeKey,
    pub flash: Option<([f32; 2], CursorKind, Instant)>,
    pub(in crate::window) tactical: super::tactical::Feedback,
    pub events: EventHistory,
    pub bookmarks: [Option<[f32; 2]>; 4],
    pub follow: Option<Handle>,
    pub diplomacy: bool,
    pub confirm_exit: bool,
}

impl ControlFeedback {
    pub(crate) fn flash(&mut self, point: [f32; 2], kind: CursorKind) {
        self.flash = Some((point, kind, Instant::now()));
    }
}

/// Match the ordinary context command and its cursor using exactly the same facts.
pub(super) fn classify_context(
    selected: bool,
    entity: Option<crate::session::input::InputRelation>,
    armed: bool,
    movable: bool,
    factories_only: bool,
    walkable: bool,
) -> CursorKind {
    use crate::session::input::InputRelation;
    if !selected {
        CursorKind::Select
    } else if entity == Some(InputRelation::Enemy) {
        if armed {
            CursorKind::Attack
        } else {
            CursorKind::Blocked
        }
    } else if entity.is_some() {
        CursorKind::Select
    } else if !walkable {
        CursorKind::Blocked
    } else if factories_only {
        CursorKind::Rally
    } else if movable {
        CursorKind::Move
    } else {
        CursorKind::Blocked
    }
}

pub(super) fn placement_valid(target_valid: bool, footprint_valid: bool) -> bool {
    target_valid && footprint_valid
}

impl super::super::App {
    pub(crate) fn context_ability(
        &self,
        target: EntityId,
    ) -> Option<(EntityId, engine_schema::AbilityId)> {
        let host = &self.session.host;
        self.selected.iter().find_map(|handle| {
            let caster = EntityId::from_wire(handle.0)?;
            let ability = host.sim().context_cast(LOCAL_HOUSE, caster, target)?;
            let dispatch = host.rules().abilities[ability.0 as usize]
                .activation
                .dispatch;
            (self.selected.len() == 1 || dispatch.is_some()).then_some((caster, ability))
        })
    }
    pub(super) fn self_click_role(&self, entity: EntityId) -> crate::sidebar::TacticalAbility {
        use crate::sidebar::TacticalAbility;
        if self.sidebar.as_ref().is_some_and(|sidebar| {
            sidebar.mounts_tactical_ability(&self.session.host, entity, TacticalAbility::ClickSelf)
        }) {
            TacticalAbility::ClickSelf
        } else {
            TacticalAbility::Deploy
        }
    }
    pub(crate) fn context_cursor(&self, camera: &Camera, picked: Option<EntityId>) -> CursorKind {
        if self.controls.type_key.active()
            && self.target_mode.is_none()
            && self.tactical_mode.is_none()
            && self.canvas_cast.prompt(&self.session.host).is_none()
            && self.sidebar.as_ref().is_none_or(|s| s.preview.is_none())
        {
            return CursorKind::Select;
        }
        use crate::sidebar::TacticalAbility;
        // World and radar callers have already admitted the pointer through their viewport.
        let target = self.canvas_cast.prompt(&self.session.host);
        let target_valid = target.is_some_and(|target| match target.input {
            engine_schema::CastInput::Entity => picked.is_some(),
            engine_schema::CastInput::Cell => {
                self.terrain_index.pick_cell(camera, self.cursor).is_some()
            }
        });
        if let Some(sidebar) = &self.sidebar
            && sidebar.preview.is_some()
        {
            let cells = sidebar.footprint(
                &self.session.host,
                &self.terrain_index,
                self.terrain_index.pick_cell(camera, self.cursor),
            );
            return if placement_valid(
                target_valid,
                !cells.is_empty() && cells.iter().all(|cell| cell.valid),
            ) {
                CursorKind::Skill
            } else {
                CursorKind::Blocked
            };
        }
        if target.is_some() {
            return if target_valid {
                CursorKind::Skill
            } else {
                CursorKind::Blocked
            };
        }
        if let Some(role) = self.tactical_mode {
            if !picked.is_some_and(|entity| {
                self.sidebar.as_ref().is_some_and(|sidebar| {
                    sidebar.can_tactical_ability(&self.session.host, entity, role)
                })
            }) {
                return CursorKind::Blocked;
            }
            return CursorKind::for_tactical(role);
        }
        let mode = self.target_mode.or_else(|| match self.pointer_chord() {
            Some(Chord::Order(mode)) => Some(mode),
            _ => None,
        });
        if self.selected.is_empty() && mode != Some(TargetMode::Beacon) {
            return if mode.is_some()
                || matches!(self.pointer_chord(), Some(Chord::ForceMove))
                || self.patrol.is_some()
            {
                CursorKind::Blocked
            } else {
                CursorKind::Select
            };
        }
        let Some(input) = self.session.host.input_frame(&self.frame, LOCAL_HOUSE) else {
            return CursorKind::Blocked;
        };
        let picked = picked.map(|id| Handle(id.to_wire()));
        let summary = input.selection_summary(&self.selected, picked);
        if let Some(mode) = mode {
            let capable = match mode {
                TargetMode::Beacon => self.can_place_beacon(),
                TargetMode::Guard => summary.ground_movable,
                TargetMode::AttackMove => summary.movable,
                TargetMode::Rally => summary.factory,
                TargetMode::ForceAttack => summary.force_fire,
            };
            let valid_target = match mode {
                TargetMode::Beacon => self.terrain_index.pick_cell(camera, self.cursor).is_some(),
                TargetMode::AttackMove => self.pick_flat_movement_target(camera, summary).is_some(),
                TargetMode::ForceAttack => {
                    picked.is_some() || self.pick_force_attack_target(camera).is_some()
                }
                _ => self
                    .terrain_index
                    .pick_walkable(camera, self.cursor)
                    .is_some(),
            };
            if !capable || !valid_target {
                return CursorKind::Blocked;
            }
            return match mode {
                TargetMode::AttackMove => CursorKind::AttackMove,
                TargetMode::Guard => CursorKind::Guard,
                TargetMode::ForceAttack => CursorKind::ForceAttack,
                TargetMode::Rally => CursorKind::Rally,
                TargetMode::Beacon => CursorKind::Skill,
            };
        }
        if matches!(self.pointer_chord(), Some(Chord::ForceMove)) {
            return if self.pick_movement_target(camera, summary).is_some() {
                CursorKind::Move
            } else {
                CursorKind::Blocked
            };
        }
        if self.patrol.is_some() {
            return if self.pick_flat_movement_target(camera, summary).is_some() {
                CursorKind::Move
            } else {
                CursorKind::Blocked
            };
        }
        if let Some(handle) = picked
            && !self.shift
            && self.selected.contains(&handle)
            && let Some(entity) = EntityId::from_wire(handle.0)
            && let Some(sidebar) = &self.sidebar
        {
            let role = self.self_click_role(entity);
            if sidebar.can_tactical_ability(&self.session.host, entity, role) {
                return CursorKind::Deploy;
            }
            if role == TacticalAbility::ClickSelf {
                return CursorKind::Select;
            }
            if sidebar.mounts_tactical_ability(&self.session.host, entity, role) {
                return CursorKind::NoDeploy;
            }
        }
        if self.shift && picked.is_some() {
            return CursorKind::Select;
        }
        if picked
            .and_then(|id| EntityId::from_wire(id.0))
            .and_then(|id| self.context_ability(id))
            .is_some()
        {
            return CursorKind::Skill;
        }
        if summary.movable
            && let Some(depot) = picked.and_then(|h| EntityId::from_wire(h.0))
            && self.session.host.sim().owner(depot) == Some(LOCAL_HOUSE)
            && self
                .selected
                .iter()
                .filter_map(|h| EntityId::from_wire(h.0))
                .any(|worker| {
                    self.session
                        .host
                        .sim()
                        .delivery_resource(worker, depot)
                        .is_some()
                })
        {
            return CursorKind::Gather;
        }
        let kind = classify_context(
            summary.selected,
            summary.hovered,
            summary.armed,
            summary.movable,
            summary.factories_only,
            if summary.factories_only {
                self.terrain_index
                    .pick_walkable(camera, self.cursor)
                    .is_some()
            } else {
                self.pick_movement_target(camera, summary).is_some()
            },
        );
        if kind == CursorKind::Move
            && !self.shift
            && picked.is_none()
            && let Some((x, y)) = self.terrain_index.pick_walkable(camera, self.cursor)
            && gatherers(
                &self.session.host,
                self.selected
                    .iter()
                    .filter_map(|h| EntityId::from_wire(h.0)),
                CellCoord { x, y },
            )
            .any(|(_, mut ids)| ids.next().is_some())
        {
            return CursorKind::Gather;
        }
        kind
    }
}

#[derive(Default)]
pub struct EventHistory {
    last_offscreen_hit: Option<u64>,
    // Suppression can outlive the visible pulse; categories have different lifetimes.
    recent: std::collections::VecDeque<(u64, super::super::display::Alert, [i32; 2])>,
    points: std::collections::VecDeque<[f32; 2]>,
    last: Option<Instant>,
    index: usize,
}
impl EventHistory {
    /// One clock for the viewport-independent radio message and its radar ping.
    pub(in crate::window) fn accept_offscreen_hit(
        &mut self,
        tick: u64,
        interval: u64,
        screen: [f32; 2],
        rect: [f32; 4],
    ) -> bool {
        let [x, y] = screen;
        let [left, top, right, bottom] = rect;
        if interval == 0
            || (left <= x && x < right && top <= y && y < bottom)
            || self
                .last_offscreen_hit
                .and_then(|last| tick.checked_sub(last))
                .is_some_and(|age| age < interval)
        {
            return false;
        }
        self.last_offscreen_hit = Some(tick);
        true
    }

    pub(in crate::window) fn accept(
        &mut self,
        tick: u64,
        class: super::super::display::Alert,
        cell: [i32; 2],
        ttl: u64,
        radius: u16,
    ) -> bool {
        if ttl == 0 || radius == 0 {
            return true;
        }
        // Expiry order differs from insertion order when alerts have different TTLs.
        self.recent.retain(|&(until, _, _)| until > tick);
        if self.recent.iter().any(|&(_, other, [x, y])| {
            other == class
                && (i128::from(x) - i128::from(cell[0])).pow(2)
                    + (i128::from(y) - i128::from(cell[1])).pow(2)
                    < i128::from(radius).pow(2)
        }) {
            return false;
        }
        if self.recent.len() == 128 {
            self.recent.pop_front();
        }
        self.recent
            .push_back((tick.saturating_add(ttl), class, cell));
        true
    }
    pub fn push(&mut self, p: [f32; 2]) {
        if self.points.len() == 8 {
            self.points.pop_back();
        }
        self.points.push_front(p);
        self.last = None;
    }
    pub fn cycle(&mut self, now: Instant) -> Option<[f32; 2]> {
        if self.points.is_empty() {
            return None;
        }
        self.index = if self
            .last
            .replace(now)
            .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(1600))
        {
            (self.index + 1) % self.points.len()
        } else {
            0
        };
        self.points.get(self.index).copied()
    }
}
#[test]
fn events_only_suppress_nearby_matching_classes_during_the_window() {
    use super::super::display::Alert;
    let mut h = EventHistory::default();
    assert!(h.accept(1, Alert::Base, [0, 0], 400, 8));
    assert!(h.accept(1, Alert::Collector, [0, 0], 400, 8));
    assert!(!h.accept(400, Alert::Base, [7, 0], 400, 8));
    assert!(h.accept(400, Alert::Base, [8, 0], 400, 8));
    assert!(h.accept(401, Alert::Base, [0, 0], 400, 8));
    // A shorter-lived event cannot expire an older long-lived one.
    let mut h = EventHistory::default();
    assert!(h.accept(1, Alert::Base, [0, 0], 600, 8));
    assert!(h.accept(2, Alert::Detected, [0, 0], 400, 6));
    assert!(h.accept(402, Alert::Detected, [0, 0], 400, 6));
    assert!(!h.accept(600, Alert::Base, [0, 0], 600, 8));
    assert!(h.accept(601, Alert::Base, [0, 0], 600, 8));
}
#[test]
fn event_history_wrap_and_timeout() {
    let mut h = EventHistory::default();
    let t = Instant::now();
    for i in 0..9 {
        h.push([i as f32, 0.]);
    }
    for i in (1..=8).rev() {
        assert_eq!(h.cycle(t).unwrap()[0], i as f32)
    }
    assert_eq!(h.cycle(t + Duration::from_millis(1599)).unwrap()[0], 8.);
    assert_eq!(h.cycle(t + Duration::from_millis(3199)).unwrap()[0], 8.);
}

#[test]
fn offscreen_hit_uses_the_tactical_viewport_and_one_independent_timer() {
    let mut history = EventHistory::default();
    let rect = [0., 10., 320., 240.];
    for (at, interval, position, accepted) in [
        (0, 150, [0., 10.], false),
        (1, 150, [319., 239.], false),
        (2, 0, [320., 240.], false),
        (3, 150, [320., 239.], true),
        (3, 150, [40., 0.], false),
        (152, 150, [160., 241.], false),
        (153, 150, [-1., 80.], true),
    ] {
        assert_eq!(
            history.accept_offscreen_hit(at, interval, position, rect),
            accepted
        );
    }
}
