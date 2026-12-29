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
            | Condition::FramePhase { .. }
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
            | Condition::HasAttachments(
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
            )
            | Condition::InPassRange(
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
                _,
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
                actor:
                    ActorSelector::Self_
                    | ActorSelector::Source
                    | ActorSelector::Target
                    | ActorSelector::OwnerHouse
                    | ActorSelector::CasterHouse
                    | ActorSelector::OwnerAlliance
                    | ActorSelector::OwnerSide
                    | ActorSelector::Global,
                ..
            } => true,
            Condition::CompareValue { left, right, .. } => {
                values::value_supported(rules, left, false)
                    && values::value_supported(rules, right, false)
            }
            Condition::SameAlliance(a, b) | Condition::SameOwner(a, b) => {
                a.resolves_owner() && b.resolves_owner()
            }
            Condition::CanEnterContainer(a, b) | Condition::Contains(a, b) => {
                let entity = |actor| {
                    matches!(
                        actor,
                        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                    )
                };
                entity(a) && entity(b)
            }
            Condition::OwnerHasEntityWithTag(_) => true,
            Condition::OwnerBound(a) | Condition::OwnerLinksGte(a, _) => matches!(
                a,
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
            ),
            Condition::WeaponEngaged(a) => matches!(
                a,
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
            ),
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

/// An immutable query resolves status overrides once for all non-self targets.
#[derive(Clone, Copy)]
pub(crate) struct ImplicitRelation {
    actor: Option<SlotHandle>,
    alliance: u32,
    own: Relation,
    other: Option<Relation>,
}

impl ImplicitRelation {
    #[inline]
    pub(crate) fn accepts(self, sim: &Sim, slot: u32) -> bool {
        // The spatial index resolves only the current generation. A live
        // source with the same slot must be the same entity.
        if self.actor.is_some_and(|e| e.slot == slot) {
            return self.own == Relation::Self_;
        }
        let Some(expected) = self.other else {
            return true;
        };
        let Some(owner) = sim.entities.owners.get(slot as usize) else {
            return false;
        };
        sim.relation_to(self.alliance, *owner) == expected
    }
}

impl Sim {
    #[inline]
    fn relation_to(&self, alliance: u32, owner: HouseId) -> Relation {
        if alliance == self.house_setup[owner.0 as usize].alliance {
            Relation::Ally
        } else {
            Relation::Enemy
        }
    }

    fn other_relation(&self, source: CastActor, default: Relation) -> Option<Relation> {
        if default == Relation::Enemy
            && let Some(actor) = source.entity()
        {
            self.automatic_relation(actor)
        } else {
            Some(default)
        }
    }

    pub(crate) fn implicit_relation(
        &self,
        source: CastActor,
        filter: Option<&FilterDef>,
        default: Option<Relation>,
    ) -> Option<ImplicitRelation> {
        let own = default?;
        filter.filter(|f| f.allow_relation.is_empty())?;
        let owner = match source {
            CastActor::Entity(e) => self.owner_slot(e)?,
            CastActor::House(h) => h,
        };
        Some(ImplicitRelation {
            actor: source.entity(),
            alliance: self.house_setup.get(owner.0 as usize)?.alliance,
            own,
            other: self.other_relation(source, own),
        })
    }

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
        source: impl Into<CastActor>,
        target: SlotHandle,
        default_relation: Option<Relation>,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let source = source.into();
        let relation = if source.entity() == Some(target) {
            Relation::Self_
        } else {
            let a = match source {
                CastActor::Entity(e) => self.entities.owners[e.slot as usize],
                CastActor::House(h) => h,
            };
            let b = self.entities.owners[target.slot as usize];
            self.relation_to(self.house_setup[a.0 as usize].alliance, b)
        };
        let default_relation = if relation != Relation::Self_
            && filter.is_some_and(|f| f.allow_relation.is_empty())
            && let Some(default) = default_relation
        {
            self.other_relation(source, default)
        } else {
            default_relation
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
        if !Self::eligibility(
            filter,
            Some(relation),
            default_relation,
            budget,
            |tag, _| Ok(self.has_tag_slot(SlotTarget::Entity(target), tag)),
        )? {
            return Ok(false);
        }
        for &condition in &filter.conditions {
            if !self.target_condition(event, condition, budget)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn eligibility(
        filter: &FilterDef,
        relation: Option<Relation>,
        default_relation: Option<Relation>,
        budget: &mut usize,
        has_tag: impl Fn(TagId, &mut usize) -> Result<bool, ()>,
    ) -> Result<bool, ()> {
        if filter.allow_relation.is_empty() {
            if default_relation.is_some_and(|expected| relation != Some(expected)) {
                return Ok(false);
            }
        } else {
            let mut found = false;
            for &allowed in &filter.allow_relation {
                spend(budget)?;
                if Some(allowed) == relation {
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
            if !has_tag(tag, budget)? {
                return Ok(false);
            }
        }
        for &tag in &filter.forbid_tags {
            spend(budget)?;
            if has_tag(tag, budget)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// A context action must never turn a hidden tag, owner or conditional
    /// modifier into a probe. Only the uniform's static traits are public.
    pub(crate) fn apparent_filter_matches(
        &self,
        observer: HouseId,
        face: ObservedIdentity,
        filter: &FilterDef,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if !filter.conditions.is_empty() {
            return Ok(false);
        }
        let relation = face.owner.map(|owner| {
            if self.house_setup[observer.0 as usize].alliance
                == self.house_setup[owner.0 as usize].alliance
            {
                Relation::Ally
            } else {
                Relation::Enemy
            }
        });
        Self::eligibility(filter, relation, None, budget, |tag, budget| {
            for &candidate in &self.rules.templates()[face.template.0 as usize].tags {
                spend(budget)?;
                if candidate == tag {
                    return Ok(true);
                }
            }
            Ok(false)
        })
    }
}
