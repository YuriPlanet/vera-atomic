// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Birth-time data-link contributions with generation-safe source lifetimes.

use super::*;
use engine_schema::{DataLinkId, DestinationSelector, ModifierKind, SourceLost};
use storage::DenseSparseSet;

const MAX_LINK_EFFECTS: usize = 16;
const MAX_LINK_CONDITIONS: usize = 64;
// At most 256 factories can eject per frame; bounding the entire condition
// group here keeps link evaluation bounded even with shared condition DAGs.
const CONDITION_BUDGET: usize = 64;

#[derive(Clone, Copy)]
struct Link {
    source: SlotHandle,
    keep: bool,
    // Derived reverse-list index; absent after a Keep source is lost.
    reverse_index: Option<u32>,
    tags: [TagId; MAX_LINK_EFFECTS],
    tag_count: u8,
    modifiers: [(ModifierKind, i64); MAX_LINK_EFFECTS],
    modifier_count: u8,
}

impl Link {
    fn tags(&self) -> &[TagId] {
        &self.tags[..usize::from(self.tag_count)]
    }
    fn modifiers(&self) -> &[(ModifierKind, i64)] {
        &self.modifiers[..usize::from(self.modifier_count)]
    }
}

/// Each child has at most one link. Reverse lists exist only while the source is live.
#[derive(Default)]
pub(super) struct DataLinks {
    children: DenseSparseSet<Link>,
    sources: DenseSparseSet<Vec<SlotHandle>>,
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

/// A rally is an explicit ejection effect, targeting a configured relative offset.
pub(super) fn rally_supported(rules: &Rules, ability: engine_schema::AbilityId) -> bool {
    let Some(def) = rules.abilities.get(ability.0 as usize) else {
        return false;
    };
    if def.eject_effect.is_empty() {
        return true;
    }
    def.eject_effect.as_slice()
        == [Effect::MoveTo(
            ActorSelector::Child,
            DestinationSelector::RallyPoint,
        )]
        && def
            .queue_manager
            .and_then(|id| rules.queue_managers.get(id.0 as usize))
            .is_some_and(|manager| {
                manager
                    .rally_offset
                    .is_some_and(|(x, y)| (-64..=64).contains(&x) && (-64..=64).contains(&y))
            })
        && def
            .produce_entity
            .and_then(|id| rules.templates().get(id.0 as usize))
            .is_some_and(|child| child.locomotor.is_some())
}

impl DataLinks {
    pub(super) fn tags(&self, child: SlotHandle) -> &[TagId] {
        self.children.get(child.slot).map_or(&[], Link::tags)
    }

    pub(super) fn has_tag(&self, child: SlotHandle, tag: TagId) -> bool {
        self.tags(child).binary_search(&tag).is_ok()
    }

    pub(super) fn factor_bounded(
        &self,
        child: SlotHandle,
        kind: ModifierKind,
        base: i64,
        budget: &mut usize,
    ) -> Result<i64, ()> {
        let Some(link) = self.children.get(child.slot) else {
            return Ok(base);
        };
        let Ok(i) = link
            .modifiers()
            .binary_search_by_key(&kind, |entry| entry.0)
        else {
            return Ok(base);
        };
        *budget = budget.checked_sub(1).ok_or(())?;
        Ok(
            ((i128::from(base) * i128::from(link.modifiers[i].1)) >> 32).min(i128::from(i64::MAX))
                as i64,
        )
    }

    pub(super) fn hash_slot(&self, slot: u32, h: &mut hash::Fnv) {
        let Some(link) = self.children.get(slot) else {
            h.u8(0);
            return;
        };
        h.u8(1);
        h.u32(link.source.slot);
        h.u32(link.source.generation);
        h.u8(link.keep as u8);
        h.u64(u64::from(link.tag_count));
        for tag in link.tags() {
            h.u32(tag.0);
        }
        h.u64(u64::from(link.modifier_count));
        for (kind, factor) in link.modifiers() {
            h.u8(*kind as u8);
            h.i64(*factor);
        }
    }

    fn unlink_child(&mut self, child: SlotHandle) -> Option<Link> {
        let link = self.children.remove(child.slot)?;
        if let Some(index) = link.reverse_index {
            let refs = self
                .sources
                .get_mut(link.source.slot)
                .expect("live reverse source");
            let index = index as usize;
            debug_assert_eq!(refs[index], child);
            refs.swap_remove(index);
            let moved = refs.get(index).copied();
            let empty = refs.is_empty();
            if let Some(moved) = moved {
                self.children
                    .get_mut(moved.slot)
                    .expect("live reverse child")
                    .reverse_index = Some(index as u32);
            }
            if empty {
                self.sources.remove(link.source.slot);
            }
        }
        Some(link)
    }
}

impl Sim {
    /// Snapshot only the authored contributions for which the source conditions hold.
    pub(super) fn materialize_data_link(
        &mut self,
        source: SlotHandle,
        child: SlotHandle,
        id: DataLinkId,
    ) {
        let Some(def) = self.rules.data_links.get(id.0 as usize) else {
            return;
        };
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(child),
            source: Some(source),
            caster_house: self.owner_slot(child),
            target: Some(child),
            depth: 0,
            sequence_parent: None,
        };
        let mut budget = CONDITION_BUDGET;
        for &condition in &def.conditions {
            if self.target_condition(event, condition, &mut budget) != Ok(true) {
                return;
            }
        }
        let mut link = Link {
            source,
            keep: def.on_source_lost == Some(SourceLost::Keep),
            reverse_index: None,
            tags: [TagId(0); MAX_LINK_EFFECTS],
            tag_count: 0,
            modifiers: [(ModifierKind::WeaponDamage, 0); MAX_LINK_EFFECTS],
            modifier_count: 0,
        };
        for &effect in &def.apply_to_child {
            match effect {
                Effect::SetTag { tag, .. } => {
                    link.tags[usize::from(link.tag_count)] = tag;
                    link.tag_count += 1;
                }
                Effect::SetModifier(_, _, kind, factor) => {
                    link.modifiers[usize::from(link.modifier_count)] = (kind, factor);
                    link.modifier_count += 1;
                }
                _ => unreachable!("link validated at initialization"),
            }
        }
        link.tags[..usize::from(link.tag_count)].sort_unstable();
        link.modifiers[..usize::from(link.modifier_count)].sort_unstable_by_key(|entry| entry.0);
        let mut old_tags = [false; MAX_LINK_EFFECTS];
        for (i, &tag) in link.tags().iter().enumerate() {
            old_tags[i] = self.has_tag_slot(SlotTarget::Entity(child), tag);
        }
        if self.entities.data_links.sources.get(source.slot).is_none() {
            self.entities
                .data_links
                .sources
                .insert(source.slot, Vec::new());
        }
        let refs = self
            .entities
            .data_links
            .sources
            .get_mut(source.slot)
            .unwrap();
        link.reverse_index = Some(refs.len() as u32);
        refs.push(child);
        debug_assert!(self.entities.data_links.children.get(child.slot).is_none());
        self.entities.data_links.children.insert(child.slot, link);
        for (i, &tag) in link.tags().iter().enumerate() {
            self.sync_link_tag(child, tag, old_tags[i]);
        }
    }

    /// Called before the entity's generation changes, and before its base tags are removed.
    pub(super) fn remove_data_links(&mut self, entity: SlotHandle) {
        if let Some(link) = self.entities.data_links.unlink_child(entity) {
            for &tag in link.tags() {
                self.sync_link_tag(entity, tag, true);
            }
        }
        while let Some(child) = self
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
                .is_some_and(|link| link.source == entity && link.keep);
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
                    .reverse_index = None;
            } else {
                let Some(link) = self.entities.data_links.unlink_child(child) else {
                    break;
                };
                for &tag in link.tags() {
                    self.sync_link_tag(child, tag, true);
                }
            }
        }
    }

    /// Update the effective tag index without changing the independent base tag.
    pub(super) fn sync_link_tag(&mut self, child: SlotHandle, tag: TagId, old: bool) {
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
            return;
        }
        let house = self.entities.owners[child.slot as usize];
        self.house_tags.change(house, tag, present);
        self.auto_production.wake_tag(house, tag);
        let position = self.entities.positions[child.slot as usize];
        let indexed = self.is_spatial(child);
        self.spatial
            .update_tag_indexed(child, position, tag, old, present, indexed);
    }

    /// Uses the same movement arbitration and diagnostics as ordinary player orders.
    pub(super) fn issue_factory_rally(
        &mut self,
        factory: SlotHandle,
        child: SlotHandle,
        ability: engine_schema::AbilityId,
    ) {
        let def = &self.rules.abilities[ability.0 as usize];
        if def.eject_effect.is_empty() {
            return;
        }
        let Some((dx, dy)) = def
            .queue_manager
            .and_then(|id| self.rules.queue_managers[id.0 as usize].rally_offset)
        else {
            return;
        };
        let Some(origin) = self.position_slot(factory).map(Position::cell_floor) else {
            return;
        };
        if let Some(house) = self.owner_slot(child) {
            if let Some((x, y)) = origin.x.checked_add(dx).zip(origin.y.checked_add(dy)) {
                self.issue_movement(house, &[child], &[CellCoord { x, y }], false, false);
            } else {
                // Use the normal movement diagnostic for an unrepresentable target.
                self.issue_movement(house, &[child], &[], false, false);
            }
        }
    }
}
