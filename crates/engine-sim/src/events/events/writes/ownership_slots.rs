// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Validate shared ground leases against the whole bucket's final ownership.
use super::*;

impl Sim {
    /// Check the final owners and exact slots of all ground arrivals in one
    /// bucket, including residents and their in-flight reservations.
    pub(super) fn validate_final_ground_claims(
        &self,
        writes: &[PendingWrite],
        claims: &mut [(crate::movement::CellLease, crate::movement::GroundAccess)],
        destroyed: &[SlotHandle],
        budget: &mut DerivedBudget,
        origin: EffectOrigin,
    ) -> BucketResult<()> {
        let sort_work =
            |count: usize| count.saturating_mul(count.checked_ilog2().unwrap_or(0) as usize + 1);
        budget.spend_topology(
            writes
                .len()
                .saturating_add(sort_work(writes.len()))
                .saturating_add(sort_work(claims.len())),
            origin,
        )?;
        let mut changes = Vec::new();
        for write in writes {
            let SlotTarget::Entity(entity) = write.target else {
                continue;
            };
            let house = match write.op {
                Write::TransferOwner(house) => Some(house),
                Write::RestoreOwner => self.saved_owner(entity),
                _ => None,
            };
            if let Some(house) = house {
                changes.push((entity, house));
            }
        }
        changes.sort_unstable_by_key(|entry| entry.0);
        let final_owner = |entity: SlotHandle| {
            changes
                .binary_search_by_key(&entity, |entry| entry.0)
                .ok()
                .map(|index| changes[index].1)
                .or_else(|| self.owner_slot(entity))
        };
        claims.sort_unstable_by_key(|claim| claim.0.node());
        for (index, &(lease, access)) in claims.iter().enumerate() {
            budget.spend_topology(1, origin)?;
            for other in self
                .movement
                .occupants_node(lease.node())
                .into_iter()
                .flatten()
            {
                budget.spend_topology(1, origin)?;
                if destroyed.binary_search(&other).is_err()
                    && final_owner(other) != Some(access.house)
                {
                    return Err((origin, DiagnosticKind::InvalidTopology));
                }
            }
            for &(prior, prior_access) in claims[..index]
                .iter()
                .rev()
                .take_while(|entry| entry.0.node() == lease.node())
            {
                budget.spend_topology(1, origin)?;
                if prior_access != access
                    || prior.slot == crate::movement::SubSlot::Whole
                    || lease.slot == crate::movement::SubSlot::Whole
                    || prior.slot == lease.slot
                {
                    return Err((origin, DiagnosticKind::InvalidTopology));
                }
            }
        }
        Ok(())
    }

    pub(super) fn validate_slot_ownership_changes(
        &self,
        actions: &[PendingWrite],
        destroyed: &[SlotHandle],
        budget: &mut DerivedBudget,
    ) -> BucketResult<()> {
        let mut changes = Vec::new();
        for write in actions {
            let SlotTarget::Entity(entity) = write.target else {
                return Err((write.rule, DiagnosticKind::InvalidTopology));
            };
            if !self.is_alive_slot(entity) {
                return Err((write.rule, DiagnosticKind::InvalidTopology));
            }
            let house = match write.op {
                Write::TransferOwner(house) => Some(house),
                Write::RestoreOwner => Some(
                    self.saved_owner(entity)
                        .ok_or((write.rule, DiagnosticKind::InvalidTopology))?,
                ),
                _ => None,
            };
            if let Some(house) = house {
                changes.push((entity, house, write.rule));
            }
        }
        // Actions have already been sorted and duplicate targets rejected.
        let final_owner = |entity: SlotHandle| {
            changes
                .binary_search_by_key(&entity, |entry| entry.0)
                .ok()
                .map(|index| changes[index].1)
                .or_else(|| self.owner_slot(entity))
        };
        for &(entity, house, rule) in &changes {
            if self.owner_slot(entity) == Some(house) {
                continue;
            }
            for lease in self.movement.entity_leases(entity).into_iter().flatten() {
                if lease.slot == crate::movement::SubSlot::Whole {
                    continue;
                }
                budget.spend_topology(1, rule)?;
                for other in self
                    .movement
                    .occupants_node(lease.node())
                    .into_iter()
                    .flatten()
                {
                    budget.spend_topology(1, rule)?;
                    if other != entity
                        && destroyed.binary_search(&other).is_err()
                        && final_owner(other) != Some(house)
                    {
                        return Err((rule, DiagnosticKind::InvalidTopology));
                    }
                }
            }
        }
        Ok(())
    }
}
