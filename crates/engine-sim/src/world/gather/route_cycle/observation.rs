// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// All route intents in one frame see the same pre-transfer inventory.
    pub(super) fn delivery_has_room(
        &self,
        house: crate::HouseId,
        id: engine_schema::CounterId,
        cache: &mut Vec<((crate::HouseId, engine_schema::CounterId), bool)>,
    ) -> bool {
        let key = (house, id);
        if let Some((_, result)) = cache.iter().find(|(k, _)| *k == key) {
            return *result;
        }
        let r = self.rules.counters()[id.0 as usize]
            .reserve
            .as_ref()
            .expect("compiled route account");
        let room = self.reserve_stores(house, r).any(|e| {
            let used: i128 = r
                .items
                .iter()
                .map(|item| {
                    i128::from(
                        self.counter_slot(SlotTarget::Entity(e), item.stock)
                            .unwrap_or_default(),
                    )
                })
                .sum();
            used < i128::from(r.capacity)
        });
        cache.push((key, room));
        room
    }
    pub fn gather_resource(&self, entity: EntityId) -> Option<TileResourceId> {
        let handle = self.registry.get(entity)?;
        self.gather
            .tasks
            .get(handle.slot as usize)?
            .as_ref()
            .filter(|t| t.owner == handle)
            .and_then(|t| match t.source {
                TaskSource::Resource(resource) => Some(resource),
                TaskSource::Entity => None,
            })
    }
    /// Current depot of a returning route and whether its mover has reached the dock.
    pub fn route_delivery(&self, entity: EntityId) -> Option<(EntityId, bool)> {
        let actor = self.registry.get(entity)?;
        let task = self.gather.tasks.get(actor.slot as usize)?.as_ref()?;
        if task.owner != actor || !task.returning {
            return None;
        }
        let depot = task.depot?;
        if self.owner_slot(depot) != Some(task.house) || !self.permitted_depot(actor, depot) {
            return None;
        }
        Some((
            self.registry.id(depot)?,
            self.position(entity)?.cell_floor() == task.destination?,
        ))
    }
    /// Elapsed contact time at a validated destination, for visible delivery art.
    pub fn route_service_ticks(&self, entity: EntityId) -> Option<u64> {
        let (_, true) = self.route_delivery(entity)? else {
            return None;
        };
        let actor = self.registry.get(entity)?;
        Some(
            self.frame.saturating_sub(
                self.gather.tasks[actor.slot as usize]
                    .as_ref()?
                    .service_since?,
            ),
        )
    }

    pub(super) fn route_carries_load(
        &self,
        owner: SlotHandle,
        counters: &[engine_schema::CounterId],
    ) -> bool {
        counters.iter().any(|&id| {
            self.counter_slot(SlotTarget::Entity(owner), id)
                .is_some_and(|value| value > self.rules.counters()[id.0 as usize].min)
        })
    }

    pub const MAX_ROUTE_ACTIVITY_TAGS: usize = 16;

    /// Count owned, on-map providers once across overlapping tags. Bound
    /// workers contribute to their depot only through their configured link.
    /// An idle search, an empty recall or a pending placement is not work.
    pub fn observe_route_activity(
        &self,
        observer: HouseId,
        tags: &[engine_schema::TagId],
    ) -> Option<(u32, u32)> {
        if observer.0 as usize >= self.houses.len()
            || tags.is_empty()
            || tags.len() > Self::MAX_ROUTE_ACTIVITY_TAGS
            || tags.iter().any(|id| id.0 as usize >= self.rules.tag_count)
        {
            return None;
        }
        let mut total = 0;
        let mut active = 0;
        for (index, &tag) in tags.iter().enumerate() {
            for actor in self.tagged_handles(tag) {
                if self.owner_slot(actor) != Some(observer)
                    || self.position_slot(actor).is_none()
                    || self.topology_blueprint_pending(actor)
                    || tags[..index]
                        .iter()
                        .any(|&previous| self.has_tag_slot(SlotTarget::Entity(actor), previous))
                {
                    continue;
                }
                total += 1;
                let working = |id: SlotHandle, link: Option<engine_schema::DataLinkId>| {
                    let Some(task) = self
                        .gather
                        .tasks
                        .get(id.slot as usize)
                        .and_then(Option::as_ref)
                    else {
                        return false;
                    };
                    if task.owner != id
                        || task.house != observer
                        || self.owner_slot(id) != Some(observer)
                    {
                        return false;
                    }
                    let Some(cycle) = self
                        .template_slot(id)
                        .and_then(|t| self.rules.templates()[t.0 as usize].route_cycle.as_ref())
                    else {
                        return false;
                    };
                    if link.is_some() && cycle.depot.link != link {
                        return false;
                    }
                    if task.returning {
                        self.route_carries_load(id, &cycle.counters)
                    } else {
                        match task.source {
                            TaskSource::Resource(_) => task.mine.is_some(),
                            TaskSource::Entity => task.destination.is_some(),
                        }
                    }
                };
                if working(actor, None)
                    || self
                        .spatial_links(actor)
                        .any(|(child, link)| working(child, Some(link)))
                {
                    active += 1;
                }
            }
        }
        Some((active, total))
    }

    /// Visible work pose without exposing the resource type, route, or payload amount.
    pub fn route_activity(&self, entity: EntityId) -> Option<(Option<u64>, bool)> {
        let actor = self.registry.get(entity)?;
        let task = self.gather.tasks.get(actor.slot as usize)?.as_ref()?;
        if task.owner != actor || self.owner_slot(actor) != Some(task.house) {
            return None;
        }
        let current = self.position(entity)?.cell_floor();
        let cycle = self.rules.templates()[self.template_slot(actor)?.0 as usize]
            .route_cycle
            .as_ref()?;
        let loading = task
            .service_since
            .filter(|_| !task.returning && task.mine == Some(current))
            .map(|start| self.frame.saturating_sub(start));
        Some((loading, self.route_carries_load(actor, &cycle.counters)))
    }
}
