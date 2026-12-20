// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Shared bounded relation, tag and condition filtering for area operations.
use super::{events::Event, spatial::spend, *};
use engine_schema::{FilterDef, Relation};
pub(crate) fn condition_supported(rules: &Rules, c: Condition) -> bool {
    conditions::supported(rules, c, &|op| {
        conditions::actor_inputs_available(rules, op, &|actor| {
            !matches!(
                actor,
                ActorSelector::PreviousOwner | ActorSelector::NewOwner
            )
        }) && match op {
            Condition::Always
            | Condition::Chance { .. }
            | Condition::LinkedSurface(
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
                _,
            )
            | Condition::ContentTag(
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
                ..,
            )
            | Condition::HasContents(
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
            )
            | Condition::OnLand(
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
                _,
            )
            | Condition::OnLayer(
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
                _,
            )
            | Condition::NavigationIdle(
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
            )
            | Condition::EntityAlive(
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
            )
            | Condition::HasTag {
                actor: ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
                ..
            } => true,
            Condition::CompareValue { left, right, .. } => {
                values::value_supported(rules, left, false)
                    && values::value_supported(rules, right, false)
            }
            Condition::CanEnterContainer(a, b)
            | Condition::SameAlliance(a, b)
            | Condition::SameOwner(a, b) => {
                let entity = |actor| {
                    matches!(
                        actor,
                        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                    )
                };
                entity(a) && entity(b)
            }
            Condition::OwnerHasEntityWithTag(_) => true,
            Condition::HasStatus(actor, status) => {
                matches!(
                    actor,
                    ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                ) && rules.statuses.get(status.0 as usize).is_some()
            }
            _ => false,
        }
    })
}
pub(crate) fn supported(rules: &Rules, id: engine_schema::FilterId) -> bool {
    rules.filters.get(id.0 as usize).is_some_and(|f| {
        !f.allow_relation.contains(&Relation::Neutral)
            && f.conditions.iter().all(|&c| condition_supported(rules, c))
    })
}

impl Sim {
    pub(crate) fn target_condition(
        &self,
        event: Event,
        condition: Condition,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if let Condition::Ref(id) = condition {
            conditions::evaluate_bounded(self, event, id, budget)
        } else {
            spend(budget)?;
            self.spend_condition_work(event, condition, budget, false)?;
            Ok(self.matches(event, condition))
        }
    }
    pub(crate) fn target_filter(
        &self,
        filter: Option<&FilterDef>,
        event: Event,
        source: SlotHandle,
        target: SlotHandle,
        default_relation: Option<Relation>,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let relation = if source == target {
            Relation::Self_
        } else {
            let a = self.entities.owners[source.slot as usize];
            let b = self.entities.owners[target.slot as usize];
            if self.house_setup[a.0 as usize].alliance == self.house_setup[b.0 as usize].alliance {
                Relation::Ally
            } else {
                Relation::Enemy
            }
        };
        self.target_filter_with_relation(filter, event, target, relation, default_relation, budget)
    }

    pub(crate) fn target_filter_with_relation(
        &self,
        filter: Option<&FilterDef>,
        event: Event,
        target: SlotHandle,
        relation: Relation,
        default_relation: Option<Relation>,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some(filter) = filter else {
            return Ok(true);
        };
        if filter.allow_relation.is_empty() {
            if default_relation.is_some_and(|expected| relation != expected) {
                return Ok(false);
            }
        } else {
            let mut found = false;
            for &allowed in &filter.allow_relation {
                spend(budget)?;
                if allowed == relation {
                    found = true;
                    break;
                }
            }
            if !found {
                return Ok(false);
            }
        }
        for &tag in &filter.require_tags {
            spend(budget)?;
            if !self.has_tag_slot(SlotTarget::Entity(target), tag) {
                return Ok(false);
            }
        }
        for &tag in &filter.forbid_tags {
            spend(budget)?;
            if self.has_tag_slot(SlotTarget::Entity(target), tag) {
                return Ok(false);
            }
        }
        for &condition in &filter.conditions {
            if !self.target_condition(event, condition, budget)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
