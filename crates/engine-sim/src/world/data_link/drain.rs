// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn drain_data_link_work(&mut self) {
        loop {
            if let Some(&(child, source)) = self.entities.data_links.child_work.front() {
                if self.entities.data_links.work_remaining == 0 {
                    break;
                }
                if self.entities.data_links.child_pending.get(child.slot) != Some(&(child, source))
                {
                    self.entities.data_links.work_remaining -= 1;
                    self.entities.data_links.child_work.pop_front();
                    continue;
                }
                let Some(links) = self.entities.data_links.children.get(child.slot) else {
                    self.entities.data_links.work_remaining -= 1;
                    self.entities.data_links.child_work.pop_front();
                    self.entities.data_links.child_pending.remove(child.slot);
                    continue;
                };
                // Includes rebuilding, sorting and synchronizing tag unions.
                let cost = 1 + links.links.len() * (CONDITION_BUDGET + 32 * MAX_LINK_EFFECTS);
                if self.entities.data_links.work_remaining < cost {
                    break;
                }
                self.entities.data_links.work_remaining -= cost;
                self.entities.data_links.child_work.pop_front();
                self.entities.data_links.child_pending.remove(child.slot);
                if !self.is_alive_slot(child) || !self.is_alive_slot(source) {
                    continue;
                }
                let mut decisions = std::mem::take(&mut self.entities.data_links.scratch_decisions);
                decisions.clear();
                let links = self.entities.data_links.children.get(child.slot).unwrap();
                decisions.extend(
                    links
                        .links
                        .iter()
                        .enumerate()
                        .filter(|(_, link)| link.source == source && link.reverse_index.is_some())
                        .map(|(index, link)| (index, self.data_link_active(source, child, link.id)))
                        .filter(|(index, active)| links.links[*index].active != *active),
                );
                if decisions.is_empty() {
                    self.entities.data_links.scratch_decisions = decisions;
                    continue;
                }
                let speed_changed = decisions
                    .iter()
                    .any(|(index, _)| links.links[*index].affects_operation_speed(&self.rules));
                let mut old_tags = std::mem::take(&mut self.entities.data_links.scratch_old_tags);
                old_tags.clear();
                old_tags.extend_from_slice(
                    &self
                        .entities
                        .data_links
                        .children
                        .get(child.slot)
                        .unwrap()
                        .tags,
                );
                let links = self
                    .entities
                    .data_links
                    .children
                    .get_mut(child.slot)
                    .unwrap();
                for &(index, active) in &decisions {
                    links.links[index].active = active;
                }
                links.rebuild_tags(&self.rules);
                self.invalidate_effective_modifiers(child);
                let mut tags = std::mem::take(&mut self.entities.data_links.scratch_tags);
                tags.clear();
                tags.extend_from_slice(&old_tags);
                tags.extend_from_slice(
                    &self
                        .entities
                        .data_links
                        .children
                        .get(child.slot)
                        .unwrap()
                        .tags,
                );
                if speed_changed {
                    self.operation_speed_changed(child);
                }
                tags.sort_unstable();
                tags.dedup();
                let mut changed = false;
                for &tag in &tags {
                    let base = self.entities.entity_components[child.slot as usize]
                        .tags
                        .binary_search(&tag.0)
                        .is_ok();
                    let old = base || old_tags.binary_search(&tag).is_ok();
                    changed |= self.sync_link_tag_one(child, tag, old);
                }
                if changed {
                    self.entities.data_links.schedule_source(child);
                }
                self.entities.data_links.scratch_decisions = decisions;
                self.entities.data_links.scratch_old_tags = old_tags;
                self.entities.data_links.scratch_tags = tags;
                continue;
            }
            let Some(&source) = self.entities.data_links.source_work.front() else {
                break;
            };
            if self.entities.data_links.work_remaining == 0 {
                break;
            }
            self.entities.data_links.work_remaining -= 1;
            let Some(&cursor) = self.entities.data_links.source_cursors.get(source.slot) else {
                self.entities.data_links.source_work.pop_front();
                continue;
            };
            if cursor.source != source {
                self.entities.data_links.source_work.pop_front();
                continue;
            }
            let next = self
                .entities
                .data_links
                .sources
                .get(source.slot)
                .and_then(|refs| refs.get(cursor.next))
                .copied();
            self.entities.data_links.source_work.pop_front();
            if let Some((child, _)) = next {
                self.entities
                    .data_links
                    .source_cursors
                    .get_mut(source.slot)
                    .unwrap()
                    .next += 1;
                self.entities.data_links.source_work.push_back(source);
                self.entities.data_links.schedule_child(child, source);
            } else if cursor.rescan && self.entities.data_links.sources.get(source.slot).is_some() {
                let cursor = self
                    .entities
                    .data_links
                    .source_cursors
                    .get_mut(source.slot)
                    .unwrap();
                cursor.next = 0;
                cursor.rescan = false;
                self.entities.data_links.source_work.push_back(source);
            } else {
                self.entities.data_links.source_cursors.remove(source.slot);
            }
        }
    }
}
