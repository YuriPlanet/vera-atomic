// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Default)]
pub(in crate::events_domain::events) struct PreparedOwnership {
    pub(in crate::events_domain::events) invalidated: Vec<(SlotHandle, PendingWrite)>,
    pub(in crate::events_domain::events) owner_changes: Vec<Event>,
    pub(in crate::events_domain::events) transforms: Vec<(
        SlotHandle,
        TemplateId,
        SpatialPose,
        Option<crate::movement::CellLease>,
    )>,
}

fn retired_generations(storage: u32, external_id: u64) -> (usize, usize) {
    (
        usize::from(storage == u32::MAX),
        usize::from(external_id >> 32 == u64::from(u32::MAX)),
    )
}

impl Sim {
    /// A transform releases and then allocates in each independent allocator.
    /// Only a generation at its maximum fails to return its old slot.
    pub(in crate::events_domain::events) fn transform_retired_slots(
        &self,
        writes: &[PendingWrite],
    ) -> (usize, usize) {
        let mut storage = 0;
        let mut external = 0;
        for write in writes {
            if let (SlotTarget::Entity(entity), Write::Transform(_, inherit, _)) =
                (write.target, write.op)
                && !inherit.contains(engine_schema::TransformInherit::IN_PLACE)
            {
                let id = self
                    .registry
                    .id(entity)
                    .expect("validated transform identity");
                let (storage_retired, external_retired) =
                    retired_generations(entity.generation, id.to_wire());
                storage += storage_retired;
                external += external_retired;
            }
        }
        (storage, external)
    }

    /// Check all identity and ownership changes before deriving refunds or
    /// committing any part of the bucket.
    pub(in crate::events_domain::events) fn prepare_ownership_and_transforms(
        &self,
        writes: &[PendingWrite],
        budget: &mut DerivedBudget,
        destroyed: &[SlotHandle],
    ) -> BucketResult<PreparedOwnership> {
        let mut actions: Vec<_> = writes
            .iter()
            .copied()
            .filter(|write| {
                matches!(
                    write.op,
                    Write::RecordOwner
                        | Write::TransferOwner(_)
                        | Write::RestoreOwner
                        | Write::Transform(..)
                )
            })
            .collect();
        if actions.is_empty() {
            return Ok(PreparedOwnership::default());
        }
        actions.sort_unstable_by_key(|write| write.target);
        if actions
            .windows(2)
            .any(|pair| pair[0].target == pair[1].target)
        {
            return Err((actions[0].rule, DiagnosticKind::InvalidTopology));
        }
        let mut targets: Vec<_> = writes
            .iter()
            .enumerate()
            .map(|(i, write)| (write.target, i))
            .collect();
        targets.sort_unstable();
        let mut transforms = Vec::new();
        let mut product_demands: Vec<(HouseId, TemplateId)> = Vec::new();
        let mut leases = crate::topology::lease::LeaseTransaction::new(self, &[]);
        let mut refunds = Vec::new();
        let mut notifications = Vec::new();
        for write in &actions {
            budget.spend_topology(1, write.rule)?;
            let SlotTarget::Entity(entity) = write.target else {
                unreachable!()
            };
            if !self.is_alive_slot(entity) {
                return Err((write.rule, DiagnosticKind::InvalidTopology));
            }
            if destroyed.binary_search(&entity).is_ok() {
                return Err((write.rule, DiagnosticKind::InvalidTopology));
            }
            let first = targets.partition_point(|entry| entry.0 < write.target);
            let last = targets.partition_point(|entry| entry.0 <= write.target);
            let local = &targets[first..last];
            if local
                .iter()
                .any(|entry| matches!(writes[entry.1].op, Write::Destroy))
            {
                return Err((write.rule, DiagnosticKind::InvalidTopology));
            }
            match write.op {
                Write::TransferOwner(_) | Write::RestoreOwner => {
                    let house = match write.op {
                        Write::TransferOwner(house) => house,
                        Write::RestoreOwner => self
                            .saved_owner(entity)
                            .ok_or((write.rule, DiagnosticKind::InvalidTopology))?,
                        _ => unreachable!(),
                    };
                    let previous = self.owner_slot(entity).expect("live owner");
                    if previous != house {
                        if self.event_rules.listens(
                            Bucket::OwnerChanged(None),
                            self.entities.templates[entity.slot as usize],
                        ) {
                            budget.reserve(write.rule)?;
                            notifications.push(Event {
                                bucket: Some(Bucket::OwnerChanged(Some((previous, house)))),
                                subject: SlotTarget::Entity(entity),
                                source: write.event.source,
                                caster_house: write.event.caster_house,
                                target: write.event.target,
                                target_cell: write.event.target_cell,
                                target_surface: None,
                                depth: write.event.depth + 1,
                                sequence_parent: write.event.sequence_parent,
                            });
                        }
                        let tags = self.entities.entity_components[entity.slot as usize]
                            .tags
                            .len()
                            + self.entities.data_links.tags(entity).len();
                        budget.spend_topology(3 * tags, write.rule)?;
                        refunds.push((entity, *write));
                    }
                }
                Write::Transform(template, inherit, offset) => {
                    if self
                        .entities
                        .vector_bodies
                        .get(entity.slot)
                        .is_some_and(|body| body.phase == crate::vector_body::MotionPhase::Body)
                    {
                        return Err((write.rule, DiagnosticKind::InvalidTopology));
                    }
                    let Some(def) = self.rules.templates().get(template.0 as usize) else {
                        return Err((write.rule, DiagnosticKind::InvalidTopology));
                    };
                    budget.spend_topology(
                        3 * def.footprint.len().max(1) + 1 + self.container_children(entity).len(),
                        write.rule,
                    )?;
                    if !inherit.contains(engine_schema::TransformInherit::IN_PLACE) {
                        budget.spend_topology(self.entities.statuses.count(entity), write.rule)?;
                    }
                    let old = self.entities.templates[entity.slot as usize];
                    let old_footprint = self.rules.templates()[old.0 as usize].footprint.len();
                    if old_footprint > 1 && self.movement.entity_leases(entity)[0].is_some() {
                        budget.spend_topology(old_footprint, write.rule)?;
                    }
                    if local.iter().any(|entry| {
                        !matches!(
                            writes[entry.1].op,
                            Write::Transform(..) | Write::OperationDebit(..) | Write::Status(..)
                        )
                    }) {
                        return Err((write.rule, DiagnosticKind::InvalidTopology));
                    }
                    let pose = self
                        .transform_pose(entity, template, offset, inherit)
                        .ok_or((write.rule, DiagnosticKind::InvalidTopology))?;
                    if let Some(id) = inherit.1
                        && (!self.rules.templates()
                            [self.entities.templates[entity.slot as usize].0 as usize]
                            .counters
                            .contains(&id)
                            || self.counter_slot(SlotTarget::Entity(entity), id).is_none())
                    {
                        return Err((write.rule, DiagnosticKind::InvalidTopology));
                    }
                    if inherit.contains(engine_schema::TransformInherit::LIFE_RATIO) {
                        let old = self.entities.templates[entity.slot as usize];
                        let old_hp = self.rules.templates()[old.0 as usize].max_hp;
                        let new_hp = self.rules.templates()[template.0 as usize].max_hp;
                        if old_hp.is_none_or(|hp| hp <= 0)
                            || new_hp.is_none_or(|hp| hp <= 0)
                            || self.entities.health.get(entity.slot).is_none()
                        {
                            return Err((write.rule, DiagnosticKind::InvalidTopology));
                        }
                    }
                    let preferred = self.movement.entity_leases(entity)[0].map(|lease| lease.slot);
                    leases.release_entity(entity);
                    let house = self.owner_slot(entity).expect("live transform owner");
                    if old != template
                        && self.rules.templates()[template.0 as usize]
                            .production_limit
                            .is_some_and(|limit| limit > 0)
                    {
                        product_demands.push((house, template));
                    }
                    let placed = def.blueprint;
                    let lease = self
                        .plan_spawn_lease_on_surface(
                            &mut leases,
                            template,
                            house,
                            (pose.position, engine_map::SurfaceId(pose.surface_id)),
                            placed,
                            preferred,
                        )
                        .map_err(|()| (write.rule, DiagnosticKind::InvalidTopology))?;
                    transforms.push((entity, template, pose, lease));
                    refunds.push((entity, *write));
                    budget.reserve(write.rule)?;
                    if inherit.1.is_some() {
                        budget.reserve(write.rule)?;
                    }
                }
                _ => {}
            }
        }
        product_demands.sort_unstable();
        let mut start = 0;
        while start < product_demands.len() {
            let key = product_demands[start];
            let end = product_demands.partition_point(|&demand| demand == key);
            let free = self.template_product_free(key.0, key.1).unwrap_or(0);
            if (end - start) as u32 > free {
                return Err((actions[0].rule, DiagnosticKind::InvalidTopology));
            }
            start = end;
        }
        self.validate_slot_ownership_changes(&actions, destroyed, budget)?;
        let (retired_storage, retired_external) = self.transform_retired_slots(writes);
        if retired_storage > self.entities.available()
            || retired_external > self.registry.available()
        {
            return Err((actions[0].rule, DiagnosticKind::InvalidTopology));
        }
        Ok(PreparedOwnership {
            invalidated: refunds,
            owner_changes: notifications,
            transforms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::retired_generations;

    #[test]
    fn allocator_generations_retire_independently_at_their_limits() {
        let almost_retired = u64::from(u32::MAX - 1) << 32;
        let retired = (u64::from(u32::MAX) << 32) | 17;
        assert_eq!(retired_generations(u32::MAX - 1, almost_retired), (0, 0));
        assert_eq!(retired_generations(u32::MAX, almost_retired), (1, 0));
        assert_eq!(retired_generations(u32::MAX - 1, retired), (0, 1));
        assert_eq!(retired_generations(u32::MAX, retired), (1, 1));
    }
}
