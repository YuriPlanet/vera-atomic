// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ephemeral feedback for the submitting house only. Watching a queue and
//! its promoted cast uses the same operation handle through the last owner.
use super::{MAX_PRESENTATION_EVENTS_PER_FRAME, PresentationCapture};
use crate::{HouseId, OperationId, Sim, operation_store::OperationHandle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationPhase {
    /// Admitted. A commit or terminal event can follow in this same frame.
    Waiting,
    FirstEffect,
    Completed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationFeedback {
    pub issued_frame: u64,
    pub command: usize,
    pub ability: engine_schema::AbilityId,
    pub operation: OperationId,
    pub phase: OperationPhase,
}

#[derive(Default)]
pub(super) struct Observations {
    watched: Vec<Option<(u32, HouseId, OperationFeedback)>>,
    changes: Vec<(HouseId, OperationFeedback)>,
}
impl Observations {
    pub(super) fn begin_frame(&mut self) {
        self.changes.clear();
    }
}

impl PresentationCapture {
    pub(crate) fn watch_request(
        &mut self,
        handle: OperationHandle,
        house: HouseId,
        issued_frame: u64,
        command: usize,
        operation: OperationId,
        ability: engine_schema::AbilityId,
    ) {
        let index = handle.slot as usize;
        let update = OperationFeedback {
            issued_frame,
            command,
            ability,
            operation,
            phase: OperationPhase::Waiting,
        };
        if self.operations.watched.len() <= index {
            self.operations.watched.resize(index + 1, None);
        }
        self.operations.watched[index] = Some((handle.generation, house, update));
        self.publish(house, update);
    }

    pub(crate) fn transition(&mut self, handle: OperationHandle, phase: OperationPhase) {
        let Some(entry) = self.operations.watched.get_mut(handle.slot as usize) else {
            return;
        };
        let Some((generation, house, mut update)) = *entry else {
            return;
        };
        if generation != handle.generation || update.phase == phase {
            return;
        }
        update.phase = phase;
        *entry = match phase {
            OperationPhase::FirstEffect => Some((generation, house, update)),
            OperationPhase::Completed | OperationPhase::Cancelled => None,
            OperationPhase::Waiting => unreachable!(),
        };
        self.publish(house, update);
    }

    fn publish(&mut self, house: HouseId, update: OperationFeedback) {
        if self.operations.changes.len() < MAX_PRESENTATION_EVENTS_PER_FRAME {
            self.operations.changes.push((house, update));
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }
}
impl Sim {
    /// The public part of a successful request, never its order, house, or target.
    pub fn broadcast_activations(
        &self,
        observer: HouseId,
    ) -> impl Iterator<Item = engine_schema::AbilityId> + '_ {
        self.presentation
            .iter()
            .filter(move |_| self.house_setup.get(observer.0 as usize).is_some())
            .flat_map(|p| p.operations.changes.iter())
            .filter_map(move |(_, update)| {
                (update.phase == OperationPhase::FirstEffect
                    && self.rules.abilities[update.ability.0 as usize]
                        .activation
                        .public_activation)
                    .then_some(update.ability)
            })
    }

    /// Changes committed this frame. Use the trusted local observer. Admission
    /// without a terminal change is still outstanding. No target is disclosed.
    pub fn operation_feedback(
        &self,
        observer: HouseId,
    ) -> impl Iterator<Item = OperationFeedback> + '_ {
        self.presentation
            .iter()
            .flat_map(|p| p.operations.changes.iter())
            .filter_map(move |&(owner, update)| (owner == observer).then_some(update))
    }
}
