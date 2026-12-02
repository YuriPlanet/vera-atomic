// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Conditional data-link contributions with generation-safe source lifetimes.

use super::*;
use engine_schema::{DataLinkId, ModifierKind, SourceLost};
use storage::DenseSparseSet;

const MAX_LINK_EFFECTS: usize = 16;
const MAX_LINK_CONDITIONS: usize = 64;
// At most 256 factories can eject per frame; bounding the entire condition
// group here keeps link evaluation bounded even with shared condition DAGs.
const CONDITION_BUDGET: usize = 64;
const LINK_WORK_PER_FRAME: usize = 65_536;

#[derive(Clone, Copy)]
struct Link {
    source: SlotHandle,
    id: DataLinkId,
    keep: bool,
    active: bool,
    // Derived reverse-list index; absent after a Keep source is lost.
    reverse_index: Option<u32>,
}

impl Link {
    fn affects_operation_speed(self, rules: &Rules) -> bool {
        rules.data_links[self.id.0 as usize]
            .apply_to_child
            .iter()
            .any(|effect| {
                matches!(
                    effect,
                    Effect::SetModifier(
                        _,
                        _,
                        ModifierKind::BuildSpeed | ModifierKind::RechargeSpeed,
                        _
                    )
                )
            })
    }
}

#[derive(Default)]
struct ChildLinks {
    links: Vec<Link>,
    tags: Vec<TagId>,
}

#[derive(Clone, Copy)]
struct SourceCursor {
    source: SlotHandle,
    next: usize,
    rescan: bool,
}

impl ChildLinks {
    fn rebuild_tags(&mut self, rules: &Rules) {
        self.tags.clear();
        for link in self.links.iter().filter(|link| link.active) {
            self.tags.extend(
                rules.data_links[link.id.0 as usize]
                    .apply_to_child
                    .iter()
                    .filter_map(|effect| {
                        if let Effect::SetTag { tag, .. } = effect {
                            Some(*tag)
                        } else {
                            None
                        }
                    }),
            );
        }
        self.tags.sort_unstable();
        self.tags.dedup();
    }
}

/// Reverse lists exist only while the source is live. Link positions are stable
/// until the child is removed; detach clears contributions in place.
#[derive(Default)]
pub(super) struct DataLinks {
    children: DenseSparseSet<ChildLinks>,
    sources: DenseSparseSet<Vec<(SlotHandle, usize)>>,
    source_work: std::collections::VecDeque<SlotHandle>,
    source_cursors: DenseSparseSet<SourceCursor>,
    child_work: std::collections::VecDeque<(SlotHandle, SlotHandle)>,
    child_pending: DenseSparseSet<(SlotHandle, SlotHandle)>,
    work_remaining: usize,
    scratch_decisions: Vec<(usize, bool)>,
    scratch_old_tags: Vec<TagId>,
    scratch_tags: Vec<TagId>,
}

pub(super) fn supported(rules: &Rules, id: DataLinkId) -> bool {
    let Some(def) = rules.data_links.get(id.0 as usize) else {
        return false;
    };
    if !matches!(
        def.on_source_lost,
        Some(SourceLost::Keep | SourceLost::Detach)
    ) || def.conditions.len() > MAX_LINK_CONDITIONS
        || def.apply_to_child.len() > MAX_LINK_EFFECTS
    {
        return false;
    }
    if !def.conditions.iter().all(|&condition| {
        conditions::supported(rules, condition, &|op| match op {
            Condition::Always | Condition::EntityAlive(ActorSelector::Source) => true,
            Condition::HasTag {
                actor: ActorSelector::Source,
                tag,
                ..
            } => (tag.0 as usize) < rules.tag_count(),
            _ => false,
        })
    }) || !conditions_fit(rules, &def.conditions)
    {
        return false;
    }
    let mut tags = Vec::new();
    let mut modifiers = Vec::new();
    for effect in &def.apply_to_child {
        match *effect {
            Effect::SetTag {
                actor: ActorSelector::Child,
                tag,
                present: true,
            } if (tag.0 as usize) < rules.tag_count() => tags.push(tag),
            Effect::SetModifier(ActorSelector::Child, ActorSelector::Source, kind, factor)
                if factor >= 0 =>
            {
                modifiers.push(kind)
            }
            _ => return false,
        }
    }
    tags.sort_unstable();
    modifiers.sort_unstable();
    !tags.windows(2).any(|w| w[0] == w[1]) && !modifiers.windows(2).any(|w| w[0] == w[1])
}

fn conditions_fit(rules: &Rules, conditions: &[Condition]) -> bool {
    let mut work = conditions.to_vec();
    let mut cost = 0usize;
    while let Some(condition) = work.pop() {
        cost += 1;
        if cost > CONDITION_BUDGET {
            return false;
        }
        if let Condition::Ref(id) = condition {
            let Some(def) = rules.conditions.get(id.0 as usize) else {
                return false;
            };
            if let Some(op) = def.op {
                work.push(op);
            } else if let Some(id) = def.not {
                cost += 1;
                work.push(Condition::Ref(id));
            } else {
                cost += 1;
                let children = if def.all.is_empty() {
                    &def.any
                } else {
                    &def.all
                };
                if children.len() > CONDITION_BUDGET.saturating_sub(cost) {
                    return false;
                }
                work.extend(children.iter().copied().map(Condition::Ref));
            }
        }
        if cost > CONDITION_BUDGET {
            return false;
        }
    }
    true
}

impl DataLinks {
    fn schedule_source(&mut self, source: SlotHandle) {
        if self.sources.get(source.slot).is_none() {
            return;
        }
        if let Some(cursor) = self.source_cursors.get_mut(source.slot)
            && cursor.source == source
        {
            cursor.rescan = true;
            return;
        }
        self.source_cursors.insert(
            source.slot,
            SourceCursor {
                source,
                next: 0,
                rescan: false,
            },
        );
        self.source_work.push_back(source);
    }

    fn schedule_child(&mut self, child: SlotHandle, source: SlotHandle) {
        if self.child_pending.get(child.slot) == Some(&(child, source)) {
            return;
        }
        self.child_pending.insert(child.slot, (child, source));
        self.child_work.push_back((child, source));
    }

    pub(super) fn hash_pending(&self, h: &mut hash::Fnv) {
        h.u64(self.source_work.len() as u64);
        for source in &self.source_work {
            h.u32(source.slot);
            h.u32(source.generation);
            match self.source_cursors.get(source.slot) {
                Some(cursor) if cursor.source == *source => {
                    h.u8(1);
                    h.u64(cursor.next as u64);
                    h.u8(cursor.rescan as u8);
                }
                _ => h.u8(0),
            }
        }
        h.u64(self.child_work.len() as u64);
        for (child, source) in &self.child_work {
            h.u32(child.slot);
            h.u32(child.generation);
            h.u32(source.slot);
            h.u32(source.generation);
            h.u8((self.child_pending.get(child.slot) == Some(&(*child, *source))) as u8);
        }
    }

    pub(super) fn tags(&self, child: SlotHandle) -> &[TagId] {
        self.children
            .get(child.slot)
            .map_or(&[], |links| &links.tags)
    }

    pub(super) fn has_tag(&self, child: SlotHandle, tag: TagId) -> bool {
        self.tags(child).binary_search(&tag).is_ok()
    }

    pub(super) fn factor_bounded(
        &self,
        rules: &Rules,
        child: SlotHandle,
        kind: ModifierKind,
        base: i64,
        budget: &mut usize,
    ) -> Result<i64, ()> {
        let Some(links) = self.children.get(child.slot) else {
            return Ok(base);
        };
        let mut result = base;
        for link in links.links.iter().filter(|link| link.active) {
            for effect in &rules.data_links[link.id.0 as usize].apply_to_child {
                if let Effect::SetModifier(_, _, effect_kind, factor) = effect
                    && *effect_kind == kind
                {
                    *budget = budget.checked_sub(1).ok_or(())?;
                    result = ((i128::from(result) * i128::from(*factor)) >> 32)
                        .min(i128::from(i64::MAX)) as i64;
                }
            }
        }
        Ok(result)
    }

    pub(super) fn hash_slot(&self, slot: u32, h: &mut hash::Fnv) {
        let refs = self.sources.get(slot).map_or(&[][..], Vec::as_slice);
        h.u64(refs.len() as u64);
        for (child, index) in refs {
            h.u32(child.slot);
            h.u32(child.generation);
            h.u64(*index as u64);
        }
        let Some(links) = self.children.get(slot) else {
            h.u8(0);
            return;
        };
        h.u8(1);
        h.u64(links.links.len() as u64);
        for link in &links.links {
            h.u32(link.source.slot);
            h.u32(link.source.generation);
            h.u32(link.id.0);
            h.u8(link.keep as u8);
            h.u8(link.active as u8);
        }
    }

    fn unlink_reverse(&mut self, child: SlotHandle, link_index: usize, link: &Link) {
        if let Some(index) = link.reverse_index {
            let refs = self
                .sources
                .get_mut(link.source.slot)
                .expect("live reverse source");
            let index = index as usize;
            debug_assert_eq!(refs[index], (child, link_index));
            let last = refs.len() - 1;
            if let Some(cursor) = self.source_cursors.get_mut(link.source.slot)
                && cursor.source == link.source
                && index < cursor.next
                && last >= cursor.next
            {
                // A not-yet-scanned entry moves behind the cursor. Finish the
                // current pass and revisit it on the next fair pass.
                cursor.rescan = true;
            }
            refs.swap_remove(index);
            let moved = refs.get(index).copied();
            let empty = refs.is_empty();
            if let Some((moved, moved_index)) = moved {
                self.children
                    .get_mut(moved.slot)
                    .expect("live reverse child")
                    .links[moved_index]
                    .reverse_index = Some(index as u32);
            }
            if empty {
                self.sources.remove(link.source.slot);
            }
        }
    }
}

impl Sim {
    fn data_link_active(&self, source: SlotHandle, child: SlotHandle, id: DataLinkId) -> bool {
        let def = &self.rules.data_links[id.0 as usize];
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(child),
            source: Some(source),
            caster_house: self.owner_slot(child),
            target: Some(child),
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        };
        let mut budget = CONDITION_BUDGET;
        def.conditions
            .iter()
            .all(|&condition| self.target_condition(event, condition, &mut budget) == Ok(true))
    }

    /// Mount every authored link, including currently inactive stages.
    pub(super) fn materialize_data_link(
        &mut self,
        source: SlotHandle,
        child: SlotHandle,
        id: DataLinkId,
    ) {
        let Some(def) = self.rules.data_links.get(id.0 as usize) else {
            return;
        };
        let active = self.data_link_active(source, child, id);
        let mut link = Link {
            source,
            id,
            keep: def.on_source_lost == Some(SourceLost::Keep),
            active,
            reverse_index: None,
        };
        let tags: Vec<_> = def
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
        let mut old_tags = [false; MAX_LINK_EFFECTS];
        for (i, &tag) in tags.iter().enumerate() {
            old_tags[i] = self.has_tag_slot(SlotTarget::Entity(child), tag);
        }
        if self.entities.data_links.sources.get(source.slot).is_none() {
            self.entities
                .data_links
                .sources
                .insert(source.slot, Vec::new());
        }
        let index = self
            .entities
            .data_links
            .children
            .get(child.slot)
            .map_or(0, |links| links.links.len());
        let refs = self
            .entities
            .data_links
            .sources
            .get_mut(source.slot)
            .unwrap();
        link.reverse_index = Some(refs.len() as u32);
        refs.push((child, index));
        let speed_changed = link.active && link.affects_operation_speed(&self.rules);
        if self.entities.data_links.children.get(child.slot).is_none() {
            self.entities
                .data_links
                .children
                .insert(child.slot, ChildLinks::default());
        }
        let child_links = self
            .entities
            .data_links
            .children
            .get_mut(child.slot)
            .unwrap();
        child_links.links.push(link);
        child_links.rebuild_tags(&self.rules);
        if speed_changed {
            self.operation_speed_changed(child);
        }
        for (i, &tag) in tags.iter().enumerate() {
            self.sync_link_tag(child, tag, old_tags[i]);
        }
    }

    /// Called before the entity's generation changes, and before its base tags are removed.
    pub(super) fn remove_data_links(&mut self, entity: SlotHandle) {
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
            for tag in tags {
                // Children observe source loss, not an intermediate loss of the
                // dying source's own inherited tags. Keep freezes their last value.
                self.sync_link_tag_one(entity, tag, true);
            }
        }
        while let Some((child, index)) = self
            .entities
            .data_links
            .sources
            .get(entity.slot)
            .and_then(|refs| refs.last())
            .copied()
        {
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
                let speed_changed = links.links[index].active
                    && links.links[index].affects_operation_speed(&self.rules);
                links.links[index].active = false;
                links.rebuild_tags(&self.rules);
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
        }
    }

    /// Update the effective tag index without changing the independent base tag.
    pub(super) fn sync_link_tag(&mut self, child: SlotHandle, tag: TagId, old: bool) {
        if self.sync_link_tag_one(child, tag, old) {
            self.refresh_data_links(child);
        }
    }

    fn sync_link_tag_one(&mut self, child: SlotHandle, tag: TagId, old: bool) -> bool {
        let base = self.entities.entity_components[child.slot as usize]
            .tags
            .binary_search(&tag.0)
            .is_ok();
        let present = base || self.entities.data_links.has_tag(child, tag);
        if present {
            self.entities.entity_tags[tag.0 as usize]
                .get_or_insert_with(Default::default)
                .set(child.slot as usize, true);
        } else if let Some(set) = self.entities.entity_tags[tag.0 as usize].as_mut() {
            set.set(child.slot as usize, false);
        }
        if present == old {
            return false;
        }
        let house = self.entities.owners[child.slot as usize];
        self.house_tags.change(house, tag, present);
        self.auto_production.wake_tag(house, tag);
        let position = self.entities.positions[child.slot as usize];
        let indexed = self.is_spatial(child);
        self.spatial
            .update_tag_indexed(child, position, tag, old, present, indexed);
        true
    }

    fn refresh_data_links(&mut self, source: SlotHandle) {
        self.entities.data_links.schedule_source(source);
        self.drain_data_link_work();
    }

    pub(super) fn begin_data_link_frame(&mut self) {
        self.entities.data_links.work_remaining = LINK_WORK_PER_FRAME;
        self.drain_data_link_work();
    }

    fn drain_data_link_work(&mut self) {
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

#[cfg(test)]
mod tests;
