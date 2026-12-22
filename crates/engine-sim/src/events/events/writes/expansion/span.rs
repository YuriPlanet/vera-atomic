// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Scan from one endpoint only. Members validate both directions independently.
//! No link graph or shadow occupancy: creation goes through bucket placement claims.
use super::*;

impl Sim {
    pub(super) fn reconcile_span(
        &self,
        event: Event,
        rule: EffectOrigin,
        id: engine_schema::CellPlacementId,
        writes: &mut Vec<PendingWrite>,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        let p = self.rules.cell_placements[id.0 as usize];
        let Some(spec) = p.span else {
            return Err((rule, DiagnosticKind::InvalidAbilityTarget));
        };
        let SlotTarget::Entity(actor) = event.subject else {
            return Err((rule, DiagnosticKind::InvalidAbilityTarget));
        };
        let (Some(owner), Some(pos), Some(map)) = (
            self.owner_slot(actor),
            self.position_slot(actor),
            self.map.as_ref(),
        ) else {
            return Ok(());
        };
        let member = self.template_slot(actor) == Some(p.template);
        if !member && !self.has_tag_slot(event.subject, spec.endpoint) {
            return Ok(());
        }
        let start = writes.len();
        let mut remaining = p.max_candidates;
        for sign in [1, -1] {
            let mut cell = pos.cell_floor();
            let mut linked = false;
            while remaining > 0 {
                remaining -= 1;
                spend_effect_work(&mut budget.effects, 1, rule)?;
                let axis = if spec.axis_y {
                    &mut cell.y
                } else {
                    &mut cell.x
                };
                let Some(next) = axis.checked_add(sign) else {
                    break;
                };
                *axis = next;
                if map.is_playable(cell) != Some(true)
                    || map
                        .cell(cell)
                        .is_none_or(|t| t.blocked || !p.land_types.contains_code(t.land_type))
                {
                    break;
                }
                let occupants = self.actual_ground_occupants(cell);
                let mut blocked = false;
                for other in occupants.into_iter().flatten() {
                    spend_effect_work(&mut budget.effects, 1, rule)?;
                    let target = SlotTarget::Entity(other);
                    if self.owner_slot(other) == Some(owner) {
                        if other != actor && self.has_tag_slot(target, spec.endpoint) {
                            linked = true;
                            break;
                        }
                        if self.template_slot(other) == Some(p.template) {
                            continue;
                        }
                    }
                    if !spec
                        .displace
                        .is_some_and(|tag| self.has_tag_slot(target, tag))
                    {
                        blocked = true;
                        break;
                    }
                    if !member {
                        writes.push(PendingWrite {
                            target,
                            op: Write::Destroy,
                            rule,
                            event,
                            damage_origin: None,
                        });
                    }
                }
                if blocked || linked {
                    break;
                }
                if !member
                    && occupants.iter().all(Option::is_none)
                    && self.nonexclusive_cell_empty(cell)
                {
                    writes.push(PendingWrite {
                        target: SlotTarget::House(owner),
                        op: Write::PlaceEntity(id, None),
                        rule,
                        event: Event {
                            target_cell: Some(cell),
                            target_surface: None,
                            ..event
                        },
                        damage_origin: None,
                    });
                }
            }
            if !linked {
                // Never displace a single occupant along an incomplete ray.
                writes.truncate(start);
                if member {
                    writes.push(PendingWrite {
                        target: event.subject,
                        op: Write::Destroy,
                        rule,
                        event,
                        damage_origin: None,
                    });
                }
                break;
            }
            if !member {
                break;
            }
        }
        Ok(())
    }
}
