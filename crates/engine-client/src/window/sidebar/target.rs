// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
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
pub(crate) enum Feedback {
    TargetAccepted(AbilityTarget),
    TargetSubmitted(AbilityTarget),
    TargetProcessing(AbilityTarget),
    TargetRejected,
    TargetMissed,
    NoTerrain,
    OrderRejected,
    FormationLocked,
    FormationUnlocked,
}

pub(crate) fn target_outcome(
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
    pub(crate) caster: engine_sim::AbilityCaster,
    pub(crate) cast: CastId,
    pub(crate) ability: AbilityId,
    pub input: CastInput,
    pub stage: u16,
    pub attempt: u16,
}

impl WaitingTarget {
    pub fn is_current(self, host: &SessionHost) -> bool {
        host.sim()
            .observe_ability(LOCAL_HOUSE, self.caster, self.ability)
            .is_ok_and(|view| {
                view.cast == Some(self.cast)
                    && view.stage == Some(self.stage)
                    && view.attempt == Some(self.attempt)
                    && view.phase == UiAbilityPhase::WaitingTarget
                    && !view.suspended
            })
    }

    pub fn choose(self, target: AbilityTarget) -> Command {
        Command::SelectAbilityTarget {
            stage: self.stage,
            attempt: self.attempt,
            house: LOCAL_HOUSE,
            caster: self.caster,
            cast: self.cast,
            target,
        }
    }

    pub fn cancel(self) -> Command {
        Command::CancelOperation {
            house: LOCAL_HOUSE,
            operation: OperationId::Cast {
                caster: self.caster,
                cast: self.cast,
            },
        }
    }
}

impl WindowSidebar {
    pub(crate) fn has_active_tool(&self) -> bool {
        self.preview.is_some()
    }
    pub(super) fn status(
        &self,
        frame: u64,
        blueprint_page: bool,
        blueprint_ready: bool,
        target: Option<crate::window::TargetPrompt>,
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
        if let Some(target) = target {
            return match (target.input, feedback) {
                (CastInput::Cell, Some(Feedback::NoTerrain)) => &[
                    ("UI:NOUSABLETERRAIN", "NO SUITABLE TERRAIN NEAR TARGET"),
                    ANOTHER_CELL,
                    CANCEL,
                ],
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
            Some(Feedback::FormationLocked) => &[("UI:FORMATIONLOCKED", "FORMATION LOCKED")],
            Some(Feedback::FormationUnlocked) => &[("UI:FORMATIONUNLOCKED", "FORMATION UNLOCKED")],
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
    }

    pub fn set_feedback(&mut self, feedback: Feedback, frame: u64) {
        self.feedback = Some((frame.saturating_add(FEEDBACK_FRAMES), feedback));
    }

    pub fn command_submitted(
        &mut self,
        command: &Command,
        host: &SessionHost,
        rejected: bool,
    ) -> bool {
        if rejected
            && let Command::RequestAbility {
                caster: engine_sim::AbilityCaster::Entity(caster),
                ..
            } = *command
            && self.preview == Some(caster)
        {
            self.preview = None;
        }
        let feedback = match command {
            _ if rejected => Feedback::OrderRejected,
            _ => return rejected,
        };
        self.feedback = Some((host.sim().frame().saturating_add(FEEDBACK_FRAMES), feedback));
        rejected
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
    caster: engine_sim::AbilityCaster,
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
        attempt: view.attempt?,
    })
}
