// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The hover hint follows the same command path as a click. No orders are issued here.
use super::*;
use crate::{sidebar::TacticalAbility, visuals::CursorState as State};

fn edge(direction: [f32; 2]) -> Option<State> {
    Some(match direction {
        [0., -1.] => State::ScrollN,
        [1., -1.] => State::ScrollNE,
        [1., 0.] => State::ScrollE,
        [1., 1.] => State::ScrollSE,
        [0., 1.] => State::ScrollS,
        [-1., 1.] => State::ScrollSW,
        [-1., 0.] => State::ScrollW,
        [-1., -1.] => State::ScrollNW,
        _ => return None,
    })
}

fn resolve(
    kind: CursorKind,
    picked: bool,
    tool: Option<TacticalAbility>,
    cast: Option<State>,
) -> State {
    match kind {
        CursorKind::Select if !picked => State::Default,
        CursorKind::Select => State::Select,
        CursorKind::Move => State::Move,
        CursorKind::Gather if picked => State::Enter,
        CursorKind::Gather => State::Gather,
        CursorKind::Blocked => match tool {
            Some(TacticalAbility::Deploy) => State::NoDeploy,
            Some(TacticalAbility::Repair) => State::NoRepair,
            Some(TacticalAbility::Sell) => State::NoSell,
            None => State::NoMove,
        },
        CursorKind::Attack => State::Attack,
        CursorKind::ForceAttack => State::ForceAttack,
        CursorKind::AttackMove => State::AttackMove,
        CursorKind::Guard => State::Guard,
        CursorKind::Rally => State::Rally,
        CursorKind::Deploy => State::Deploy,
        CursorKind::NoDeploy => State::NoDeploy,
        CursorKind::Repair => State::Repair,
        CursorKind::Sell => State::Sell,
        CursorKind::Skill => cast.unwrap_or(State::Default),
    }
}

impl crate::window::App {
    pub(crate) fn pointer_state(
        &self,
        camera: &Camera,
        picked: Option<EntityId>,
        over_world: bool,
    ) -> State {
        if self.canvas.modal() {
            return State::Default;
        }
        if let Some(state) = edge(self.edge_scroll_direction()) {
            return state;
        }
        let radar;
        let (camera, picked) = if over_world {
            (camera, picked)
        } else if !self.dragging_minimap
            && let Some(c) = self
                .canvas
                .presented_hit(self.cursor)
                .and_then(|id| self.radar_camera(id))
        {
            radar = c;
            (&radar, self.pick_entity(&radar))
        } else {
            return State::Default;
        };
        let kind = self.context_cursor(camera, picked);
        let target = self.canvas_cast.current(&self.session.host);
        let cast = target
            .map(|t| t.ability)
            .or_else(|| self.approach_input(picked?).map(|(_, ability)| ability))
            .and_then(|id| self.visuals.config()?.ability_cursor(id));
        let tool = if target.is_some() || self.sidebar.as_ref().is_some_and(|s| s.preview.is_some())
        {
            None
        } else {
            self.tactical_mode
        };
        resolve(kind, picked.is_some(), tool, cast)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_tracks_edge_scroll_in_all_octants() {
        use State::*;
        for (point, state) in [
            ([50., 0.], ScrollN),
            ([99., 0.], ScrollNE),
            ([99., 50.], ScrollE),
            ([99., 99.], ScrollSE),
            ([50., 99.], ScrollS),
            ([0., 99.], ScrollSW),
            ([0., 50.], ScrollW),
            ([0., 0.], ScrollNW),
        ] {
            assert_eq!(
                edge(crate::presentation::timing::edge_direction(
                    point, [100.; 2]
                )),
                Some(state)
            );
        }
        assert_eq!(edge([0., 0.]), None);
    }
    #[test]
    fn active_target_precedes_tools_and_empty_ground_is_not_selection() {
        assert_eq!(resolve(CursorKind::Gather, true, None, None), State::Enter);
        assert_eq!(
            resolve(CursorKind::Gather, false, None, None),
            State::Gather
        );
        for cursor in [State::Capture, State::Enter, State::Repair] {
            assert_eq!(
                resolve(
                    CursorKind::Skill,
                    true,
                    Some(TacticalAbility::Sell),
                    Some(cursor)
                ),
                cursor
            );
        }
        assert_eq!(
            resolve(CursorKind::Select, false, None, None),
            State::Default
        );
        assert_eq!(resolve(CursorKind::Select, true, None, None), State::Select);
        assert_eq!(
            resolve(
                CursorKind::Blocked,
                true,
                Some(TacticalAbility::Deploy),
                None
            ),
            State::NoDeploy
        );
        assert_eq!(
            resolve(CursorKind::Blocked, false, None, None),
            State::NoMove
        );
    }
}
