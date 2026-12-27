// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn group(&self, target: SlotTarget) -> Option<&Group> {
        match target {
            SlotTarget::Ally(AllianceId(id)) => self
                .alliances
                .binary_search_by_key(&id, |g| g.0)
                .ok()
                .map(|i| &self.alliances[i].1),
            SlotTarget::Side(SideId(id)) => self
                .sides
                .binary_search_by_key(&id, |g| g.0)
                .ok()
                .map(|i| &self.sides[i].1),
            SlotTarget::Global => Some(&self.global),
            _ => None,
        }
    }
    pub(crate) fn group_mut(&mut self, target: SlotTarget) -> Option<&mut Group> {
        match target {
            SlotTarget::Ally(AllianceId(id)) => self
                .alliances
                .binary_search_by_key(&id, |g| g.0)
                .ok()
                .map(|i| &mut self.alliances[i].1),
            SlotTarget::Side(SideId(id)) => self
                .sides
                .binary_search_by_key(&id, |g| g.0)
                .ok()
                .map(|i| &mut self.sides[i].1),
            SlotTarget::Global => Some(&mut self.global),
            _ => None,
        }
    }
    pub(crate) fn commit_tag(&mut self, target: SlotTarget, tag: TagId, present: bool) {
        match target {
            SlotTarget::Entity(entity) => return self.set_entity_tag(entity.slot, tag, present),
            SlotTarget::House(id) => self.houses[id.0 as usize].tags.set(tag.0 as usize, present),
            target => self.set_group_tag(target, tag, present),
        }
        if let Some(w) = &mut self.watches {
            w.tag(target, tag);
        }
    }
    pub(crate) fn set_group_tag(&mut self, target: SlotTarget, tag: TagId, present: bool) {
        if present && let SlotTarget::Ally(AllianceId(id)) = target {
            ensure_group(&mut self.alliances, id);
        }
        if let Some(group) = self.group_mut(target) {
            group.tags.set(tag.0 as usize, present);
        }
        self.prune_unreferenced_group(target);
    }
    pub(crate) fn prune_unreferenced_group(&mut self, target: SlotTarget) {
        if let SlotTarget::Ally(AllianceId(id)) = target
            && !self.house_setup.iter().any(|house| house.alliance == id)
        {
            remove_empty_group(&mut self.alliances, id);
        }
    }
}
pub(crate) fn new_groups(ids: impl Iterator<Item = u32>) -> Vec<(u32, Group)> {
    let mut groups = Vec::new();
    for id in ids {
        ensure_group(&mut groups, id);
    }
    groups
}
pub(crate) fn ensure_group(groups: &mut Vec<(u32, Group)>, id: u32) {
    if let Err(i) = groups.binary_search_by_key(&id, |g| g.0) {
        groups.insert(i, (id, Group::default()));
    }
}
pub(crate) fn remove_empty_group(groups: &mut Vec<(u32, Group)>, id: u32) {
    if let Ok(i) = groups.binary_search_by_key(&id, |g| g.0)
        && groups[i].1.tags.is_empty()
        && groups[i].1.counters.is_empty()
    {
        groups.remove(i);
    }
}
