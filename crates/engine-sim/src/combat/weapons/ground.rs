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
                Effect::Distribute(ActorSelector::Target, ..)
                | Effect::SearchArea(ActorSelector::Target, _, _)
                    if !target_bound => {}
                Effect::Distribute(..) | Effect::SearchArea(..) => return true,
                effect if leaf_possible(effect, target_bound) => return true,
                _ => {}
            }
        }
        false
    }
}

fn leaf_possible(effect: Effect, target_bound: bool) -> bool {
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
        Effect::DealDamage(ActorSelector::Target, _, _, _) if !target_bound => false,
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
        | Effect::SetTimerPaused(actor, ..)
        | Effect::CancelTimer(actor, ..)
        | Effect::AddTimerDuration(actor, ..)
        | Effect::ExitContainer(actor, _)
        | Effect::DetachEntity(actor, _)
        | Effect::PlaceBlueprint(actor)
        | Effect::PlaceBlueprintAt(actor, ..)
        | Effect::DefeatHouse(actor)
        | Effect::VictoryHouse(actor)
        | Effect::TransformEntity(actor, ..)
        | Effect::ExploreMap(actor, _)
        | Effect::Notify(_, actor, _)
        | Effect::TransferToTaggedHouse(actor, _)
        | Effect::RecordOwner(actor)
        | Effect::RestoreOwner(actor) => bound(actor),
        Effect::ApplyTileEffect(selector, ..)
        | Effect::AddField(selector, ..)
        | Effect::AddTileResource(selector, ..)
        | Effect::SearchCells(selector, ..) => match selector {
            engine_schema::CellSelector::Actor(actor) => bound(actor),
            engine_schema::CellSelector::TargetCell => true,
        },
        Effect::RevealArea {
            beneficiary: Some(actor),
            ..
        } if !bound(actor) => false,
        Effect::RevealArea { center, .. } | Effect::ShroudArea { center, .. } => match center {
            engine_schema::CellSelector::Actor(actor) => bound(actor),
            engine_schema::CellSelector::TargetCell => true,
        },
        Effect::SetAppearance(a, source) => bound(a) && source.selector().is_none_or(bound),
        Effect::TransferCounterScaled(from, _, to, ..)
        | Effect::EnterContainer(from, to)
        | Effect::AttachEntity(from, to)
        | Effect::LinkEntities(from, to, _)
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
