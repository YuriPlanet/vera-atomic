// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Interactive canvas abilities without a legacy sidebar dependency.
use std::collections::VecDeque;

use crate::session::SessionHost;
use engine_schema::{AbilityId, CastInput};
use engine_sim::{AbilityCaster, AbilityTarget, CastId, Command, EntityId, OperationId};

use super::{
    input::{PendingInput, queue_cancel, queue_target},
    sidebar::{
        Feedback, LOCAL_HOUSE, WaitingTarget, has_target_input, target_outcome, waiting_target_live,
    },
};

#[derive(Clone, Copy)]
struct Tracked {
    caster: AbilityCaster,
    ability: AbilityId,
    pending: bool,
    operation: Option<OperationId>,
    cast: Option<(AbilityCaster, CastId)>,
}

mod dispatch;
pub(super) use dispatch::TargetPrompt;

/// Owns only the local interactive session; simulation remains authoritative.
#[derive(Default)]
pub(super) struct CanvasCast {
    tracked: Option<Tracked>,
    group: Option<dispatch::GroupAim>,
    aim_serial: u64,
    contextual: Option<EntityId>,
    pending_target: Option<(WaitingTarget, AbilityTarget)>,
}

impl CanvasCast {
    pub(super) fn aim_after_admission(&mut self, target: EntityId) {
        self.contextual = Some(target);
    }
    pub(super) fn submit_context(
        &mut self,
        host: &SessionHost,
        queue: &mut VecDeque<PendingInput>,
    ) {
        if self.tracked.is_none() {
            self.contextual = None;
            return;
        }
        if let Some(target) = self.contextual
            && self.current(host).is_some()
        {
            self.contextual = None;
            // The target may leave sight between pointer-down and admission.
            // A stale handle must not keep a covert order alive.
            if host.sim().visible_to(LOCAL_HOUSE, target, &mut 65_536) == Ok(true) {
                self.choose(host, AbilityTarget::Entity(target), queue);
            } else {
                self.cancel(queue);
            }
        }
    }
    /// Update the tracked cast once after each successfully committed logic frame.
    pub fn after_step(
        &mut self,
        host: &SessionHost,
        command: Option<&Command>,
        receipt: Option<OperationId>,
    ) {
        if let Some(command) = command {
            self.submitted(command, receipt);
        }
        self.reconcile_group(host);
        self.refresh(host);
    }

    /// World replacement invalidates even pending handles; presentation reloads preserve them.
    pub fn after_reload(&mut self, world_replaced: bool) {
        if world_replaced {
            self.tracked = None;
            self.group = None;
            self.contextual = None;
            self.pending_target = None;
        }
    }

    /// Validate the trusted observer and mounted ability before queuing a player command.
    pub fn request(
        &mut self,
        host: &SessionHost,
        caster: impl Into<AbilityCaster>,
        ability: AbilityId,
    ) -> Option<Command> {
        let caster = caster.into();
        host.sim()
            .observe_ability(LOCAL_HOUSE, caster, ability)
            .ok()?;
        if has_target_input(host.rules(), ability) {
            if self.active() {
                return None;
            }
            self.contextual = None;
            self.tracked = Some(Tracked {
                caster,
                ability,
                pending: true,
                operation: None,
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
    pub fn submitted(&mut self, command: &Command, receipt: Option<OperationId>) {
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
        tracked.operation = receipt;
        if receipt.is_none() {
            self.tracked = None;
        }
    }

    /// Read the current stage, clearing dead, foreign, completed or replaced casts.
    pub fn refresh(&mut self, host: &SessionHost) -> Option<WaitingTarget> {
        let tracked = self.tracked?;
        if tracked.pending {
            return None;
        }
        let Some(operation) = tracked.operation else {
            self.tracked = None;
            return None;
        };
        let cast = match operation {
            OperationId::Cast {
                caster: entity,
                cast,
            } => {
                let valid = host
                    .sim()
                    .observe_ability(LOCAL_HOUSE, entity, tracked.ability)
                    .is_ok_and(|view| view.busy && view.cast == Some(cast));
                if !valid {
                    self.tracked = None;
                    return None;
                }
                Some((entity, cast))
            }
            _ => {
                let Some(view) = host
                    .sim()
                    .observe_production_operation(LOCAL_HOUSE, operation)
                else {
                    self.tracked = None;
                    return None;
                };
                if view.ability != tracked.ability {
                    self.tracked = None;
                    return None;
                }
                view.cast.map(|(entity, cast)| (entity.into(), cast))
            }
        };
        self.tracked.as_mut().unwrap().cast = cast;
        let (entity, cast) = cast?;
        waiting_target_live(host, entity, tracked.ability).filter(|step| {
            step.is_current(host)
                && step.cancel()
                    == (Command::CancelOperation {
                        house: LOCAL_HOUSE,
                        operation: OperationId::Cast {
                            caster: entity,
                            cast,
                        },
                    })
        })
    }

    pub fn active(&self) -> bool {
        self.tracked.is_some() || self.group.is_some()
    }

    pub fn target_submitted(&mut self, step: WaitingTarget, target: AbilityTarget) {
        self.pending_target = Some((step, target));
    }

    pub fn observe_target_submission(&mut self, host: &SessionHost) -> Option<Feedback> {
        let (step, target) = self.pending_target?;
        let view = host
            .sim()
            .observe_ability(LOCAL_HOUSE, step.caster, step.ability)
            .ok();
        let (feedback, pending) = target_outcome(step, target, view);
        if !pending {
            self.pending_target = None;
        }
        Some(feedback)
    }

    pub fn cancel_operation(
        &mut self,
        operation: OperationId,
        queue: &mut VecDeque<PendingInput>,
    ) -> bool {
        if self.tracked.is_some_and(|tracked| {
            tracked.operation == Some(operation)
                || tracked.cast.is_some_and(|(entity, cast)| {
                    operation
                        == OperationId::Cast {
                            caster: entity,
                            cast,
                        }
                })
        }) {
            self.cancel(queue)
        } else {
            false
        }
    }

    /// Observe the same exact step as `refresh` without mutating presentation state.
    pub fn current(&self, host: &SessionHost) -> Option<WaitingTarget> {
        let tracked = self.tracked?;
        if tracked.pending {
            return None;
        }
        let (entity, cast) = tracked.cast?;
        waiting_target_live(host, entity, tracked.ability).filter(|step| {
            step.is_current(host)
                && step.cancel()
                    == (Command::CancelOperation {
                        house: LOCAL_HOUSE,
                        operation: OperationId::Cast {
                            caster: entity,
                            cast,
                        },
                    })
        })
    }

    /// Queue one target only when it matches the currently observed step.
    pub fn choose(
        &mut self,
        host: &SessionHost,
        target: AbilityTarget,
        queue: &mut VecDeque<PendingInput>,
    ) -> bool {
        if self.group.is_some() {
            return self.submit_group(host, target, queue);
        }
        let Some(step) = self.refresh(host) else {
            return false;
        };
        if !matches!(
            (step.input, target),
            (
                CastInput::Cell,
                AbilityTarget::Cell(_) | AbilityTarget::Surface(_)
            ) | (CastInput::Entity, AbilityTarget::Entity(_))
        ) {
            return false;
        }
        queue_target(queue, step, target);
        true
    }

    /// Remove an unsubmitted request or cancel its exact committed cast and queued target.
    pub fn cancel(&mut self, queue: &mut VecDeque<PendingInput>) -> bool {
        if self.group.take().is_some() {
            return true;
        }
        let Some(tracked) = self.tracked.take() else {
            return false;
        };
        self.pending_target = None;
        self.contextual = None;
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
        } else if let Some(operation) = tracked.operation {
            if let Some((entity, cast)) = tracked.cast {
                let cancel_cast = Command::CancelOperation {
                    house: LOCAL_HOUSE,
                    operation: OperationId::Cast {
                        caster: entity,
                        cast,
                    },
                };
                queue.retain(|input| !matches!(input, PendingInput::CastTarget { step, .. } if step.cancel() == cancel_cast));
            }
            queue_cancel(
                queue,
                Command::CancelOperation {
                    house: LOCAL_HOUSE,
                    operation,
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
        setup_rules(RULES)
    }

    fn setup_rules(rules: &str) -> (SessionHost, EntityId, EntityId, AbilityId) {
        let compiled = compile_ini("canvas-cast.ini", rules).unwrap();
        let canvas =
            crate::ui_canvas::CanvasConfig::compile("canvas.ui.ini", UI, &compiled.symbols)
                .unwrap();
        let crate::ui_canvas::Widget::Button(button) = &canvas.nodes[0].widget else {
            panic!("button")
        };
        let crate::ui_canvas::Action::RequestAbility(ability) = &button.action else {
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
                            ramp: 0,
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
        caster: impl Into<AbilityCaster>,
        ability: AbilityId,
    ) -> WaitingTarget {
        let request = controller.request(host, caster, ability).unwrap();
        let receipt = host
            .step_with_ability_receipts(std::slice::from_ref(&request))
            .unwrap()
            .single(0);
        controller.after_step(host, Some(&request), receipt);
        for _ in 0..6 {
            if let Some(step) = controller.refresh(host) {
                return step;
            }
            host.step(&[]).unwrap();
        }
        panic!("cast did not reach targeting")
    }

    #[test]
    fn authorized_house_targets_without_an_entity_and_cannot_borrow_a_foreign_house() {
        let rules = RULES
            .replace("Abilities=Secret\n", "")
            .replace("TriggerMode=Active", "Subject=House\nTriggerMode=Active");
        let (mut host, _, _, ability) = setup_rules(&rules);
        let mut cast = CanvasCast::default();
        assert!(
            cast.request(&host, AbilityCaster::House(HouseId(1)), ability)
                .is_none()
        );
        let step = start(
            &mut cast,
            &mut host,
            AbilityCaster::House(LOCAL_HOUSE),
            ability,
        );
        assert_eq!(step.caster, AbilityCaster::House(LOCAL_HOUSE));
        host.step(&[step.choose(AbilityTarget::Cell(CellCoord { x: 1, y: 0 }))])
            .unwrap();
        assert_eq!(
            host.sim().counter(
                ScopeTarget::House(LOCAL_HOUSE),
                host.symbols().counter("Result").unwrap()
            ),
            Some(1)
        );
        assert!(cast.refresh(&host).is_none());
    }

    #[test]
    fn group_aim_is_local_until_a_legal_target_is_confirmed() {
        let rules = RULES.replace("TriggerMode=Active", "TriggerMode=Active\nDispatch=Nearest");
        let (mut host, own, enemy, ability) = setup_rules(&rules);
        let mut cast = CanvasCast::default();
        let mut queue = VecDeque::new();
        let hash = host.sim().state_hash();
        assert!(cast.dispatch(&host, ability, vec![own], &mut queue));
        let original = cast.prompt(&host).unwrap();
        assert!(cast.cancel(&mut queue));
        assert!(queue.is_empty());
        assert!(cast.dispatch(&host, ability, vec![own], &mut queue));
        assert_ne!(cast.prompt(&host), Some(original));
        assert!(!cast.choose(&host, AbilityTarget::Entity(enemy), &mut queue));
        let target = AbilityTarget::Cell(CellCoord { x: 2, y: 0 });
        assert!(cast.choose(&host, target, &mut queue));
        assert!(!cast.choose(&host, target, &mut queue));
        assert_eq!(host.sim().state_hash(), hash);
        let (commands, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
        assert!(
            matches!(commands.as_slice(),[Command::DispatchAbility{target:Some(t),..}] if *t==target)
        );
        host.step(&commands).unwrap();
        for _ in 0..4 {
            host.step(&[]).unwrap();
        }
        assert_eq!(
            host.sim().counter(
                ScopeTarget::House(LOCAL_HOUSE),
                host.symbols().counter("Result").unwrap()
            ),
            Some(1)
        );
    }

    #[test]
    fn group_aim_does_not_transfer_to_a_reused_slot() {
        let rules = RULES.replace("TriggerMode=Active", "TriggerMode=Active\nDispatch=Nearest");
        let (mut host, own, _, ability) = setup_rules(&rules);
        let mut cast = CanvasCast::default();
        let mut queue = VecDeque::new();
        assert!(cast.dispatch(&host, ability, vec![own], &mut queue));
        host.step(&[
            Command::Despawn { entity: own },
            Command::Spawn {
                template: host.symbols().template("Caster").unwrap(),
                house: LOCAL_HOUSE,
                position: Position {
                    x: SimFixed::from_bits(1 << 31),
                    y: SimFixed::from_bits(1 << 31),
                },
            },
        ])
        .unwrap();
        cast.after_step(&host, None, None);
        assert!(!cast.active());
        assert!(queue.is_empty());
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
        let [command]: [Command; 1] = command.try_into().expect("expected one command");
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
        let [cancel]: [Command; 1] = cancel.try_into().expect("expected one command");
        assert_eq!(cancel, step.cancel());
        host.step(&[cancel]).unwrap();
        assert!(host.sim().cast_sessions(own).into_iter().next().is_none());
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
        assert!(
            host.sim()
                .cast_sessions(replacement)
                .into_iter()
                .next()
                .is_none()
        );
    }

    #[test]
    fn committed_frames_release_completed_cast_before_next_request() {
        let (mut host, own, _, ability) = setup();
        let mut cast = CanvasCast::default();
        let request = cast.request(&host, own, ability).unwrap();
        let receipt = host
            .step_with_ability_receipts(std::slice::from_ref(&request))
            .unwrap()
            .single(0);
        cast.after_step(&host, Some(&request), receipt);
        for _ in 0..6 {
            if cast.current(&host).is_some() {
                break;
            }
            host.step(&[]).unwrap();
            cast.after_step(&host, None, None);
        }
        let mut queue = VecDeque::new();
        assert!(cast.choose(
            &host,
            AbilityTarget::Cell(CellCoord { x: 2, y: 0 }),
            &mut queue
        ));
        let (target, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
        let [target]: [Command; 1] = target.try_into().expect("expected one command");
        host.step(std::slice::from_ref(&target)).unwrap();
        cast.after_step(&host, Some(&target), None);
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

    #[test]
    fn queued_interactive_cast_tracks_exact_order_through_charge_target_and_cancel() {
        for scope in ["Entity", "House"] {
            let rules = RULES.replace("Abilities=Secret", "Abilities=Secret,Normal").replace("[Ability:Secret]", &format!(
                "[Entity:Product]\n[QueueManager:Q]\nScope={scope}\nCapacity=2\nExitOffsets=Offset(1,0)\n[Ability:Normal]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=2\nProduceEntity=Product\n[Ability:Secret]\nQueueManager=Q"));
            let (mut host, own, enemy, ability) = setup_rules(&rules);
            let mut cast = CanvasCast::default();
            assert!(cast.request(&host, enemy, ability).is_none());
            let request = cast.request(&host, own, ability).unwrap();
            let receipt = host
                .step_with_ability_receipts(std::slice::from_ref(&request))
                .unwrap()
                .single(0);
            let operation = receipt.expect("accepted order");
            assert!(matches!(
                (scope, operation),
                ("Entity", OperationId::EntityProduction { .. })
                    | ("House", OperationId::HouseProduction { .. })
            ));
            cast.after_step(&host, Some(&request), receipt);
            assert!(cast.active());
            let normal = host.symbols().ability("Normal").unwrap();
            let ordinary = cast
                .request(&host, own, normal)
                .expect("ordinary production remains usable");
            let ordinary_receipt = host
                .step_with_ability_receipts(std::slice::from_ref(&ordinary))
                .unwrap()
                .single(0);
            assert!(ordinary_receipt.is_some());
            cast.after_step(&host, Some(&ordinary), ordinary_receipt);
            assert!(cast.active());
            let mut queue = VecDeque::new();
            assert!(cast.cancel(&mut queue));
            let (cancel, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
            let [cancel]: [Command; 1] = cancel.try_into().expect("expected one command");
            assert_eq!(
                cancel,
                Command::CancelOperation {
                    house: LOCAL_HOUSE,
                    operation
                }
            );
            host.step(&[cancel]).unwrap();
            cast.after_step(&host, None, None);

            let request = cast.request(&host, own, ability).unwrap();
            let receipt = host
                .step_with_ability_receipts(std::slice::from_ref(&request))
                .unwrap()
                .single(0);
            cast.after_step(&host, Some(&request), receipt);
            for _ in 0..10 {
                if cast.current(&host).is_some() {
                    break;
                }
                host.step(&[]).unwrap();
                cast.after_step(&host, None, None);
            }
            let step = cast
                .current(&host)
                .expect("queued cast reached target stage");
            assert_eq!(step.input, CastInput::Cell);
            assert!(cast.choose(
                &host,
                AbilityTarget::Cell(CellCoord { x: 2, y: 0 }),
                &mut queue
            ));
            assert!(cast.cancel(&mut queue));
            assert_eq!(queue.len(), 1, "cancel removes the matching queued target");
            let (cancel, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
            let [cancel]: [Command; 1] = cancel.try_into().expect("expected one command");
            assert_eq!(
                cancel,
                Command::CancelOperation {
                    house: LOCAL_HOUSE,
                    operation: receipt.unwrap()
                }
            );
            host.step(&[cancel]).unwrap();
            cast.after_step(&host, None, None);
            assert!(!cast.active());

            let request = cast.request(&host, own, ability).unwrap();
            let receipt = host
                .step_with_ability_receipts(std::slice::from_ref(&request))
                .unwrap()
                .single(0);
            cast.after_step(&host, Some(&request), receipt);
            for _ in 0..10 {
                if cast.current(&host).is_some() {
                    break;
                }
                host.step(&[]).unwrap();
                cast.after_step(&host, None, None);
            }
            assert!(cast.choose(
                &host,
                AbilityTarget::Cell(CellCoord { x: 2, y: 0 }),
                &mut queue
            ));
            let (target, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
            let [target]: [Command; 1] = target.try_into().expect("expected one command");
            host.step(std::slice::from_ref(&target)).unwrap();
            cast.after_step(&host, Some(&target), None);
            assert_eq!(
                host.sim().counter(
                    ScopeTarget::House(LOCAL_HOUSE),
                    host.symbols().counter("Result").unwrap()
                ),
                Some(1)
            );
            assert!(!cast.active());
        }
    }
}
