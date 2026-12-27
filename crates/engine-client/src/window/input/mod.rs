// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{collections::VecDeque, io};

use crate::session::SessionHost;
use engine_sim::{AbilityTarget, Command};

use crate::{app::session::Order, window::sidebar::WaitingTarget};

#[cfg(test)]
mod tests;

type TargetSubmission = (WaitingTarget, AbilityTarget);
type ResolvedInput = (Vec<Command>, Option<TargetSubmission>);

pub(super) enum PendingInput {
    Map(Order),
    Moves(Vec<Command>),
    Ability(Command),
    CastTarget {
        step: WaitingTarget,
        target: AbilityTarget,
    },
}

impl PendingInput {
    pub(super) fn resolve(self, host: &SessionHost) -> io::Result<Option<ResolvedInput>> {
        Ok(match self {
            Self::Map(order) => Some((vec![order.command()?], None)),
            Self::Moves(commands) => (!commands.is_empty()).then_some((commands, None)),
            Self::Ability(command) => Some((vec![command], None)),
            Self::CastTarget { step, target } => step
                .is_current(host)
                .then(|| (vec![step.choose(target)], Some((step, target)))),
        })
    }
}

pub(super) fn queue_target(
    queue: &mut VecDeque<PendingInput>,
    step: WaitingTarget,
    target: AbilityTarget,
) {
    let cancel = step.cancel();
    if !queue.iter().any(|input| match input {
        PendingInput::CastTarget { step: queued, .. } => *queued == step,
        PendingInput::Ability(queued) => *queued == cancel,
        PendingInput::Map(_) | PendingInput::Moves(_) => false,
    }) {
        queue.push_back(PendingInput::CastTarget { step, target });
    }
}

pub(super) fn queue_cancel(queue: &mut VecDeque<PendingInput>, cancel: Command) {
    queue.retain(
        |input| !matches!(input, PendingInput::CastTarget { step, .. } if step.cancel() == cancel),
    );
    if !queue
        .iter()
        .any(|input| matches!(input, PendingInput::Ability(queued) if *queued == cancel))
    {
        queue.push_back(PendingInput::Ability(cancel));
    }
}
