// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Group aiming is local until the target is known. There is no temporary
//! simulated cast, escrow or synthetic operation id.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PromptOrigin {
    Admitted(WaitingTarget),
    Group(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::window) struct TargetPrompt {
    pub input: CastInput,
    pub ability: AbilityId,
    origin: PromptOrigin,
}

impl TargetPrompt {
    pub(in crate::window) fn stage(self) -> u16 {
        match self.origin {
            PromptOrigin::Admitted(step) => step.stage,
            PromptOrigin::Group(_) => 0,
        }
    }
}
impl From<WaitingTarget> for TargetPrompt {
    fn from(step: WaitingTarget) -> Self {
        Self {
            input: step.input,
            ability: step.ability,
            origin: PromptOrigin::Admitted(step),
        }
    }
}

pub(super) struct GroupAim {
    prompt: TargetPrompt,
    entities: Vec<EntityId>,
}

impl CanvasCast {
    /// Refresh once per committed logic frame. The original authorized
    /// selection can only shrink before a local target is confirmed.
    pub(super) fn reconcile_group(&mut self, host: &SessionHost) {
        if let Some(group) = &mut self.group {
            group
                .entities
                .retain(|&entity| host.sim().owner(entity) == Some(LOCAL_HOUSE));
            if group.entities.is_empty() {
                self.group = None;
            }
        }
    }

    pub fn prompt(&self, host: &SessionHost) -> Option<TargetPrompt> {
        self.group
            .as_ref()
            .map(|group| group.prompt)
            .or_else(|| self.current(host).map(Into::into))
    }

    pub fn refresh_prompt(&mut self, host: &SessionHost) -> Option<TargetPrompt> {
        if let Some(group) = &self.group {
            return Some(group.prompt);
        }
        self.refresh(host).map(Into::into)
    }

    pub fn dispatch(
        &mut self,
        host: &SessionHost,
        ability: AbilityId,
        entities: Vec<EntityId>,
        queue: &mut VecDeque<PendingInput>,
    ) -> bool {
        let Some(def) = host.rules().abilities.get(ability.0 as usize) else {
            return false;
        };
        if self.active() || def.activation.dispatch.is_none() || entities.is_empty() {
            return false;
        }
        let input = def
            .cast_steps
            .first()
            .and_then(|id| host.rules().cast_steps[id.0 as usize].input);
        if let Some(input) = input {
            self.aim_serial = self.aim_serial.wrapping_add(1);
            self.contextual = None;
            self.group = Some(GroupAim {
                prompt: TargetPrompt {
                    ability,
                    input,
                    origin: PromptOrigin::Group(self.aim_serial),
                },
                entities,
            });
        } else {
            queue.push_back(PendingInput::Ability(Command::DispatchAbility {
                house: LOCAL_HOUSE,
                entities,
                ability,
                target: None,
            }));
        }
        true
    }

    pub(super) fn submit_group(
        &mut self,
        host: &SessionHost,
        target: AbilityTarget,
        queue: &mut VecDeque<PendingInput>,
    ) -> bool {
        let Some(group) = self.group.as_ref() else {
            return false;
        };
        let ability = group.prompt.ability;
        let mut work = engine_sim::MAX_UI_BUTTON_CONDITION_WORK;
        if !host
            .sim()
            .observe_dispatch(
                LOCAL_HOUSE,
                &group.entities,
                ability,
                Some(target),
                &mut work,
            )
            .is_ok_and(|s| s.estimated.unwrap_or(s.ready) > 0)
        {
            return false;
        }
        let entities = self.group.take().unwrap().entities;
        queue.push_back(PendingInput::Ability(Command::DispatchAbility {
            house: LOCAL_HOUSE,
            entities,
            ability,
            target: Some(target),
        }));
        true
    }
}
