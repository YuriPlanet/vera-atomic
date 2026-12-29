// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Expand leases into the same owner writes as permanent transfers. No
//! association changes until refunds, events, recipients and budgets pass.
use super::*;
use crate::world::owner::Ownership;

impl Sim {
    /// Lethal damage retires its target *after* the death bucket. Route
    /// returning dependents through the same preflight as an explicit release
    /// so refunds, ownership observers and slot cleanup see one transaction.
    pub(in crate::events_domain::events) fn expire_owner_source(
        &self,
        event: Event,
        writes: &mut Vec<PendingWrite>,
    ) {
        let Some(source) = event.entity() else { return };
        if !self.dependents(source).is_empty()
            || !self.container_children(source).is_empty()
            || !self.attachment_children(source).is_empty()
        {
            writes.push(PendingWrite {
                target: SlotTarget::Entity(source),
                op: Write::ReleaseOwners,
                rule: EffectOrigin::Retirement,
                event,
                damage_origin: None,
            });
        }
    }

    pub(super) fn prepare_bindings(
        &self,
        writes: &mut Vec<PendingWrite>,
        budget: &mut DerivedBudget,
        destroyed: &[SlotHandle],
    ) -> BucketResult<Vec<(SlotHandle, Ownership)>> {
        let mut links = Vec::new();
        let mut release = Vec::new();
        let mut sources = Vec::new();
        let mut changes = Vec::new();
        for w in writes.iter() {
            if let SlotTarget::Entity(id) = w.target
                && matches!(
                    w.op,
                    Write::BindOwner(..)
                        | Write::TransferOwner(_)
                        | Write::RestoreOwner
                        | Write::ClaimOwner(_)
                        | Write::Transform(..)
                        | Write::ReleaseOwners
                        | Write::Destroy
                )
            {
                changes.push(id);
            }
        }
        if changes.is_empty() {
            return Ok(links);
        }
        changes.sort_unstable();
        for w in writes.iter_mut() {
            let SlotTarget::Entity(target) = w.target else {
                continue;
            };
            let invalid = (w.rule, DiagnosticKind::InvalidTopology);
            let mut release_all = false;
            match w.op {
                Write::BindOwner(source, limit, replace) => {
                    let house = self.owner_slot(source).ok_or(invalid)?;
                    let original = self.owner_slot(target).ok_or(invalid)?;
                    if original == house
                        || self.entities.ownership.get(target.slot).is_some()
                        || self.topology_blueprint_pending(target)
                        || self.is_attachment(target)
                        || self.position_slot(target).is_none()
                        || changes.binary_search(&source).is_ok()
                        || destroyed.binary_search(&source).is_ok()
                        || !self.dependents(target).is_empty()
                    {
                        return Err((w.rule, DiagnosticKind::InvalidAbilityTarget));
                    }
                    let old = self.dependents(source);
                    sources.push((source, limit, w.rule));
                    if replace {
                        if old.len() > 1 {
                            return Err(invalid);
                        }
                        if let Some(&id) = old.first() {
                            release.push((id, *w));
                        }
                    } else if old.len() >= limit as usize {
                        return Err(invalid);
                    }
                    w.op = Write::TransferOwner(house);
                    links.push((
                        target,
                        Ownership::Lease {
                            source,
                            original,
                            since: self.frame,
                        },
                    ));
                }
                Write::ClaimOwner(house) => {
                    w.op = Write::TransferOwner(house);
                    links.push((target, Ownership::Permanent));
                    release_all = true;
                }
                Write::TransferOwner(h) => release_all = self.owner_slot(target) != Some(h),
                Write::RestoreOwner => {
                    // A temporary link is the innermost owner change. Pop it
                    // without consuming a separately recorded owner snapshot.
                    if let Some(&Ownership::Lease { original, .. }) =
                        self.entities.ownership.get(target.slot)
                    {
                        w.op = Write::TransferOwner(original);
                    }
                    release_all = true;
                }
                Write::Destroy | Write::ReleaseOwners => release_all = true,
                _ => {}
            }
            if release_all {
                let list = self.dependents(target);
                budget.spend_topology(list.len(), w.rule)?;
                release.extend(list.iter().map(|&id| (id, *w)));
            }
        }
        sources.sort_unstable_by_key(|a| (a.0, a.1));
        let mut i = 0;
        while i < sources.len() {
            let (id, n, rule) = sources[i];
            let end = sources.partition_point(|a| a.0 <= id);
            if end - i > n as usize
                || (end - i > 1 && end - i + self.dependents(id).len() > n as usize)
            {
                return Err((rule, DiagnosticKind::InvalidTopology));
            }
            i = end;
        }
        writes.retain(|w| !matches!(w.op, Write::ReleaseOwners));
        release.sort_unstable_by_key(|a| a.0);
        release.dedup_by_key(|a| a.0);
        for (id, w) in release {
            if destroyed.binary_search(&id).is_ok() || changes.binary_search(&id).is_ok() {
                continue;
            }
            let Some(&Ownership::Lease { original, .. }) = self.entities.ownership.get(id.slot)
            else {
                return Err((w.rule, DiagnosticKind::InvalidTopology));
            };
            writes.push(PendingWrite {
                target: SlotTarget::Entity(id),
                op: Write::TransferOwner(original),
                ..w
            });
        }
        Ok(links)
    }
}
