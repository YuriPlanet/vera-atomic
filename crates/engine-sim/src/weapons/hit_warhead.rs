// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Conservative extraction of a weapon's explicit target-damage warhead.
use super::*;
use engine_schema::{EventOp, WarheadId};

pub(super) fn resolve(rules: &Rules, roots: &[Effect], global_impact: bool) -> Option<WarheadId> {
    let effects = leaves(rules, roots)?;
    if let [Effect::SpawnEntity(template)] = effects.as_slice() {
        // Global impact subscribers may add an independent hit.
        if global_impact {
            return None;
        }
        let projectile = rules.templates().get(template.0 as usize)?;
        let mut impact = Vec::new();
        for id in &projectile.events {
            let event = rules.rules().get(id.0 as usize)?;
            if event.event == EventOp::ReachTarget {
                let found = leaves(rules, &event.effects)?;
                if found.len() > MAX_FRAME_EFFECT_WORK.saturating_sub(impact.len()) {
                    return None;
                }
                impact.extend(found);
            }
        }
        return single_warhead(&impact, true);
    }
    single_warhead(&effects, false)
}

fn leaves(rules: &Rules, roots: &[Effect]) -> Option<Vec<Effect>> {
    if roots.len() > MAX_FRAME_EFFECT_WORK {
        return None;
    }
    let mut stack = roots.to_vec();
    let mut remaining = MAX_FRAME_EFFECT_WORK;
    let mut result = Vec::new();
    while let Some(effect) = stack.pop() {
        remaining = remaining.checked_sub(1)?;
        if let Effect::Ref(id) = effect {
            let def = rules.effects.get(id.0 as usize)?;
            let count = usize::from(def.op.is_some()) + def.sequence.len() + def.set.len();
            if count > remaining.saturating_sub(stack.len()) {
                return None;
            }
            stack.extend(def.op);
            stack.extend(def.sequence.iter().copied().map(Effect::Ref));
            stack.extend(def.set.iter().copied().map(Effect::Ref));
        } else {
            result.push(effect);
        }
    }
    Some(result)
}

fn single_warhead(effects: &[Effect], projectile: bool) -> Option<WarheadId> {
    let mut result = None;
    for effect in effects {
        match *effect {
            Effect::DealDamage(ActorSelector::Target, _, Some(id), _) => {
                if result.is_some_and(|previous| previous != id) {
                    return None;
                }
                result = Some(id);
            }
            Effect::DestroyEntity(ActorSelector::Self_) if projectile => {}
            // A mixed or untargeted graph can still produce other effects.
            _ => return None,
        }
    }
    result
}

impl Sim {
    pub(super) fn automatic_hit_possible(
        &self,
        ability: AbilityId,
        target: SlotHandle,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some(warhead) = self.weapons.hit_warheads[ability.0 as usize] else {
            return Ok(true);
        };
        let template = self.entities.templates[target.slot as usize];
        let armor = self.rules.templates()[template.0 as usize].armor;
        self.rules
            .armor_factor_bounded(Some(warhead), armor, budget)
            .map(|factor| factor != 0)
            .ok_or(())
    }
}
