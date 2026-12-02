// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::collections::BTreeMap;

pub(super) fn house_casters(
    host: &SessionHost,
    frame: &RenderFramePacket,
    abilities: &[AbilityId],
) -> Vec<(Handle, u32)> {
    if abilities.is_empty() {
        return Vec::new();
    }
    let rules = host.rules();
    let mut production_budget = MAX_PRODUCTION_ADMISSION_WORK;
    let mut casters: BTreeMap<_, Option<(bool, Handle)>> =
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
            for ability in &template.abilities {
                let Some(caster) = casters.get_mut(ability) else {
                    continue;
                };
                if caster
                    .is_some_and(|(unavailable, current)| !unavailable && current <= entity.handle)
                {
                    continue;
                }
                let Some(def) = rules.abilities.get(ability.0 as usize) else {
                    continue;
                };
                let ready = if def.queue_manager.is_some() {
                    match host.sim().observe_production_admission(
                        LOCAL_HOUSE,
                        id,
                        *ability,
                        &mut production_budget,
                    ) {
                        Ok(true) => true,
                        Ok(false) | Err(_) => continue,
                    }
                } else {
                    let Ok(view) = host.sim().observe_ability(LOCAL_HOUSE, id, *ability) else {
                        continue;
                    };
                    view.phase == UiAbilityPhase::Idle && !view.busy && !view.suspended
                };
                let candidate = (!ready, entity.handle);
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
