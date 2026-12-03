// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Interactive canvas abilities without a legacy sidebar dependency.
use std::collections::VecDeque;

use engine_client::session::SessionHost;
use engine_schema::{AbilityId, CastInput};
use engine_sim::{AbilityTarget, CastId, Command, EntityId, OperationId};

use super::{
    window_input::{PendingInput, queue_cancel, queue_target},
    window_sidebar::{LOCAL_HOUSE, WaitingTarget, has_target_input, waiting_target_live},
};

#[derive(Clone, Copy)]
struct Tracked {
    caster: EntityId,
    ability: AbilityId,
    pending: bool,
    cast: Option<CastId>,
}

/// Owns only the local interactive session; simulation remains authoritative.
#[derive(Default)]
pub(super) struct CanvasCast {
    tracked: Option<Tracked>,
}

impl CanvasCast {
    /// Update the tracked cast once after each successfully committed logic frame.
    pub fn after_step(&mut self, host: &SessionHost, command: Option<&Command>) {
        if let Some(command) = command {
            self.submitted(host, command);
        }
        self.refresh(host);
    }

    /// World replacement invalidates even pending handles; presentation reloads preserve them.
    pub fn after_reload(&mut self, world_replaced: bool) {
        if world_replaced {
            self.tracked = None;
        }
    }

    /// Validate the trusted observer and mounted ability before queuing a player command.
    pub fn request(
        &mut self,
        host: &SessionHost,
        caster: EntityId,
        ability: AbilityId,
    ) -> Option<Command> {
        if host.sim().owner(caster) != Some(LOCAL_HOUSE) {
            return None;
        }
        let template = host.sim().template(caster)?;
        let mounted = &host.rules().templates().get(template.0 as usize)?.abilities;
        if !mounted.contains(&ability) {
            return None;
        }
        if has_target_input(host.rules(), ability) {
            if self.tracked.is_some() {
                return None;
            }
            self.tracked = Some(Tracked {
                caster,
                ability,
                pending: true,
                cast: None,
            });
        }
        Some(Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster,
            ability,
        })
    }

    /// Bind the exact cast created by the committed request, or drop a rejected request.
    pub fn submitted(&mut self, host: &SessionHost, command: &Command) {
        let Some(tracked) = self.tracked.as_mut() else {
            return;
        };
        if !tracked.pending
            || !matches!(command, Command::RequestAbility { house, caster, ability }
            if *house == LOCAL_HOUSE && *caster == tracked.caster && *ability == tracked.ability)
        {
            return;
        }
        tracked.pending = false;
        tracked.cast = host
            .sim()
            .observe_ability(LOCAL_HOUSE, tracked.caster, tracked.ability)
            .ok()
            .and_then(|view| view.cast);
        if tracked.cast.is_none() {
            self.tracked = None;
        }
    }

    /// Read the current stage, clearing dead, foreign, completed or replaced casts.
    pub fn refresh(&mut self, host: &SessionHost) -> Option<WaitingTarget> {
        let tracked = self.tracked?;
        if host.sim().owner(tracked.caster) != Some(LOCAL_HOUSE) {
            self.tracked = None;
            return None;
        }
        if tracked.pending {
            return None;
        }
        let current = host
            .sim()
            .observe_ability(LOCAL_HOUSE, tracked.caster, tracked.ability)
            .ok();
        if !current
            .is_some_and(|view| view.busy && view.cast == tracked.cast && view.cast.is_some())
        {
            self.tracked = None;
            return None;
        }
        waiting_target_live(host, tracked.caster, tracked.ability)
            .filter(|step| step.is_current(host))
    }

    pub fn active(&self) -> bool {
        self.tracked.is_some()
    }

    /// Observe the same exact step as `refresh` without mutating presentation state.
    pub fn current(&self, host: &SessionHost) -> Option<WaitingTarget> {
        let tracked = self.tracked?;
        if tracked.pending || host.sim().owner(tracked.caster) != Some(LOCAL_HOUSE) {
            return None;
        }
        let view = host
            .sim()
            .observe_ability(LOCAL_HOUSE, tracked.caster, tracked.ability)
            .ok()?;
        if !view.busy || view.cast != tracked.cast || view.cast.is_none() {
            return None;
        }
        waiting_target_live(host, tracked.caster, tracked.ability)
            .filter(|step| step.is_current(host))
    }

    /// Queue one target only when it matches the currently observed step.
    pub fn choose(
        &mut self,
        host: &SessionHost,
        target: AbilityTarget,
        queue: &mut VecDeque<PendingInput>,
    ) -> bool {
        let Some(step) = self.refresh(host) else {
            return false;
        };
        if !matches!(
            (step.input, target),
            (CastInput::Cell, AbilityTarget::Cell(_))
                | (CastInput::Entity, AbilityTarget::Entity(_))
        ) {
            return false;
        }
        queue_target(queue, step, target);
        true
    }

    /// Remove an unsubmitted request or cancel its exact committed cast and queued target.
    pub fn cancel(&mut self, queue: &mut VecDeque<PendingInput>) -> bool {
        let Some(tracked) = self.tracked.take() else {
            return false;
        };
        if tracked.pending {
            let request = Command::RequestAbility {
                house: LOCAL_HOUSE,
                caster: tracked.caster,
                ability: tracked.ability,
            };
            if let Some(index) = queue.iter().position(
                |input| matches!(input, PendingInput::Ability(command) if *command == request),
            ) {
                queue.remove(index);
            }
        } else if let Some(cast) = tracked.cast {
            queue_cancel(
                queue,
                Command::CancelOperation {
                    house: LOCAL_HOUSE,
                    operation: OperationId::EntityCast {
                        entity: tracked.caster,
                        cast,
                    },
                },
            );
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_schema::compile_ini;
    use engine_sim::{HouseId, HouseSetup, Position, ScopeTarget};

    const RULES: &str = "\
[Counter:Result]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Caster]\nAbilities=Secret\n\
[Ability:Secret]\nTriggerMode=Active\nChargeTime=2\nCastSteps=Choose\n\
[CastStep:Choose]\nInput=Cell\nEffects=Eff_AddCounter(OwnerHouse,Result,1)\n";
    const UI: &str = "\
[UiLayouts]\nDefault=Test\nScaleMode=Fixed\n\
[UiLayout:Test]\nRoots=Cast\nWidth=800\nHeight=600\n\
[UiWidget:Cast]\nType=Button\nAction=RequestAbility(Secret)\nW=40\nH=30\n";

    fn setup() -> (SessionHost, EntityId, EntityId, AbilityId) {
        let compiled = compile_ini("canvas-cast.ini", RULES).unwrap();
        let canvas =
            engine_client::ui_canvas::CanvasConfig::compile("canvas.ui.ini", UI, &compiled.symbols)
                .unwrap();
        let engine_client::ui_canvas::Widget::Button(button) = &canvas.nodes[0].widget else {
            panic!("button")
        };
        let engine_client::ui_canvas::Action::RequestAbility(ability) = &button.action else {
            panic!("ability")
        };
        let ability = ability.id.unwrap();
        let template = compiled.symbols.template("Caster").unwrap();
        let map = StaticMap::from_cells(
            (0..5)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap();
        let spawn = |house, x: i64| Command::Spawn {
            template,
            house: HouseId(house),
            position: Position {
                x: SimFixed::from_bits((x << 32) + (1 << 31)),
                y: SimFixed::from_bits(1 << 31),
            },
        };
        let host = SessionHost::new(
            map,
            compiled,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 1,
                    alliance: 1,
                },
            ],
            vec![spawn(0, 0), spawn(1, 4)],
        )
        .unwrap();
        let ids: Vec<_> = host.sim().entities().collect();
        (host, ids[0], ids[1], ability)
    }

    fn start(
        controller: &mut CanvasCast,
        host: &mut SessionHost,
        caster: EntityId,
        ability: AbilityId,
    ) -> WaitingTarget {
        let request = controller.request(host, caster, ability).unwrap();
        host.step(std::slice::from_ref(&request)).unwrap();
        controller.submitted(host, &request);
        for _ in 0..6 {
            if let Some(step) = controller.refresh(host) {
                return step;
            }
            host.step(&[]).unwrap();
        }
        panic!("cast did not reach targeting")
    }

    #[test]
    fn ini_only_canvas_ability_targets_without_any_sidebar_configuration() {
        let (mut host, own, enemy, ability) = setup();
        let mut cast = CanvasCast::default();
        assert!(cast.request(&host, enemy, ability).is_none());
        let mut queue = VecDeque::new();
        let pending = cast.request(&host, own, ability).unwrap();
        queue.push_back(PendingInput::Ability(pending));
        assert!(cast.cancel(&mut queue));
        assert!(queue.is_empty());
        let step = start(&mut cast, &mut host, own, ability);
        assert_eq!(step.input, CastInput::Cell);
        assert_eq!(cast.current(&host), Some(step));
        assert!(!cast.choose(&host, AbilityTarget::Entity(enemy), &mut queue));
        let target = AbilityTarget::Cell(CellCoord { x: 2, y: 0 });
        assert!(cast.choose(&host, target, &mut queue));
        assert!(cast.choose(&host, target, &mut queue));
        assert_eq!(queue.len(), 1);
        let (command, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
        host.step(&[command]).unwrap();
        assert_eq!(
            host.sim().counter(
                ScopeTarget::House(LOCAL_HOUSE),
                host.symbols().counter("Result").unwrap()
            ),
            Some(1)
        );
        assert!(cast.refresh(&host).is_none());
        assert!(!cast.active());
    }

    #[test]
    fn escape_cancels_exact_cast_and_stale_caster_never_retargets() {
        let (mut host, own, _, ability) = setup();
        let mut cast = CanvasCast::default();
        let step = start(&mut cast, &mut host, own, ability);
        let mut queue = VecDeque::new();
        assert!(cast.choose(
            &host,
            AbilityTarget::Cell(CellCoord { x: 2, y: 0 }),
            &mut queue
        ));
        assert!(cast.cancel(&mut queue));
        assert_eq!(cast.current(&host), None);
        assert_eq!(queue.len(), 1);
        let (cancel, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
        assert_eq!(cancel, step.cancel());
        host.step(&[cancel]).unwrap();
        assert!(host.sim().cast_session(own).is_none());
        let _ = start(&mut cast, &mut host, own, ability);
        let template = host.symbols().template("Caster").unwrap();
        host.step(&[Command::Despawn { entity: own }]).unwrap();
        host.step(&[Command::Spawn {
            template,
            house: LOCAL_HOUSE,
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }])
        .unwrap();
        let replacement = host
            .sim()
            .entities()
            .find(|&id| host.sim().owner(id) == Some(LOCAL_HOUSE))
            .unwrap();
        assert_ne!(replacement, own);
        assert!(cast.refresh(&host).is_none());
        assert!(!cast.active());
        assert!(host.sim().cast_session(replacement).is_none());
    }

    #[test]
    fn committed_frames_release_completed_cast_before_next_request() {
        let (mut host, own, _, ability) = setup();
        let mut cast = CanvasCast::default();
        let request = cast.request(&host, own, ability).unwrap();
        host.step(std::slice::from_ref(&request)).unwrap();
        cast.after_step(&host, Some(&request));
        for _ in 0..6 {
            if cast.current(&host).is_some() {
                break;
            }
            host.step(&[]).unwrap();
            cast.after_step(&host, None);
        }
        let mut queue = VecDeque::new();
        assert!(cast.choose(
            &host,
            AbilityTarget::Cell(CellCoord { x: 2, y: 0 }),
            &mut queue
        ));
        let (target, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
        host.step(std::slice::from_ref(&target)).unwrap();
        cast.after_step(&host, Some(&target));
        assert!(!cast.active());
        assert!(cast.request(&host, own, ability).is_some());
    }

    #[test]
    fn world_reload_drops_pending_cast_even_if_handles_are_reused() {
        let (host, own, _, ability) = setup();
        let mut cast = CanvasCast::default();
        assert!(cast.request(&host, own, ability).is_some());
        cast.after_reload(false);
        assert!(
            cast.active(),
            "presentation reload must keep the pending request"
        );
        let (replacement, reused, _, new_ability) = setup();
        assert_eq!(own, reused);
        assert_eq!(ability, new_ability);
        cast.after_reload(true);
        assert!(!cast.active());
        assert!(cast.request(&replacement, reused, new_ability).is_some());
    }
}
