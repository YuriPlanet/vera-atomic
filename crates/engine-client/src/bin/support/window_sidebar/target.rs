// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::ui::{AbilityPhase, UiBindingPacket};
use engine_schema::{CastInput, Rules};
use engine_sim::OperationId;

const FEEDBACK_FRAMES: u64 = 50;

type Hint = (&'static str, &'static str);
const TARGET_REJECTED: Hint = ("UI:TARGETREJECTED", "TARGET REJECTED");
const TARGET_ACCEPTED: Hint = ("UI:TARGETACCEPTED", "TARGET ACCEPTED");
const NO_CELL: Hint = ("UI:NOCELL", "NO CELL AT CURSOR");
const CLICK_CELL: Hint = ("UI:CLICKCELL", "CLICK A MAP CELL");
const CLICK_ENTITY: Hint = ("UI:CLICKENTITY", "CLICK AN ENTITY");
const CANCEL: Hint = ("UI:CANCELTARGET", "ESC TO CANCEL");
const ANOTHER_CELL: Hint = ("UI:ANOTHERCELL", "TRY ANOTHER CELL");
const SELECT_TARGET: Hint = ("UI:SELECTTARGET", "SELECT TARGET");
const BLUEPRINT_READY: Hint = ("UI:BLUEPRINTREADY", "BLUEPRINT READY");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Feedback {
    TargetAccepted(AbilityTarget),
    TargetSubmitted(AbilityTarget),
    TargetProcessing(AbilityTarget),
    TargetRejected,
    TargetMissed,
    OrderRejected,
}

pub(super) fn target_outcome(
    step: WaitingTarget,
    target: AbilityTarget,
    view: Option<engine_sim::UiAbility>,
) -> (Feedback, bool) {
    match view {
        Some(view) if view.cast == Some(step.cast) && view.stage == Some(step.stage) => {
            if view.phase == UiAbilityPhase::WaitingTarget {
                (Feedback::TargetRejected, false)
            } else {
                (Feedback::TargetProcessing(target), true)
            }
        }
        Some(view)
            if view.cast == Some(step.cast)
                && view.stage.is_some_and(|stage| stage > step.stage) =>
        {
            (Feedback::TargetAccepted(target), false)
        }
        _ => (Feedback::TargetSubmitted(target), false),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WaitingTarget {
    pub(super) caster: EntityId,
    pub(super) cast: CastId,
    pub(super) ability: AbilityId,
    pub input: CastInput,
    pub stage: u16,
}

impl WaitingTarget {
    pub fn is_current(self, host: &SessionHost) -> bool {
        host.sim()
            .observe_ability(LOCAL_HOUSE, self.caster, self.ability)
            .is_ok_and(|view| {
                view.cast == Some(self.cast)
                    && view.stage == Some(self.stage)
                    && view.phase == UiAbilityPhase::WaitingTarget
                    && !view.suspended
            })
    }

    pub fn choose(self, target: AbilityTarget) -> Command {
        Command::SelectAbilityTarget {
            house: LOCAL_HOUSE,
            caster: self.caster,
            cast: self.cast,
            target,
        }
    }

    pub fn cancel(self) -> Command {
        Command::CancelOperation {
            house: LOCAL_HOUSE,
            operation: OperationId::EntityCast {
                entity: self.caster,
                cast: self.cast,
            },
        }
    }
}

impl WindowSidebar {
    pub(crate) fn has_active_tool(&self) -> bool {
        self.preview.is_some() || self.has_active_target()
    }

    pub(crate) fn has_active_target(&self) -> bool {
        self.tracked.is_some()
            || self.target.is_some()
            || self.request_pending
            || self.pending_target.is_some()
    }
    pub(super) fn status(
        &self,
        frame: u64,
        blueprint_page: bool,
        blueprint_ready: bool,
    ) -> &'static [Hint] {
        let feedback = self.feedback_at(frame);
        if self.preview.is_some() {
            return match feedback {
                Some(Feedback::TargetRejected) => &[TARGET_REJECTED, ANOTHER_CELL, CANCEL],
                Some(Feedback::TargetMissed) => &[NO_CELL, CLICK_CELL, CANCEL],
                _ => &[
                    ("UI:PREVIEWAVAILABLE", "GREEN = AVAILABLE"),
                    ("UI:PREVIEWBLOCKED", "RED = BLOCKED"),
                    ("UI:CLOSEPREVIEW", "ESC CLOSES PREVIEW"),
                ],
            };
        }
        if let Some(target) = self.target {
            return match (target.input, feedback) {
                (CastInput::Cell, Some(Feedback::TargetRejected)) => {
                    &[TARGET_REJECTED, ANOTHER_CELL, CANCEL]
                }
                (CastInput::Entity, Some(Feedback::TargetRejected)) => &[
                    TARGET_REJECTED,
                    ("UI:ANOTHERENTITY", "TRY ANOTHER ENTITY"),
                    CANCEL,
                ],
                (CastInput::Cell, Some(Feedback::TargetMissed)) => &[NO_CELL, CLICK_CELL, CANCEL],
                (CastInput::Entity, Some(Feedback::TargetMissed)) => {
                    &[("UI:NOTARGET", "NO TARGET AT CURSOR"), CLICK_ENTITY, CANCEL]
                }
                (CastInput::Cell, Some(Feedback::TargetAccepted(_))) => &[
                    TARGET_ACCEPTED,
                    ("UI:NEXTCELL", "CLICK NEXT MAP CELL"),
                    CANCEL,
                ],
                (CastInput::Entity, Some(Feedback::TargetAccepted(_))) => &[
                    TARGET_ACCEPTED,
                    ("UI:NEXTENTITY", "CLICK NEXT ENTITY"),
                    CANCEL,
                ],
                (CastInput::Cell, _) => &[SELECT_TARGET, CLICK_CELL, CANCEL],
                (CastInput::Entity, _) => &[SELECT_TARGET, CLICK_ENTITY, CANCEL],
            };
        }
        match feedback {
            Some(Feedback::TargetAccepted(_)) => &[TARGET_ACCEPTED],
            Some(Feedback::TargetSubmitted(_)) => &[("UI:TARGETSUBMITTED", "TARGET SUBMITTED")],
            Some(Feedback::TargetProcessing(_)) => &[("UI:TARGETPROCESSING", "TARGET PROCESSING")],
            Some(Feedback::TargetRejected) => &[TARGET_REJECTED],
            Some(Feedback::OrderRejected) => &[("UI:ORDERREJECTED", "ORDER REJECTED")],
            _ if blueprint_ready && blueprint_page => {
                &[BLUEPRINT_READY, ("UI:CHOOSEPREVIEW", "CHOOSE PREVIEW")]
            }
            _ if blueprint_ready && self.sidebar.has_blueprint_preview_page() => {
                &[BLUEPRINT_READY, ("UI:OPENPREVIEW", "OPEN PREVIEW TAB")]
            }
            _ if blueprint_ready => &[BLUEPRINT_READY],
            _ if blueprint_page => &[("UI:BUILDBLUEPRINT", "BUILD A BLUEPRINT FIRST")],
            _ => &[],
        }
    }

    pub(super) fn feedback_at(&self, frame: u64) -> Option<Feedback> {
        self.feedback
            .filter(|&(until, _)| frame < until)
            .map(|(_, feedback)| feedback)
    }

    pub fn target_marker(&self, frame: u64) -> Option<Handle> {
        if self.preview.is_none()
            && let Some(
                Feedback::TargetAccepted(AbilityTarget::Entity(entity))
                | Feedback::TargetSubmitted(AbilityTarget::Entity(entity))
                | Feedback::TargetProcessing(AbilityTarget::Entity(entity)),
            ) = self.feedback_at(frame)
        {
            return Some(Handle(entity.to_wire()));
        }
        None
    }

    pub fn note_target_miss(&mut self, frame: u64) {
        self.feedback = Some((
            frame.saturating_add(FEEDBACK_FRAMES),
            Feedback::TargetMissed,
        ));
    }

    pub fn clear_feedback(&mut self) {
        self.feedback = None;
        self.pending_target = None;
    }

    pub fn command_submitted(
        &mut self,
        command: &Command,
        host: &SessionHost,
        mut rejected: bool,
    ) -> bool {
        if let Command::RequestAbility {
            house,
            caster,
            ability,
        } = *command
            && house == LOCAL_HOUSE
            && self.tracked == Some((caster, ability))
        {
            self.request_pending = false;
            self.tracked_cast = host
                .sim()
                .observe_ability(LOCAL_HOUSE, caster, ability)
                .ok()
                .and_then(|view| view.cast);
            rejected = self.tracked_cast.is_none();
            if rejected {
                self.tracked = None;
                self.target = None;
                if self.preview == Some(caster) {
                    self.preview = None;
                }
            }
        }
        let feedback = match command {
            _ if rejected => Feedback::OrderRejected,
            _ => return rejected,
        };
        self.feedback = Some((host.sim().frame().saturating_add(FEEDBACK_FRAMES), feedback));
        rejected
    }

    /// Track exactly the target command that actually passed the queue's current-step check.
    pub fn target_submitted(&mut self, step: WaitingTarget, target: AbilityTarget) {
        self.pending_target = Some((step, target));
    }

    /// Recheck after every simulation step until the same stage rejects, advances or ends.
    pub fn observe_target_submission(&mut self, host: &SessionHost) {
        let Some((step, target)) = self.pending_target else {
            return;
        };
        let view = host
            .sim()
            .observe_ability(LOCAL_HOUSE, step.caster, step.ability)
            .ok();
        let (feedback, pending) = target_outcome(step, target, view);
        self.feedback = Some((host.sim().frame().saturating_add(FEEDBACK_FRAMES), feedback));
        if !pending {
            self.pending_target = None;
        }
    }

    pub fn cast_active(&self) -> bool {
        self.tracked.is_some()
    }

    /// Release an unsubmitted interactive request so the host can remove it from its FIFO.
    pub fn cancel_pending_cast(&mut self) -> Option<Command> {
        if !self.request_pending {
            return None;
        }
        let (caster, ability) = self.tracked.take()?;
        self.request_pending = false;
        self.tracked_cast = None;
        self.target = None;
        Some(Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster,
            ability,
        })
    }

    /// Cancel the tracked cast even while charging or suspended.
    pub fn cancel_cast(&self) -> Option<Command> {
        let (caster, _) = self.tracked?;
        Some(Command::CancelOperation {
            house: LOCAL_HOUSE,
            operation: OperationId::EntityCast {
                entity: caster,
                cast: self.tracked_cast?,
            },
        })
    }
}

pub(crate) fn has_target_input(rules: &Rules, ability: AbilityId) -> bool {
    rules.abilities.get(ability.0 as usize).is_some_and(|def| {
        def.cast_steps.iter().any(|id| {
            rules
                .cast_steps
                .get(id.0 as usize)
                .is_some_and(|step| step.input.is_some())
        })
    })
}

pub(crate) fn waiting_target_live(
    host: &SessionHost,
    caster: EntityId,
    ability: AbilityId,
) -> Option<WaitingTarget> {
    let view = host
        .sim()
        .observe_ability(LOCAL_HOUSE, caster, ability)
        .ok()?;
    if view.phase != UiAbilityPhase::WaitingTarget || view.suspended {
        return None;
    }
    let stage = view.stage?;
    let def = host.rules().abilities.get(ability.0 as usize)?;
    let step = host
        .rules()
        .cast_steps
        .get(def.cast_steps.get(usize::from(stage))?.0 as usize)?;
    Some(WaitingTarget {
        caster,
        cast: view.cast?,
        ability,
        input: step.input?,
        stage,
    })
}

pub(super) fn waiting_target(
    rules: &Rules,
    packet: &UiBindingPacket,
    selected: Option<EntityId>,
) -> Option<WaitingTarget> {
    let selected = selected?;
    packet
        .selected
        .iter()
        .filter(|entity| entity.entity.0 == selected.to_wire())
        .find_map(|entity| {
            let caster = EntityId::from_wire(entity.entity.0)?;
            entity.abilities.iter().find_map(|ability| {
                if ability.phase != AbilityPhase::WaitingTarget || ability.suspended {
                    return None;
                }
                let cast = CastId(ability.cast?);
                let definition = rules.abilities.get(ability.ability as usize)?;
                let stage = ability.stage?;
                let step_id = definition.cast_steps.get(usize::from(stage))?;
                let input = rules.cast_steps.get(step_id.0 as usize)?.input?;
                Some(WaitingTarget {
                    caster,
                    cast,
                    ability: AbilityId(ability.ability),
                    input,
                    stage,
                })
            })
        })
}
