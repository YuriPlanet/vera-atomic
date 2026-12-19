// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn detach_launch_link(&mut self, child: SlotHandle, id: DataLinkId) {
        let Some((index, link)) =
            self.entities
                .data_links
                .children
                .get(child.slot)
                .and_then(|row| {
                    row.links
                        .iter()
                        .copied()
                        .enumerate()
                        .find(|(_, link)| link.id == id && link.reverse_index.is_some())
                })
        else {
            return;
        };
        self.release_child_place(link);
        self.detach_incoming(child, index);
    }
    fn detach_incoming(&mut self, child: SlotHandle, index: usize) {
        let link = self
            .entities
            .data_links
            .children
            .get(child.slot)
            .unwrap()
            .links[index];
        self.entities.data_links.unlink_reverse(child, index, &link);
        let links = self
            .entities
            .data_links
            .children
            .get_mut(child.slot)
            .unwrap();
        links.links[index].reverse_index = None;
        let speed_changed =
            links.links[index].active && links.links[index].affects_operation_speed(&self.rules);
        links.links[index].active = false;
        links.rebuild_tags(&self.rules);
        if link.active {
            self.invalidate_effective_modifiers(child);
        }
        if speed_changed {
            self.operation_speed_changed(child);
        }
        if link.active {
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
            for tag in tags {
                self.sync_link_tag(child, tag, true);
            }
        }
    }

    /// Called before the entity's generation changes, and before its base tags are removed.
    pub(crate) fn remove_data_links(&mut self, entity: SlotHandle) {
        if self
            .entities
            .data_links
            .source_cursors
            .get(entity.slot)
            .is_some_and(|cursor| cursor.source == entity)
        {
            self.entities.data_links.source_cursors.remove(entity.slot);
        }
        if self
            .entities
            .data_links
            .child_pending
            .get(entity.slot)
            .is_some_and(|(child, _)| *child == entity)
        {
            self.entities.data_links.child_pending.remove(entity.slot);
        }
        if let Some(links) = self.entities.data_links.children.get(entity.slot) {
            let count = links.links.len();
            let tags = links.tags.clone();
            for index in (0..count).rev() {
                let link = self
                    .entities
                    .data_links
                    .children
                    .get(entity.slot)
                    .unwrap()
                    .links[index];
                self.release_child_place(link);
                self.entities
                    .data_links
                    .unlink_reverse(entity, index, &link);
                self.entities
                    .data_links
                    .children
                    .get_mut(entity.slot)
                    .unwrap()
                    .links[index]
                    .reverse_index = None;
            }
            self.entities.data_links.children.remove(entity.slot);
            self.invalidate_effective_modifiers(entity);
            for tag in tags {
                // Children observe source loss, not an intermediate loss of the
                // dying source's own inherited tags. Keep freezes their last value.
                self.sync_link_tag_one(entity, tag, true);
            }
        }
        self.entities.data_links.retention.retire(entity);
        while let Some((child, index)) = self
            .entities
            .data_links
            .sources
            .get(entity.slot)
            .and_then(|refs| refs.last())
            .copied()
        {
            let link = self
                .entities
                .data_links
                .children
                .get(child.slot)
                .unwrap()
                .links[index];
            if matches!(
                self.rules.data_links[link.id.0 as usize].on_source_lost,
                Some(SourceLost::Transfer | SourceLost::FollowTransform)
            ) {
                debug_assert!(self.entities.data_links.transfer_batch_active);
                if self.entities.data_links.transfer_work_remaining == 0 {
                    self.entities.data_links.transfer_work_exhausted = true;
                } else {
                    self.entities.data_links.transfer_work_remaining -= 1;
                    self.entities
                        .data_links
                        .pending_transfers
                        .push(transfer::PendingTransfer {
                            source: entity,
                            replacement: None,
                            house: self.entities.owners[entity.slot as usize],
                            child,
                            index,
                        });
                }
            }
            let keep = self
                .entities
                .data_links
                .children
                .get(child.slot)
                .is_some_and(|links| {
                    links.links[index].source == entity && links.links[index].keep
                });
            if keep {
                let refs = self
                    .entities
                    .data_links
                    .sources
                    .get_mut(entity.slot)
                    .unwrap();
                refs.pop();
                if refs.is_empty() {
                    self.entities.data_links.sources.remove(entity.slot);
                }
                self.entities
                    .data_links
                    .children
                    .get_mut(child.slot)
                    .unwrap()
                    .links[index]
                    .reverse_index = None;
            } else {
                self.detach_incoming(child, index);
            }
        }
    }
}
