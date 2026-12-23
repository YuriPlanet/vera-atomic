// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded source-loss selection and generation-safe reverse-link rewiring.
use super::*;
use engine_schema::{FilterId, Relation};

pub(super) fn filter_supported(rules: &Rules, id: FilterId) -> bool {
    let Some(filter) = rules.filters.get(id.0 as usize) else {
        return false;
    };
    target_filter::supported(rules, id)
        && conditions::supported_list(rules, &filter.conditions, &|op| {
            conditions::actor_inputs_available(rules, op, &|actor| actor != ActorSelector::Source)
        })
}

#[derive(Clone, Copy)]
pub(super) struct PendingTransfer {
    pub(super) source: SlotHandle,
    pub(super) replacement: Option<SlotHandle>,
    pub(super) house: HouseId,
    pub(super) child: SlotHandle,
    pub(super) index: usize,
}

#[derive(Default)]
pub(super) struct TransferScratch {
    seen: Vec<u32>,
    epoch: u32,
    stack: Vec<SlotHandle>,
    planned_heads: Vec<Option<usize>>,
    planned_edges: Vec<(SlotHandle, Option<usize>)>,
}

impl Sim {
    pub(crate) fn transfer_checkpoint(
        &mut self,
        old: SlotHandle,
    ) -> (usize, Vec<(u64, DataLinkId)>) {
        (
            self.entities.data_links.pending_transfers.len(),
            self.take_following_delays(old),
        )
    }

    // Only pairs produced by the very same transform transaction qualify.
    // A fresh birth in the retired slot is never a substitute for this pair.
    pub(crate) fn pair_transformed_source(
        &mut self,
        (start, delays): (usize, Vec<(u64, DataLinkId)>),
        old: SlotHandle,
        new: SlotHandle,
    ) {
        self.restore_following_delays(new, delays);
        for transfer in &mut self.entities.data_links.pending_transfers[start..] {
            if transfer.source == old {
                transfer.replacement = Some(new);
            }
        }
    }

    /// Resolve all source losses against one post-lifecycle snapshot. Candidate
    /// filters run before any transfer contribution is applied. Planned edges
    /// participate in cycle checks without changing the common filter snapshot.
    pub(crate) fn finalize_data_link_transfers(&mut self) {
        let mut pending = std::mem::take(&mut self.entities.data_links.pending_transfers);
        if pending.is_empty() {
            return;
        }
        pending.sort_unstable_by_key(|p| (p.child, p.index, p.source));
        let mut budget = self.entities.data_links.transfer_work_remaining;
        let mut choices = Vec::new();
        let mut scratch = std::mem::take(&mut self.entities.data_links.transfer_scratch);
        scratch.planned_edges.clear();
        for item in pending {
            if !self.is_alive_slot(item.child) {
                continue;
            }
            let Some(link) = self
                .entities
                .data_links
                .children
                .get(item.child.slot)
                .and_then(|links| links.links.get(item.index))
                .copied()
            else {
                continue;
            };
            if link.source != item.source || link.reverse_index.is_some() {
                continue;
            }
            let policy = &self.rules.data_links[link.id.0 as usize];
            if policy.on_source_lost == Some(SourceLost::FollowTransform)
                && item.replacement.is_none()
            {
                continue;
            }
            if self
                .transfer_descendants(item.child, &mut scratch, &mut budget)
                .is_err()
            {
                self.entities.data_links.transfer_work_exhausted = true;
                continue;
            }
            let selected = if policy.on_source_lost == Some(SourceLost::FollowTransform) {
                item.replacement.filter(|next| {
                    self.is_alive_slot(*next)
                        && self.entities.owners[next.slot as usize] == item.house
                        && scratch.seen[next.slot as usize] != scratch.epoch
                })
            } else {
                let Some(filter_id) = policy.transfer_filter else {
                    continue;
                };
                self.choose_successor(item, filter_id, &scratch, &mut budget)
            };
            if let Some(candidate) = selected {
                if spatial::spend(&mut budget).is_err() {
                    self.entities.data_links.transfer_work_exhausted = true;
                    continue;
                }
                let head = &mut scratch.planned_heads[candidate.slot as usize];
                scratch.planned_edges.push((item.child, *head));
                *head = Some(scratch.planned_edges.len() - 1);
                choices.push((item, candidate));
            }
        }
        for (item, candidate) in choices {
            scratch.planned_heads[candidate.slot as usize] = None;
            let Some(link) = self
                .entities
                .data_links
                .children
                .get(item.child.slot)
                .and_then(|links| links.links.get(item.index))
                .copied()
            else {
                continue;
            };
            self.attach_transferred_link(item.child, item.index, link, candidate);
        }
        scratch.stack.clear();
        self.entities.data_links.transfer_scratch = scratch;
        self.entities.data_links.transfer_work_remaining = budget;
    }

    fn choose_successor(
        &mut self,
        item: PendingTransfer,
        filter_id: FilterId,
        scratch: &TransferScratch,
        budget: &mut usize,
    ) -> Option<SlotHandle> {
        let filter = &self.rules.filters[filter_id.0 as usize];
        for slot in 0..self.entities.live.len() {
            if spatial::spend(budget).is_err() {
                self.entities.data_links.transfer_work_exhausted = true;
                break;
            }
            if !self.entities.live[slot] || self.entities.owners[slot] != item.house {
                continue;
            }
            let candidate = SlotHandle {
                slot: slot as u32,
                generation: self.entities.generations[slot],
            };
            if scratch.seen[slot] == scratch.epoch
                || self
                    .entities
                    .data_links
                    .transfer_retirements
                    .binary_search_by_key(&candidate.slot, |retired| retired.slot)
                    .is_ok()
            {
                continue;
            }
            let event = Event {
                bucket: None,
                subject: SlotTarget::Entity(item.child),
                source: Some(item.source),
                caster_house: Some(item.house),
                target: Some(candidate),
                target_cell: None,
                target_surface: None,
                depth: 0,
                sequence_parent: None,
            };
            match self.target_filter_with_relation(
                Some(filter),
                event,
                candidate,
                Relation::Ally,
                None,
                budget,
            ) {
                Ok(true) => {
                    return Some(candidate);
                }
                Ok(false) => {}
                Err(()) => {
                    self.entities.data_links.transfer_work_exhausted = true;
                    break;
                }
            }
        }

        None
    }

    fn transfer_descendants(
        &self,
        child: SlotHandle,
        scratch: &mut TransferScratch,
        budget: &mut usize,
    ) -> Result<(), ()> {
        if scratch.seen.len() < self.entities.live.len() {
            let additional = self.entities.live.len() - scratch.seen.len();
            let Some(remaining) = budget.checked_sub(additional.saturating_mul(2)) else {
                *budget = 0;
                return Err(());
            };
            *budget = remaining;
            scratch.seen.resize(self.entities.live.len(), 0);
            scratch.planned_heads.resize(self.entities.live.len(), None);
        }
        scratch.epoch = scratch.epoch.checked_add(1).ok_or(())?;
        scratch.stack.clear();
        scratch.stack.push(child);
        while let Some(entity) = scratch.stack.pop() {
            spatial::spend(budget)?;
            if scratch.seen[entity.slot as usize] == scratch.epoch {
                continue;
            }
            scratch.seen[entity.slot as usize] = scratch.epoch;
            if let Some(refs) = self.entities.data_links.sources.get(entity.slot) {
                for &(descendant, _) in refs {
                    spatial::spend(budget)?;
                    if self.is_alive_slot(descendant) {
                        scratch.stack.push(descendant);
                    }
                }
            }
            let mut next = scratch.planned_heads[entity.slot as usize];
            while let Some(index) = next {
                spatial::spend(budget)?;
                let (descendant, following) = scratch.planned_edges[index];
                scratch.stack.push(descendant);
                next = following;
            }
        }
        Ok(())
    }

    fn attach_transferred_link(
        &mut self,
        child: SlotHandle,
        index: usize,
        link: Link,
        candidate: SlotHandle,
    ) {
        self.retain_child_place(candidate, link.id);
        let active = self.data_link_active(candidate, child, link.id);
        let tags: Vec<_> = self.rules.data_links[link.id.0 as usize]
            .apply_to_child
            .iter()
            .filter_map(|effect| {
                if let Effect::SetTag { tag, .. } = effect {
                    Some(*tag)
                } else {
                    None
                }
            })
            .collect();
        let old_tags: Vec<_> = tags
            .iter()
            .map(|&tag| self.has_tag_slot(SlotTarget::Entity(child), tag))
            .collect();
        self.entities.data_links.unlink_reverse(child, index, &link);
        if self
            .entities
            .data_links
            .sources
            .get(candidate.slot)
            .is_none()
        {
            self.entities
                .data_links
                .sources
                .insert(candidate.slot, Vec::new());
        }
        let refs = self
            .entities
            .data_links
            .sources
            .get_mut(candidate.slot)
            .unwrap();
        let reverse_index = refs.len() as u32;
        refs.push((child, index));
        let links = self
            .entities
            .data_links
            .children
            .get_mut(child.slot)
            .unwrap();
        links.links[index].source = candidate;
        links.links[index].reverse_index = Some(reverse_index);
        links.links[index].active = active;
        links.rebuild_tags(&self.rules);
        if active != link.active {
            self.invalidate_effective_modifiers(child);
            if link.affects_operation_speed(&self.rules) {
                self.operation_speed_changed(child);
            }
        }
        for (tag, old) in tags.into_iter().zip(old_tags) {
            self.sync_link_tag(child, tag, old);
        }
    }
}
