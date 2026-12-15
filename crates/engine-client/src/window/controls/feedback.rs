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
            crate::sidebar::TacticalAbility::Deploy => Self::Deploy,
            crate::sidebar::TacticalAbility::PickSelf(_) => Self::Tool,
        }
    }
}

#[derive(Default)]
pub struct ControlFeedback {
    pub(super) last_click: Option<(Handle, Instant)>,
    pub(super) navigation: super::navigation::Navigation,
    pub(super) last_type: Option<u32>,
    pub flash: Option<([f32; 2], CursorKind, Instant)>,
    pub(in crate::window) tactical: super::tactical::Feedback,
    pub events: EventHistory,
    pub bookmarks: [Option<[f32; 2]>; 4],
    pub follow: Option<Handle>,
    pub diplomacy: bool,
    pub confirm_exit: bool,
}

impl ControlFeedback {
    pub(super) fn double_click(&mut self, entity: Handle, now: Instant) -> bool {
        let double = self.last_click.is_some_and(|(previous, at)| {
            previous == entity && now.saturating_duration_since(at) <= Duration::from_millis(400)
        });
        self.last_click = if double { None } else { Some((entity, now)) };
        double
    }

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
    pub(crate) fn approach_input(
        &self,
        target: EntityId,
    ) -> Option<(EntityId, engine_schema::AbilityId)> {
        if self.selected.len() != 1 {
            return None;
        }
        let handle = self.selected.first()?;
        let caster = EntityId::from_wire(handle.0)?;
        let ability = self
            .session
            .host
            .sim()
            .context_cast(LOCAL_HOUSE, caster, target)?;
        Some((caster, ability))
    }
    pub(crate) fn context_cursor(&self, camera: &Camera, picked: Option<EntityId>) -> CursorKind {
        use crate::sidebar::TacticalAbility;
        // World and radar callers have already admitted the pointer through their viewport.
        let target = self.canvas_cast.current(&self.session.host);
        let target_valid = target.is_some_and(|target| {
            target.is_current(&self.session.host)
                && match target.input {
                    engine_schema::CastInput::Entity => picked.is_some(),
                    engine_schema::CastInput::Cell => {
                        self.terrain_index.pick_cell(camera, self.cursor).is_some()
                    }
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
        let mode =
            self.target_mode
                .or_else(|| match click_chord(self.control, self.shift, self.alt) {
                    Some(Chord::Order(mode)) => Some(mode),
                    _ => None,
                });
        if self.selected.is_empty() {
            return if mode.is_some()
                || matches!(
                    click_chord(self.control, self.shift, self.alt),
                    Some(Chord::ForceMove)
                )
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
                TargetMode::Guard | TargetMode::AttackMove => summary.ground_movable,
                TargetMode::Rally => summary.factory,
                TargetMode::ForceAttack => summary.force_fire,
            };
            let valid_target = match mode {
                TargetMode::ForceAttack => {
                    picked.is_some() || self.terrain_index.pick_cell(camera, self.cursor).is_some()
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
            };
        }
        if matches!(
            click_chord(self.control, self.shift, self.alt),
            Some(Chord::ForceMove)
        ) {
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
            if sidebar.can_tactical_ability(&self.session.host, entity, TacticalAbility::Deploy) {
                return CursorKind::Deploy;
            }
            if sidebar.mounts_tactical_ability(&self.session.host, entity, TacticalAbility::Deploy)
            {
                return CursorKind::NoDeploy;
            }
        }
        if self.shift && picked.is_some() {
            return CursorKind::Select;
        }
        if picked
            .and_then(|id| EntityId::from_wire(id.0))
            .and_then(|id| self.approach_input(id))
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
    recent: std::collections::VecDeque<(u64, super::super::display::Alert, [i32; 2])>,
    points: std::collections::VecDeque<[f32; 2]>,
    last: Option<Instant>,
    index: usize,
}
impl EventHistory {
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
        while self
            .recent
            .front()
            .is_some_and(|&(at, _, _)| tick.checked_sub(at).is_none_or(|age| age >= ttl))
        {
            self.recent.pop_front();
        }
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
        self.recent.push_back((tick, class, cell));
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
