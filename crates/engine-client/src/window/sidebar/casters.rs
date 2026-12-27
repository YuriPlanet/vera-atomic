// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::collections::BTreeMap;

/// Pick one live, local, on-map factory in stable handle order. Queue identity
/// remains attached to this factory even when its queue becomes full.
pub(super) fn entity_factory_focus(
    host: &SessionHost,
    frame: &RenderFramePacket,
    abilities: &[AbilityId],
) -> Option<EntityId> {
    let mut budget = MAX_PRODUCTION_ADMISSION_WORK;
    frame
        .entities
        .iter()
        .filter_map(|entity| {
            let id = EntityId::from_wire(entity.handle.0)?;
            if host.sim().owner(id) != Some(LOCAL_HOUSE) || host.sim().position(id).is_none() {
                return None;
            }
            let template = host.sim().template(id)?;
            let mounted = &host.rules().templates().get(template.0 as usize)?.abilities;
            if !mounted.iter().any(|ability| abilities.contains(ability)) {
                return None;
            }
            let queued = !host.sim().production_queue_is_empty(id);
            let ready = mounted
                .iter()
                .filter(|ability| abilities.contains(ability))
                .any(|ability| {
                    host.sim()
                        .observe_production_admission(LOCAL_HOUSE, id, *ability, &mut budget)
                        .is_ok_and(|ready| ready)
                });
            Some((
                if queued {
                    0
                } else if ready {
                    1
                } else {
                    2
                },
                id.to_wire(),
                id,
            ))
        })
        .min_by_key(|(rank, handle, _)| (*rank, *handle))
        .map(|(_, _, id)| id)
}

#[cfg(test)]
pub(super) fn house_casters(
    host: &SessionHost,
    frame: &RenderFramePacket,
    abilities: &[AbilityId],
) -> Vec<(Handle, u32)> {
    house_casters_bounded(host, frame, abilities, MAX_PRODUCTION_ADMISSION_WORK)
}

#[cfg(test)]
pub(super) fn house_casters_bounded(
    host: &SessionHost,
    frame: &RenderFramePacket,
    abilities: &[AbilityId],
    budget: usize,
) -> Vec<(Handle, u32)> {
    collect_casters(host, frame, abilities, budget, None, &mut BTreeMap::new())
}

pub(super) fn panel_casters(
    host: &SessionHost,
    frame: &RenderFramePacket,
    house: &[AbilityId],
    preferred: Option<engine_schema::ConditionId>,
    focus: Option<EntityId>,
    production: &[AbilityId],
    denied: &mut BTreeMap<AbilityId, engine_sim::ProductionDiagnosticKind>,
) -> Vec<(Handle, u32)> {
    let mut budget = MAX_PRODUCTION_ADMISSION_WORK;
    if let Some(factory) = focus {
        for &ability in production {
            let reason = match host.sim().observe_production_denial(
                LOCAL_HOUSE,
                factory,
                ability,
                &mut budget,
            ) {
                Ok(None) => continue,
                Ok(Some(reason)) => reason,
                Err(UiObservationError::BudgetExceeded) => {
                    engine_sim::ProductionDiagnosticKind::AdmissionWorkLimit
                }
                Err(_) => engine_sim::ProductionDiagnosticKind::InvalidFactory,
            };
            denied.insert(ability, reason);
        }
    }
    collect_casters(host, frame, house, budget, preferred, denied)
}

fn collect_casters(
    host: &SessionHost,
    frame: &RenderFramePacket,
    abilities: &[AbilityId],
    mut production_budget: usize,
    preferred: Option<engine_schema::ConditionId>,
    denied: &mut BTreeMap<AbilityId, engine_sim::ProductionDiagnosticKind>,
) -> Vec<(Handle, u32)> {
    if abilities.is_empty() {
        return Vec::new();
    }
    let rules = host.rules();
    let mut preference_budget = MAX_TACTICAL_CONDITION_WORK;
    let mut casters: BTreeMap<_, Option<(u8, Handle)>> =
        abilities.iter().map(|id| (*id, None)).collect();
    for entity in &frame.entities {
        let Some(id) = EntityId::from_wire(entity.handle.0) else {
            continue;
        };
        if host.sim().owner(id) != Some(LOCAL_HOUSE) || host.sim().position(id).is_none() {
            continue;
        }
        if let Some(template) = host
            .sim()
            .template(id)
            .and_then(|id| rules.templates().get(id.0 as usize))
        {
            // Admission can vary by product. The producer condition is the
            // same for every option on this entity, including a disabled line.
            let mut preferred_here = None;
            for ability in &template.abilities {
                let Some(caster) = casters.get_mut(ability) else {
                    continue;
                };
                let Some(def) = rules.abilities.get(ability.0 as usize) else {
                    continue;
                };
                let best_rank = if def.queue_manager.is_some() {
                    let chosen = preferred_here.get_or_insert_with(|| {
                        preferred.is_some_and(|condition| {
                            host.sim()
                                .observe_entity_condition(
                                    LOCAL_HOUSE,
                                    id,
                                    condition,
                                    &mut preference_budget,
                                )
                                .unwrap_or(false)
                        })
                    });
                    u8::from(!*chosen)
                } else {
                    0
                };
                if caster.is_some_and(|current| current <= (best_rank, entity.handle)) {
                    continue;
                }
                let rank = if def.queue_manager.is_some() {
                    match host.sim().observe_production_denial(
                        LOCAL_HOUSE,
                        id,
                        *ability,
                        &mut production_budget,
                    ) {
                        Ok(None) => {
                            denied.remove(ability);
                            best_rank
                        }
                        Ok(Some(reason)) => {
                            if caster.is_none() {
                                denied.entry(*ability).or_insert(reason);
                            }
                            continue;
                        }
                        Err(_) => continue,
                    }
                } else {
                    let Ok(view) = host.sim().observe_ability(LOCAL_HOUSE, id, *ability) else {
                        continue;
                    };
                    if view.cast.is_some() {
                        0
                    } else if host
                        .sim()
                        .observe_ability_admission(
                            LOCAL_HOUSE,
                            id,
                            *ability,
                            &mut production_budget,
                        )
                        .unwrap_or(false)
                    {
                        1
                    } else {
                        2
                    }
                };
                let candidate = (rank, entity.handle);
                if caster.is_none_or(|current| candidate < current) {
                    *caster = Some(candidate);
                }
            }
        }
    }
    casters
        .into_iter()
        .filter_map(|(ability, caster)| Some((caster?.1, ability.0)))
        .collect()
}
