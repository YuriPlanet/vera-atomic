// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Conservative, bounded analysis of effects reachable from a ground order.
use super::*;

#[derive(Default)]
pub(super) struct GroundGraph {
    seen: Vec<u32>,
    stamp: u32,
    pending: Vec<Effect>,
}

impl GroundGraph {
    pub(super) fn possible(&mut self, rules: &Rules, roots: &[Effect], target_bound: bool) -> bool {
        self.seen.resize(rules.effects.len(), 0);
        if self.stamp == u32::MAX {
            self.seen.fill(0);
            self.stamp = 0;
        }
        self.stamp += 1;
        self.pending.clear();
        let mut remaining = MAX_FRAME_EFFECT_WORK;
        if roots.len() > remaining {
            return true;
        }
        self.pending.extend(roots.iter().copied());
        while let Some(effect) = self.pending.pop() {
            let Some(next) = remaining.checked_sub(1) else {
                return true;
            };
            remaining = next;
            match effect {
                Effect::Ref(id) => {
                    let index = id.0 as usize;
                    let Some(def) = rules.effects.get(index) else {
                        return true;
                    };
                    if self.seen[index] == self.stamp {
                        continue;
                    }
                    self.seen[index] = self.stamp;
                    let count = usize::from(def.op.is_some())
                        .saturating_add(def.set.len())
                        .saturating_add(def.sequence.len());
                    // Cap the frontier as well as visits, including repeated edges.
                    if count > remaining.saturating_sub(self.pending.len()) {
                        return true;
                    }
                    if let Some(op) = def.op {
                        self.pending.push(op);
                    }
                    self.pending
                        .extend(def.set.iter().copied().map(Effect::Ref));
                    self.pending
                        .extend(def.sequence.iter().copied().map(Effect::Ref));
                }
                Effect::SearchArea(ActorSelector::Target, _, _) if !target_bound => {}
                Effect::SearchArea(..) => return true,
                effect if leaf_possible(rules, effect, target_bound) => return true,
                _ => {}
            }
        }
        false
    }
}

fn leaf_possible(rules: &Rules, effect: Effect, target_bound: bool) -> bool {
    let bound = |actor| target_bound || actor != ActorSelector::Target;
    match effect {
        Effect::DealDamage(
            _,
            engine_schema::ValueInput::Counter(ActorSelector::Target, _),
            _,
            _,
        )
        | Effect::Heal(_, engine_schema::ValueInput::Counter(ActorSelector::Target, _))
        | Effect::AddCounter {
            delta: engine_schema::ValueInput::Counter(ActorSelector::Target, _),
            ..
        }
        | Effect::SetCounter(_, _, engine_schema::ValueInput::Counter(ActorSelector::Target, _))
            if !target_bound =>
        {
            false
        }
        Effect::DealDamage(ActorSelector::Target, engine_schema::ValueInput::Integer(0), _, _) => {
            false
        }
        Effect::DealDamage(ActorSelector::Target, _, warhead, source) if !target_bound => {
            source.is_none_or(bound)
                && warhead.is_some_and(|id| {
                    rules
                        .warheads
                        .get(id.0 as usize)
                        .is_none_or(|def| def.cell_spread > 0)
                })
        }
        Effect::DealDamage(_, _, _, Some(ActorSelector::Target)) if !target_bound => false,
        Effect::SetTag { actor, .. } | Effect::AddCounter { actor, .. } => bound(actor),
        Effect::SetCounter(actor, ..)
        | Effect::ResetCounter(actor, ..)
        | Effect::EnqueueAbility(actor, ..)
        | Effect::Heal(actor, ..)
        | Effect::ApplyStatus(actor, ..)
        | Effect::RemoveStatus(actor, ..)
        | Effect::DestroyEntity(actor)
        | Effect::MoveTo(actor, ..)
        | Effect::Relocate(actor, ..)
        | Effect::SignalAfter(actor, ..)
        | Effect::SignalAfterIf(actor, ..)
        | Effect::ResetTimer(actor, ..)
        | Effect::CancelTimer(actor, ..)
        | Effect::AddTimerDuration(actor, ..)
        | Effect::ExitContainer(actor)
        | Effect::DetachEntity(actor)
        | Effect::PlaceBlueprint(actor)
        | Effect::PlaceBlueprintAt(actor, ..)
        | Effect::DefeatHouse(actor)
        | Effect::VictoryHouse(actor)
        | Effect::TransformEntity(actor, ..)
        | Effect::RecordOwner(actor)
        | Effect::RestoreOwner(actor) => bound(actor),
        Effect::ApplyTileEffect(selector, ..)
        | Effect::AddTileResource(selector, ..)
        | Effect::SearchCells(selector, ..) => match selector {
            engine_schema::CellSelector::Actor(actor) => bound(actor),
            engine_schema::CellSelector::TargetCell => true,
        },
        Effect::RevealArea { center, .. } | Effect::ShroudArea { center, .. } => match center {
            engine_schema::CellSelector::Actor(actor) => bound(actor),
            engine_schema::CellSelector::TargetCell => true,
        },
        Effect::TransferCounterScaled(from, _, to, ..)
        | Effect::EnterContainer(from, to)
        | Effect::AttachEntity(from, to)
        | Effect::TransferOwner(from, to)
        | Effect::SetModifier(from, to, ..)
        | Effect::RemoveModifier(from, to, ..) => bound(from) && bound(to),
        Effect::ApplyImpulse { actor, origin, .. } => bound(actor) && bound(origin),
        Effect::TransferTileCounter(_, actor, ..) => bound(actor),
        // Launching a projectile at a cell does not need an entity target.
        // Unknown and non-actor leaves stay conservative.
        _ => true,
    }
}
