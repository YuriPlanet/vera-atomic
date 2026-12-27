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
    tool: Option<(State, State)>,
    cast: Option<State>,
) -> State {
    match kind {
        CursorKind::Select if !picked => State::Default,
        CursorKind::Select => State::Select,
        CursorKind::Move => State::Move,
        CursorKind::Gather if picked => State::Enter,
        CursorKind::Gather => State::Gather,
        CursorKind::Blocked => {
            cast.unwrap_or_else(|| tool.map_or(State::NoMove, |(_, denied)| denied))
        }
        CursorKind::Attack => State::Attack,
        CursorKind::ForceAttack => State::ForceAttack,
        CursorKind::AttackMove => State::AttackMove,
        CursorKind::Guard => State::Guard,
        CursorKind::Rally => State::Rally,
        CursorKind::Deploy => cast.unwrap_or(State::Deploy),
        CursorKind::NoDeploy => State::NoDeploy,
        CursorKind::Tool => tool.map_or(State::Default, |(valid, _)| valid),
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
        let dir = self.edge_scroll_direction();
        if let Some(state) = edge(dir) {
            if let (Some(bounds), Some(layout)) = (self.camera_bounds, self.hud_layout()) {
                let mut next = *camera;
                next.center[0] += dir[0];
                next.center[1] += dir[1];
                bounds.clamp(&mut next, layout.tactical);
                if next.center == camera.center {
                    return match state {
                        State::ScrollN => State::BlockedN,
                        State::ScrollNE => State::BlockedNE,
                        State::ScrollE => State::BlockedE,
                        State::ScrollSE => State::BlockedSE,
                        State::ScrollS => State::BlockedS,
                        State::ScrollSW => State::BlockedSW,
                        State::ScrollW => State::BlockedW,
                        State::ScrollNW => State::BlockedNW,
                        _ => state,
                    };
                }
            }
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
        let target = self.canvas_cast.prompt(&self.session.host);
        let Some(config) = self.visuals.config() else {
            return State::Default;
        };
        let cursors = &config.cursors;
        let tool = if target.is_some() || self.sidebar.as_ref().is_some_and(|s| s.preview.is_some())
        {
            None
        } else {
            self.tactical_mode.and_then(|mode| {
                let TacticalAbility::PickSelf(name) = mode else {
                    return None;
                };
                let (id, _) = self.sidebar.as_ref()?.tool(name)?;
                Some((
                    config.ability_cursor(id).unwrap_or(State::Default),
                    cursors.denied.get(&id.0).copied().unwrap_or(State::NoMove),
                ))
            })
        };
        let cast = match kind {
            CursorKind::Blocked => target.and_then(|p| cursors.denied.get(&p.ability.0).copied()),
            CursorKind::Skill
                if target.is_none() && self.target_mode == Some(TargetMode::Beacon) =>
            {
                Some(State::Beacon)
            }
            CursorKind::Skill => target
                .map(|p| p.ability)
                .or_else(|| self.context_ability(picked?).map(|(_, id)| id))
                .and_then(|id| config.ability_cursor(id)),
            CursorKind::Deploy => picked
                .and_then(|id| {
                    self.sidebar.as_ref()?.available_tactical_ability(
                        &self.session.host,
                        id,
                        TacticalAbility::Deploy,
                    )
                })
                .and_then(|id| config.ability_cursor(id)),
            _ => None,
        };
        let interactive = picked.is_some_and(|id| {
            kind != CursorKind::Select
                || self
                    .frame
                    .entities
                    .iter()
                    .any(|e| e.handle.0 == id.to_wire() && e.identity.display_house().is_some())
        });
        let mut state = resolve(kind, interactive, tool, cast);
        let configured = |s| cursors.clips.contains_key(&s);
        if matches!(kind, CursorKind::Attack | CursorKind::ForceAttack)
            && self.selected.len() == 1
            && let Some(actor) = self.selected.first().and_then(|h| EntityId::from_wire(h.0))
            && let Some(destination) = picked
                .map(AbilityTarget::Entity)
                .or_else(|| self.pick_force_attack_target(camera))
            && let Some((ability, near)) = self.session.host.sim().preview_order_weapon(
                LOCAL_HOUSE,
                actor,
                destination,
                kind == CursorKind::ForceAttack,
            )
        {
            if let Some(art) = config.ability_cursor(ability) {
                state = art;
            } else if !near && configured(State::AttackFar) {
                state = State::AttackFar;
            }
        }
        if !over_world {
            if let Some(&mini) = cursors.radar.get(&state) {
                return mini;
            }
            let mini = match state {
                State::Attack | State::AttackFar | State::AttackMove | State::ForceAttack => {
                    State::MiniAttack
                }
                State::NoMove => State::MiniBlocked,
                State::Enter | State::Capture => State::MiniEnter,
                State::Guard => State::MiniGuard,
                State::Move | State::Rally => State::MiniMove,
                State::Default => State::MiniDefault,
                _ => return state,
            };
            return if configured(mini) { mini } else { state };
        }
        if state == State::Move
            && configured(State::FogMove)
            && let Some(cell) = self.terrain_index.pick_cell(camera, self.cursor)
            && self.frame.fog.as_ref().is_some_and(|f| {
                f.get(cell.0, cell.1) != engine_render_proto::fog::FogCell::Visible
            })
        {
            return State::FogMove;
        }
        state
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
                    Some((State::Sell, State::NoSell)),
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
                Some((State::Deploy, State::NoDeploy)),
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
