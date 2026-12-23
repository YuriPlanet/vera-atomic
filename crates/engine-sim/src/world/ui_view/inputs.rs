// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exact read sets for stable house predicates. They belong to the caller's
//! session, not the simulation or its hash. Dynamic predicates never opt in.
use super::*;
use engine_schema::{AbilitySubject, ConditionId};

pub struct UiHouseInputs {
    owner: HouseId,
    admission: Option<AbilityId>,
    inputs: Vec<Input>,
}

enum Input {
    Balance(CounterId, i64),
    Tag(TagId, bool),
    Provider(TagId, bool),
}

impl UiHouseInputs {
    /// The caller must discard the set on session replacement. A hit never
    /// authorizes a command. Every new order still runs the full admission.
    pub fn unchanged(&self, sim: &Sim, observer: HouseId, work: &mut usize) -> bool {
        let Some(rest) = work.checked_sub(self.inputs.len().max(1)) else {
            return false;
        };
        *work = rest;
        if self.owner != observer || sim.ui_house(observer).is_err() {
            return false;
        }
        if let Some(id) = self.admission
            && sim
                .direct_ability_gate(observer, CastActor::House(observer), id)
                .is_err()
        {
            return false;
        }
        let target = SlotTarget::House(observer);
        self.inputs.iter().all(|input| match *input {
            Input::Balance(id, old) => sim.counter_slot(target, id) == Some(old),
            Input::Tag(id, old) => sim.has_tag_slot(target, id) == old,
            Input::Provider(id, old) => sim.house_has_tagged_entity(observer, id) == old,
        })
    }

    fn balance(&mut self, sim: &Sim, counter: CounterId) -> Option<()> {
        let old = sim.counter_slot(SlotTarget::House(self.owner), counter)?;
        self.inputs.push(Input::Balance(counter, old));
        Some(())
    }

    fn value(&mut self, sim: &Sim, value: ValueInput) -> Option<()> {
        match value {
            ValueInput::Integer(_) => Some(()),
            ValueInput::Counter(ActorSelector::OwnerHouse | ActorSelector::CasterHouse, id) => {
                self.balance(sim, id)
            }
            _ => None,
        }
    }

    fn collect(&mut self, sim: &Sim, op: Condition) -> Option<()> {
        match op {
            Condition::Always => (),
            Condition::CompareValue { left, right, .. } => {
                self.value(sim, left)?;
                self.value(sim, right)?;
            }
            Condition::HasTag {
                actor: ActorSelector::OwnerHouse | ActorSelector::CasterHouse,
                tag,
                ..
            } => {
                self.inputs.push(Input::Tag(
                    tag,
                    sim.has_tag_slot(SlotTarget::House(self.owner), tag),
                ));
            }
            Condition::OwnerHasEntityWithTag(tag) => {
                self.inputs.push(Input::Provider(
                    tag,
                    sim.house_has_tagged_entity(self.owner, tag),
                ));
            }
            _ => return None,
        }
        Some(())
    }
    fn capture(mut self, sim: &Sim, roots: &[Condition], work: &mut usize) -> Option<Self> {
        // Share one analysis budget across the whole panel. A miss only
        // disables reuse. It cannot alter the next button's evaluation budget.
        conditions::visit_bounded(&sim.rules, roots, work, |leaf| {
            self.collect(sim, leaf).is_some()
        })
        .ok()?;
        Some(self)
    }
}

impl Sim {
    /// Only capture a successfully observed predicate.
    pub fn house_condition_inputs(
        &self,
        owner: HouseId,
        id: ConditionId,
        work: &mut usize,
    ) -> Option<UiHouseInputs> {
        self.ui_house(owner).ok()?;
        UiHouseInputs {
            owner,
            admission: None,
            inputs: Vec::new(),
        }
        .capture(self, &[Condition::Ref(id)], work)
    }

    /// Guard the same admission prefix as the authoritative command, then
    /// track all start conditions (including short-circuited branches) and costs.
    pub fn house_ability_inputs(
        &self,
        owner: HouseId,
        id: AbilityId,
        work: &mut usize,
    ) -> Option<UiHouseInputs> {
        self.ui_house(owner).ok()?;
        let def = self.rules.abilities.get(id.0 as usize)?;
        if def.activation.subject != AbilitySubject::House || def.start_conditions.is_empty() {
            return None;
        }
        self.direct_ability_gate(owner, CastActor::House(owner), id)
            .ok()?;
        let mut watch = UiHouseInputs {
            owner,
            admission: Some(id),
            inputs: Vec::new(),
        };
        for cost in def.costs() {
            *work = work.checked_sub(1)?;
            watch.balance(self, cost.counter)?;
        }
        watch.capture(self, &def.start_conditions, work)
    }
}
