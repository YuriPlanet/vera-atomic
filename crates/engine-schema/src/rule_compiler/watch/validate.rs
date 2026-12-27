// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared by the text compiler, runtime rule loader and sparse wake-up index.

use super::*;
use crate::{CounterId, Scope, TagId};
use std::collections::BTreeSet;

/// Each dependency is a concrete change source. No polling or lottery is
/// implied by compiling an event or by traversing its named conditions.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum WatchDependency {
    Counter(ActorSelector, CounterId),
    Tag(ActorSelector, TagId),
    Owned(TagId),
}

impl EventDef {
    pub(crate) fn validate_watch(&self, t: &TypedTables) -> Result<(), &'static str> {
        let receipt_subject = match self.event {
            EventOp::Receipt(origin, stage) => {
                if !self.global || !self.templates.is_empty() {
                    return Err("OnReceipt needs a global subscription without template mounts");
                }
                let Some(EventDef {
                    event: EventOp::Watch(watch),
                    effects,
                    ..
                }) = t.events.get(origin.0 as usize)
                else {
                    return Err("OnReceipt must reference an OnWatch event");
                };
                if watch.until == WatchUntil::Dispatch {
                    return Err("OnReceipt requires a tracked operation");
                }
                if stage == ReceiptStage::Released && watch.until != WatchUntil::Released {
                    return Err("Released receipt requires Watch.Until=Released");
                }
                Some(watch.request(t, effects)?.1)
            }
            EventOp::Watch(watch) => {
                if self.global != self.templates.is_empty()
                    || !self.global && watch.scope != WatchScope::Entity
                {
                    return Err(
                        "OnWatch needs Global=yes or an Entity-scoped template subscription, not both",
                    );
                }
                if let Some(id) = watch.filter {
                    let filter = t.filters.get(id.0 as usize).ok_or("invalid Watch.Filter")?;
                    if !filter.conditions.is_empty() {
                        return Err("Watch.Filter only accepts observed relations and static tags");
                    }
                }
                self.watch_dependencies(t)?;
                if watch.until != WatchUntil::Dispatch {
                    watch.validate_request(t, &self.effects)?;
                }
                None
            }
            _ => return Ok(()),
        };
        self.validate_event_bindings(t, receipt_subject)
    }

    /// Pure, deterministic dependencies of both the enabled gate and predicate.
    /// Watched regions and observation changes use their own spatial index.
    pub fn watch_dependencies(
        &self,
        t: &TypedTables,
    ) -> Result<Vec<WatchDependency>, &'static str> {
        let EventOp::Watch(watch) = self.event else {
            return Ok(Vec::new());
        };
        let mut stack = self.conditions.clone();
        stack.extend(watch.enabled.map(ConditionOp::Ref));
        WatchDependency::collect(t, watch.scope, stack)
    }
}

impl WatchDependency {
    /// Compile the observable inputs of conditions shared by watches and
    /// sensor gates. An opaque gate needs its own source of invalidation.
    pub fn collect(
        t: &TypedTables,
        scope: WatchScope,
        mut stack: Vec<ConditionOp>,
    ) -> Result<Vec<Self>, &'static str> {
        let mut dependencies = Dependencies {
            tables: t,
            scope,
            output: BTreeSet::new(),
        };
        let mut seen = BTreeSet::new();
        while let Some(condition) = stack.pop() {
            match condition {
                ConditionOp::Always => {}
                ConditionOp::HasTag { actor, tag, .. } => {
                    dependencies.actor(actor)?;
                    dependencies.output.insert(WatchDependency::Tag(actor, tag));
                }
                ConditionOp::OwnerHasEntityWithTag(tag) => dependencies.owned(tag)?,
                ConditionOp::CompareValue { left, right, .. } => {
                    dependencies.value(left)?;
                    dependencies.value(right)?;
                }
                ConditionOp::Ref(id) => {
                    if !seen.insert(id) {
                        continue;
                    }
                    let def = t
                        .conditions
                        .get(id.0 as usize)
                        .ok_or("invalid watch condition")?;
                    stack.extend(def.op);
                    stack.extend(
                        def.all
                            .iter()
                            .chain(&def.any)
                            .copied()
                            .chain(def.not)
                            .map(ConditionOp::Ref),
                    );
                }
                _ => {
                    return Err(
                        "watch conditions require deterministic, observable change sources",
                    );
                }
            }
        }
        Ok(dependencies.output.into_iter().collect())
    }
}

struct Dependencies<'a> {
    tables: &'a TypedTables,
    scope: WatchScope,
    output: BTreeSet<WatchDependency>,
}

impl Dependencies<'_> {
    fn actor(&self, a: ActorSelector) -> Result<Scope, &'static str> {
        match a {
            ActorSelector::Global => Ok(Scope::Global),
            ActorSelector::OwnerHouse | ActorSelector::CasterHouse
                if self.scope != WatchScope::Global =>
            {
                Ok(Scope::House)
            }
            ActorSelector::Self_ if self.scope == WatchScope::Entity => Ok(Scope::Entity),
            _ => Err("unavailable watch condition actor"),
        }
    }

    fn owned(&mut self, tag: TagId) -> Result<(), &'static str> {
        self.actor(ActorSelector::OwnerHouse)?;
        self.output.insert(WatchDependency::Owned(tag));
        Ok(())
    }

    fn counter(&mut self, a: ActorSelector, id: CounterId) -> Result<(), &'static str> {
        let scope = self.actor(a)?;
        if self
            .tables
            .counters
            .get(id.0 as usize)
            .is_none_or(|c| c.scope != scope)
        {
            return Err("watch counter scope does not match its actor");
        }
        self.output.insert(WatchDependency::Counter(a, id));
        Ok(())
    }

    fn value(&mut self, v: ValueInput) -> Result<(), &'static str> {
        match v {
            ValueInput::Integer(_) => {}
            ValueInput::Counter(a, c) => self.counter(a, c)?,
            ValueInput::Expr(id) => {
                let exp = self
                    .tables
                    .value_exprs
                    .get(id.0 as usize)
                    .ok_or("invalid watch expression")?;
                for &op in &exp.ops {
                    match op {
                        ValueOp::OwnedCount(ActorSelector::OwnerHouse, tag) => self.owned(tag)?,
                        ValueOp::Counter(a, c) => self.counter(a, c)?,
                        ValueOp::Constant(_)
                        | ValueOp::Integer(_)
                        | ValueOp::Add
                        | ValueOp::Sub
                        | ValueOp::Mul
                        | ValueOp::Div
                        | ValueOp::PowInt
                        | ValueOp::Min
                        | ValueOp::Max
                        | ValueOp::Clamp
                        | ValueOp::Floor
                        | ValueOp::IfGte => {}
                        _ => {
                            return Err(
                                "watch values require deterministic arithmetic, counters or owned counts",
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

/// Only direct aliases preserve one-to-one causality. A sequence, set,
/// weighted choice or fan-out cannot attest to one tracked submission.
fn leaf(t: &TypedTables, mut op: EffectOp) -> Result<EffectOp, &'static str> {
    for _ in 0..=t.effects.len() {
        let EffectOp::Ref(id) = op else { return Ok(op) };
        op = t
            .effects
            .get(id.0 as usize)
            .and_then(|e| e.op)
            .ok_or("tracked effect must be a single operation")?;
    }
    Err("recursive tracked effect")
}

impl WatchDef {
    fn request(
        self,
        t: &TypedTables,
        effects: &[EffectOp],
    ) -> Result<(crate::AbilityId, AbilitySubject), &'static str> {
        use ActorSelector::*;
        let [effect] = effects else {
            return Err("tracked OnWatch requires exactly one enqueue effect");
        };
        Ok(match leaf(t, *effect)? {
            EffectOp::EnqueueAbility(Self_, id) if self.scope == WatchScope::Entity => {
                (id, AbilitySubject::Entity)
            }
            EffectOp::EnqueueAbility(OwnerHouse | CasterHouse, id)
                if self.scope != WatchScope::Global =>
            {
                (id, AbilitySubject::House)
            }
            EffectOp::VisitOwned(OwnerHouse | CasterHouse, _, child)
                if self.scope != WatchScope::Global =>
            {
                let EffectOp::EnqueueAbility(Target, id) = leaf(t, EffectOp::Ref(child))? else {
                    return Err(
                        "tracked Eff_VisitOwned must enqueue exactly one ability on Target",
                    );
                };
                (id, AbilitySubject::Entity)
            }
            _ => return Err("tracked watch needs Eff_EnqueueAbility on an available subject"),
        })
    }

    fn validate_request(self, t: &TypedTables, effects: &[EffectOp]) -> Result<(), &'static str> {
        let (ability, subject) = self.request(t, effects)?;
        let a = t
            .abilities
            .get(ability.0 as usize)
            .ok_or("invalid watched ability")?;
        if a.activation.subject != subject {
            return Err("watched request actor and ability subject differ");
        }
        a.validate_enqueue_inputs(&t.cast_steps)?;
        if self.until == WatchUntil::Released
            && (!a.uses_exits()
                || a.queue_manager.is_none()
                || a.produce_entity
                    .and_then(|id| t.entities.get(id.0 as usize))
                    .is_none_or(|p| p.blueprint))
        {
            return Err("Watch.Until=Released requires a queued, non-blueprint exit product");
        }
        Ok(())
    }
}
