// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Summaries only. Never cache an order, its recipients or permission to cast.
use super::*;
use engine_schema::{AbilityId, ConditionId};
use engine_sim::{MAX_UI_BUTTON_CONDITION_WORK, UiHouseInputs};

#[derive(Default)]
pub(super) struct Queries {
    actors: BTreeMap<AbilityId, Memo<ButtonSummary>>,
    conditions: BTreeMap<ConditionId, Memo<Option<bool>>>,
    analysis: usize,
    #[cfg(test)]
    pub(super) evaluations: (usize, usize),
}

#[derive(Default, Clone, Copy)]
pub(super) struct ButtonSummary {
    pub(super) enabled: bool,
    pub(super) counts: Option<engine_sim::DispatchSummary>,
    pub(super) focus: Option<EntityId>,
}

struct Memo<V> {
    frame: u64,
    value: V,
    before: usize,
    after: usize,
    inputs: Option<UiHouseInputs>,
}

impl<V: Copy> Memo<V> {
    fn reuse(&mut self, host: &SessionHost, work: &mut usize, analysis: &mut usize) -> Option<V> {
        let sim = host.sim();
        if self.frame != sim.frame() {
            // Preserve the exact full traversal budget even on hits. Never
            // reuse a truncated prefix after an earlier widget changed cost.
            if *work != self.before || !self.inputs.as_ref()?.unchanged(sim, LOCAL_HOUSE, analysis)
            {
                return None;
            }
            *work = self.after;
            self.frame = sim.frame();
        }
        Some(self.value)
    }
}

impl Queries {
    pub(super) fn begin(&mut self) {
        self.analysis = MAX_UI_BUTTON_CONDITION_WORK;
    }

    #[cfg(test)]
    pub(super) fn counts(&self) -> (usize, usize) {
        (self.actors.len(), self.conditions.len())
    }

    pub(super) fn condition(
        &mut self,
        host: &SessionHost,
        id: ConditionId,
        work: &mut usize,
    ) -> Option<bool> {
        if let Some(memo) = self.conditions.get_mut(&id)
            && let Some(hit) = memo.reuse(host, work, &mut self.analysis)
        {
            return hit;
        }
        #[cfg(test)]
        {
            self.evaluations.1 += 1;
        }
        let sim = host.sim();
        let before = *work;
        let value = sim.observe_house_condition(LOCAL_HOUSE, id, work).ok();
        let inputs =
            value.and_then(|_| sim.house_condition_inputs(LOCAL_HOUSE, id, &mut self.analysis));
        self.conditions.insert(
            id,
            Memo {
                frame: sim.frame(),
                before,
                after: *work,
                value,
                inputs,
            },
        );
        value
    }

    pub(super) fn project(
        &mut self,
        host: &SessionHost,
        selection: &BTreeSet<Handle>,
        id: AbilityId,
        work: &mut usize,
    ) -> ButtonSummary {
        if let Some(memo) = self.actors.get_mut(&id)
            && let Some(hit) = memo.reuse(host, work, &mut self.analysis)
        {
            return hit;
        }
        #[cfg(test)]
        {
            self.evaluations.0 += 1;
        }
        let before = *work;
        let view = ability_button(host, selection, id, work);
        let value = ButtonSummary {
            enabled: view.intent.is_some(),
            counts: view.counts,
            focus: view.focus,
        };
        let sim = host.sim();
        let inputs = sim.house_ability_inputs(LOCAL_HOUSE, id, &mut self.analysis);
        self.actors.insert(
            id,
            Memo {
                frame: sim.frame(),
                before,
                after: *work,
                value,
                inputs,
            },
        );
        value
    }
}
