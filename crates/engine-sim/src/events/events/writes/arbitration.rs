// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod helpers;

use super::*;
use crate::topology::preflight::TopologyPreflightError;

impl Sim {
    fn expand_retirements(
        &self,
        roots: &mut Vec<(SlotHandle, PendingWrite)>,
        budget: &mut DerivedBudget,
    ) -> BucketResult {
        if roots.is_empty()
            || roots.len() == 1
                && self.container_children(roots[0].0).is_empty()
                && self.attachment_children(roots[0].0).is_empty()
        {
            return Ok(());
        }
        roots.sort_unstable_by_key(|(entity, write)| (*entity, write.rule));
        roots.dedup_by_key(|(entity, _)| *entity);
        let mut expanded = crate::storage::BitSet::default();
        let mut index = 0;
        while index < roots.len() {
            let (entity, write) = roots[index];
            index += 1;
            if expanded.contains(entity.slot as usize) {
                continue;
            }
            expanded.set(entity.slot as usize, true);
            let contained = self.container_children(entity);
            let attached = self.attachment_children(entity);
            budget.spend_topology(contained.len() + attached.len(), write.rule)?;
            roots.extend(
                contained
                    .iter()
                    .chain(attached)
                    .copied()
                    .map(|child| (child, write)),
            );
        }
        roots.sort_unstable_by_key(|(entity, write)| (*entity, write.rule));
        roots.dedup_by_key(|(entity, _)| *entity);
        Ok(())
    }

    pub(in crate::events_domain::events) fn prepare_writes(
        &self,
        writes: &mut Vec<PendingWrite>,
        budget: &mut DerivedBudget,
        firepower: Option<i64>,
    ) -> BucketResult<PreparedWrites> {
        self.prepare_writes_with_claims(writes, budget, firepower, &[], &[], 0, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::events_domain::events) fn prepare_writes_with_claims(
        &self,
        writes: &mut Vec<PendingWrite>,
        budget: &mut DerivedBudget,
        firepower: Option<i64>,
        external_cells: &[CellCoord],
        external_leases: &[(crate::movement::CellLease, crate::movement::GroundAccess)],
        external_births: usize,
        // 同桶外部弹道出生（ProduceEntity 产物）的发射队列需求：
        // `(出生施法者, 出生弹体模板, 来源)`。它不是 Write::Launch，
        // 但与效果发射共用同一发射队列，必须在同一次预检中合并计数。
        external_birth_launch: Option<(SlotHandle, TemplateId, EffectOrigin)>,
    ) -> BucketResult<PreparedWrites> {
        // Resolve every surface write against the same pre-state. Disable wins,
        // and Reject wins over Destroy when policies disagree in the same bucket.
        let mut reserved = Vec::new();
        let mut surface_changes = Vec::new();
        let mut changes: Vec<_> = writes
            .iter()
            .filter(|write| matches!(write.op, Write::SurfaceSpan(..)))
            .copied()
            .collect();
        changes.sort_unstable_by_key(|write| (write.op.field(), write.rule));
        let mut start = 0;
        while start < changes.len() {
            let mut origin = changes[start];
            let mut end = start + 1;
            while end < changes.len() && changes[end].op.field() == origin.op.field() {
                origin.op.merge(changes[end].op);
                end += 1;
            }
            let Write::SurfaceSpan(id, enabled, policy) = origin.op else {
                unreachable!("surface-only writes");
            };
            if enabled != self.surface_passability.span_enabled(id) {
                surface_changes.push((id, enabled));
                let span = self.surface_passability.section(id);
                let width = (i64::from(span.last.x) - i64::from(span.first.x) + 1) as usize;
                let height = (i64::from(span.last.y) - i64::from(span.first.y) + 1) as usize;
                // Charge node updates and incident endpoints before allocating or committing.
                budget.spend_topology(
                    width * height + self.surface_passability.neighbors(id).len(),
                    origin.rule,
                )?;
            }
            if !enabled && self.surface_passability.span_enabled(id) {
                let occupants = self.surface_span_occupants(id);
                budget.spend_topology(occupants.len(), origin.rule)?;
                if !occupants.is_empty() && policy == engine_schema::OccupiedSurfacePolicy::Reject {
                    return Err((origin.rule, DiagnosticKind::InvalidTopology));
                }
                for entity in occupants {
                    writes.push(PendingWrite {
                        target: SlotTarget::Entity(entity),
                        op: Write::Destroy,
                        ..origin
                    });
                }
            }
            start = end;
        }
        // A cast stage that commits this bucket owns its fee until this
        // preflight succeeds. Other operations affected by the same writes
        // still receive their normal refund authorization.
        let committing_cast = writes
            .iter()
            .find_map(|write| self.cast_operation(write.event, write.rule));
        // A host's children are destroyed by the same commit. Resolve this
        // complete set before preparing any competing identity operation or refund.
        let mut destroyed = Vec::new();
        let mut dying = Vec::new();
        for &write in writes.iter() {
            if let SlotTarget::Entity(entity) = write.target {
                if matches!(write.op, Write::Destroy) {
                    destroyed.push((entity, write));
                } else if write.rule == EffectOrigin::Retirement {
                    dying.push((entity, write));
                }
            }
        }
        self.expand_retirements(&mut destroyed, budget)?;
        if self.has_owner_links() {
            // A contained controller can be retired with its parent without
            // having a Destroy write of its own. Restore its outside leases too.
            self.expand_retirements(&mut dying, budget)?;
            for &(id, w) in destroyed.iter().chain(&dying) {
                let target = SlotTarget::Entity(id);
                if w.target != target && !self.dependents(id).is_empty() {
                    writes.push(PendingWrite {
                        target,
                        op: Write::ReleaseOwners,
                        ..w
                    });
                }
            }
        }
        let destroyed_entities: Vec<_> = destroyed.iter().map(|(entity, _)| *entity).collect();
        let bindings = self.prepare_bindings(writes, budget, &destroyed_entities)?;
        let mut retired = destroyed_entities.clone();
        retired.extend(
            writes
                .iter()
                .filter_map(|write| match (write.target, write.op) {
                    (SlotTarget::Entity(entity), Write::Transform(..)) => Some(entity),
                    _ => None,
                }),
        );
        retired.sort_unstable();
        retired.dedup();
        let ownership::PreparedOwnership {
            mut invalidated,
            owner_changes,
            transforms,
        } = self.prepare_ownership_and_transforms(writes, budget, &destroyed_entities)?;
        // Once lifecycle conflicts are checked, fees follow ordinary counter
        // arbitration and are committed before transform retirement.
        for write in writes.iter_mut() {
            if let Write::OperationDebit(counter, amount) = write.op {
                write.op = Write::Counter(counter, amount);
            }
        }
        let topology: Vec<_> = writes
            .iter()
            .filter_map(|write| {
                if let Write::Topology(op) = write.op {
                    Some((op, write.rule))
                } else {
                    None
                }
            })
            .collect();
        let topology_ops: Vec<_> = topology.iter().map(|(op, _)| *op).collect();
        let mut enqueue_blocked = destroyed_entities.clone();
        enqueue_blocked.extend(invalidated.iter().map(|(entity, _)| *entity));
        enqueue_blocked.extend(self.topology_participants(&topology_ops));
        enqueue_blocked.sort_unstable();
        enqueue_blocked.dedup();
        let mut moves: Vec<_> = writes
            .iter()
            .filter_map(|write| {
                if let (SlotTarget::Entity(entity), Write::Move(cell)) = (write.target, write.op) {
                    Some((entity, cell.x, cell.y, write.rule))
                } else {
                    None
                }
            })
            .collect();
        let mut impulse_targets: Vec<_> = writes
            .iter()
            .filter_map(|write| {
                if let (SlotTarget::Entity(entity), Write::Impulse(..)) = (write.target, write.op) {
                    Some((entity, write.rule))
                } else {
                    None
                }
            })
            .collect();
        impulse_targets.sort_unstable();
        for &(entity, rule) in &impulse_targets {
            if (enqueue_blocked.binary_search(&entity).is_ok()
                && destroyed_entities.binary_search(&entity).is_err())
                || moves.iter().any(|movement| movement.0 == entity)
            {
                return Err((rule, DiagnosticKind::InvalidTopology));
            }
        }
        moves.sort_unstable();
        for (index, &(entity, x, y, rule)) in moves.iter().enumerate() {
            if enqueue_blocked.binary_search(&entity).is_ok()
                || (index > 0
                    && moves[index - 1].0 == entity
                    && (moves[index - 1].1, moves[index - 1].2) != (x, y))
            {
                return Err((rule, DiagnosticKind::InvalidTopology));
            }
        }
        let mut all_claims = external_leases.to_vec();
        let mut held = external_leases.to_vec();
        for &(entity, template, pose, lease) in &transforms {
            let Some(lease) = lease else { continue };
            let access = self
                .ground_access_for_template(template, self.owner_slot(entity).expect("live owner"));
            for cell in self
                .template_cells(template, pose.position.cell_floor())
                .expect("preflighted footprint")
            {
                let claim = if cell == lease.cell {
                    lease
                } else {
                    crate::movement::CellLease {
                        surface: engine_map::SurfaceId(0),
                        cell,
                        slot: crate::movement::SubSlot::Whole,
                    }
                };
                all_claims.push((claim, access));
                // The old exact lease already prevents a topology arrival from
                // selecting that slot until the transform is committed.
                let already_occupied = self
                    .movement
                    .occupants(cell)
                    .into_iter()
                    .flatten()
                    .any(|owner| owner == entity)
                    && (claim.slot == crate::movement::SubSlot::Whole
                        || self
                            .movement
                            .entity_leases(entity)
                            .into_iter()
                            .flatten()
                            .any(|old| old == claim));
                if !already_occupied {
                    held.push((claim, access));
                }
            }
        }
        let prepared_topology = if topology.is_empty() {
            Vec::new()
        } else {
            let ops: Vec<_> = topology.iter().map(|(op, _)| *op).collect();
            let origin = topology.iter().map(|(_, rule)| *rule).min().unwrap();
            let prepared = self
                .prepare_topology_bounded_with_claims(
                    &ops,
                    &mut budget.topology_remaining,
                    &held,
                    &surface_changes,
                )
                .map_err(|error| {
                    (
                        origin,
                        match error {
                            TopologyPreflightError::Invalid => DiagnosticKind::InvalidTopology,
                            TopologyPreflightError::Budget => DiagnosticKind::TopologyWorkLimit,
                        },
                    )
                })?;
            let participants = self.topology_participants(&ops);
            if participants.iter().any(|entity| destroyed_entities.binary_search(entity).is_ok())
                || writes.iter().any(|write| match write.op {
                    Write::Launch(_, source) => {
                        participants.binary_search(&source).is_ok()
                            || matches!(write.target, SlotTarget::Entity(target) if participants.binary_search(&target).is_ok())
                    }
                    Write::TileEffect(..) => matches!(write.target, SlotTarget::Entity(target) if participants.binary_search(&target).is_ok()),
                    _ => false,
                })
                || writes.iter().any(|write| matches!(write.op, Write::Destroy | Write::Transform(..) | Write::RecordOwner | Write::TransferOwner(_) | Write::RestoreOwner)
                    && matches!(write.target, SlotTarget::Entity(entity) if participants.binary_search(&entity).is_ok()))
            {
                return Err((origin, DiagnosticKind::InvalidTopology));
            }
            for (op, rule) in topology {
                if matches!(
                    op,
                    crate::topology::TopologyOp::Enter { .. }
                        | crate::topology::TopologyOp::Release { .. }
                        | crate::topology::TopologyOp::Exit { .. }
                ) {
                    budget.reserve(rule)?;
                }
            }
            prepared
        };
        all_claims.extend(self.prepared_topology_claims(&prepared_topology));
        if !moves.is_empty() {
            moves.dedup_by_key(|movement| movement.0);
            let mut excluded: Vec<_> = moves.iter().map(|movement| movement.0).collect();
            excluded.extend(transforms.iter().map(|entry| entry.0));
            let mut lease_claims = crate::topology::lease::LeaseTransaction::new(self, &excluded);
            for &(lease, access) in &all_claims {
                if !lease_claims.claim_exact(lease, access) {
                    lease_claims.block_whole(lease.node());
                }
            }
            let mut destinations = Vec::with_capacity(moves.len());
            for (entity, x, y, rule) in moves {
                if self.accepts_flight_order(entity) {
                    let destination = self
                        .preflight_air_movement(entity, CellCoord { x, y })
                        .ok_or((rule, DiagnosticKind::InvalidTopology))?;
                    destinations.push((entity, destination));
                    continue;
                }
                let (destination, lease) = self
                    .preflight_single_movement(
                        entity,
                        CellCoord { x, y },
                        &mut lease_claims,
                        &mut budget.topology_remaining,
                    )
                    .map_err(|()| (rule, DiagnosticKind::TopologyWorkLimit))?
                    .ok_or((rule, DiagnosticKind::InvalidTopology))?;
                if let Some(lease) = lease {
                    all_claims.push((lease, self.ground_access(entity)));
                }
                destinations.push((entity, destination));
            }
            for write in writes.iter_mut() {
                if let (SlotTarget::Entity(entity), Write::Move(_)) = (write.target, write.op) {
                    let index = destinations
                        .binary_search_by_key(&entity, |entry| entry.0)
                        .expect("movement was preflighted");
                    write.op = Write::Move(destinations[index].1);
                }
            }
        }
        if !all_claims.is_empty()
            && let Some(origin) = writes.first().map(|write| write.rule)
        {
            self.validate_final_ground_claims(
                writes,
                &mut all_claims,
                &destroyed_entities,
                budget,
                origin,
            )?;
        }
        // Resolve refund identities against the shared pre-state. Factory
        // attribution wins when the same queued operation is also invalidated
        // through a captured member; no lifecycle mutation occurs here.
        let mut refundable = destroyed;
        refundable.append(&mut invalidated);
        refundable.sort_unstable_by_key(|(entity, write)| (*entity, write.rule));
        refundable.dedup_by_key(|(entity, _)| *entity);
        let mut affected_operations = Vec::new();
        for &(factory, write) in &refundable {
            if self.is_alive_slot(factory) {
                self.visit_production_refund_operations(factory, |operation| {
                    affected_operations.push((operation, write));
                });
                for operation in self.weapon_operations(factory) {
                    if !self.operation_committing(operation) {
                        affected_operations.push((operation, write));
                    }
                }
                self.operation_store
                    .visit_payer_operations(factory, |operation| {
                        if !self.operation_committing(operation) {
                            affected_operations.push((operation, write));
                        }
                    });
            }
        }
        if let Some(&(_, origin)) = refundable
            .iter()
            .min_by_key(|(_, write)| (write.target, write.rule))
        {
            let invalidated: Vec<_> = refundable.iter().map(|(entity, _)| *entity).collect();
            for (operation, _) in self.invalidated_cast_operations(&invalidated) {
                affected_operations.push((operation, origin));
            }
        }
        // House tags are changed only by a committed bucket. Walk only this
        // player's live operations when a grant can actually be withdrawn.
        let mut revoked = Vec::new();
        for &write in writes.iter() {
            let (SlotTarget::House(house), Write::Tag(tag, false)) = (write.target, write.op)
            else {
                continue;
            };
            if !self.has_tag_slot(write.target, tag) {
                continue;
            }
            for op in self
                .operation_store
                .casts
                .iter_caster(crate::AbilityCaster::House(house))
            {
                budget.spend_topology(1, write.rule)?;
                let record = self.operation_store.record(op);
                if self.rules.abilities[record.ability.0 as usize]
                    .activation
                    .grant_tag
                    == Some(tag)
                {
                    revoked.push(op);
                    if !self.operation_committing(op) {
                        affected_operations.push((op, write));
                    }
                }
            }
        }
        revoked.sort_unstable();
        revoked.dedup();
        affected_operations.retain(|(operation, _)| Some(*operation) != committing_cast);
        affected_operations.sort_unstable_by_key(|(operation, write)| (*operation, write.rule));
        affected_operations.dedup_by_key(|(operation, _)| *operation);
        let mut refund_operations = Vec::with_capacity(affected_operations.len());
        for (operation, origin) in affected_operations {
            budget.spend_topology(1, origin.rule)?;
            // The refund origin may identify another invalidated actor. Look
            // up the release's own executor before deciding its disposition.
            if let Some(executor) = self.transferable_release(operation)
                && let Ok(i) = refundable.binary_search_by_key(&executor, |&(entity, _)| entity)
                && matches!(
                    refundable[i].1.op,
                    Write::TransferOwner(_) | Write::RestoreOwner
                )
            {
                continue;
            }
            refund_operations.push(operation);
            self.append_operation_refund(writes, operation, origin, &retired);
        }
        self.prepare_enqueues(writes, &enqueue_blocked)?;
        let placement_diagnostics = self.prepare_placements(
            writes,
            &prepared_topology,
            budget,
            external_cells,
            external_births,
        )?;
        let (departures, arrivals) = self.topology_contact_changes(&prepared_topology);
        let cell_contacts = if arrivals.is_empty() {
            Vec::new()
        } else {
            let origin = *writes
                .iter()
                .find(|write| matches!(write.op, Write::Topology(_)))
                .expect("prepared topology has an origin");
            let contacts = self
                .cell_contact_batch(
                    &departures,
                    &arrivals,
                    Some(origin.event),
                    &mut budget.topology_remaining,
                )
                .map_err(|()| (origin.rule, DiagnosticKind::TopologyWorkLimit))?;
            for _ in &contacts {
                budget.reserve(origin.rule)?;
            }
            contacts
        };
        let has_transfers = writes.iter().any(|write| {
            matches!(
                write.op,
                Write::Transfer(..) | Write::TileTransfer(..) | Write::TileAdd(..)
            )
        });
        let mut rewrite = None;
        for write in writes.iter() {
            if let Write::SetDamage(value) = write.op {
                if value < 0 {
                    return Err((write.rule, DiagnosticKind::InvalidDamageRewrite));
                }
                if let Some((previous, origin)) = rewrite
                    && previous != value
                {
                    return Err((
                        std::cmp::min(origin, write.rule),
                        DiagnosticKind::ConflictingDamageWrites,
                    ));
                }
                rewrite = Some((value, write.rule));
            }
        }
        writes.sort_unstable_by_key(|write| {
            (
                write.target,
                write.op.field(),
                if matches!(write.op, Write::Damage(..)) {
                    damage_group(write, firepower)
                } else {
                    (None, None, None)
                },
            )
        });
        let mut read = 0;
        let mut kept = 0;
        let (retired_storage, retired_external) = self.transform_retired_slots(writes);
        let mut launch_capacity = (self.registry.available() - retired_external)
            .min(self.entities.available() - retired_storage);
        launch_capacity = launch_capacity
            .saturating_sub(external_births)
            .saturating_sub(
                writes
                    .iter()
                    .filter(|write| matches!(write.op, Write::PlaceEntity(_, Some(_))))
                    .count(),
            );
        while read < writes.len() {
            let mut merged = writes[read];
            read += 1;
            while let Some(next) = writes.get(read)
                && !matches!(
                    merged.op,
                    Write::Emit(..)
                        | Write::Flight(_)
                        | Write::PlaceEntity(..)
                        | Write::PlacementSignal(..)
                        | Write::Launch(..)
                        | Write::Enqueue(..)
                        | Write::Move(..)
                        | Write::Transfer(..)
                        | Write::TileTransfer(..)
                        | Write::Topology(..)
                        | Write::LinkEntities(..)
                        | Write::RecordOwner
                        | Write::TransferOwner(_)
                        | Write::RestoreOwner
                        | Write::Transform(..)
                )
                && (next.target, next.op.field()) == (merged.target, merged.op.field())
                && (!matches!(merged.op, Write::Damage(..))
                    || damage_group(next, firepower) == damage_group(&merged, firepower))
            {
                if let (Write::Counter(_, a), Write::Counter(_, b)) = (merged.op, next.op)
                    && let (Some(a), Some(b)) = (a.set, b.set)
                    && a != b
                {
                    return Err((
                        merged.rule.min(next.rule),
                        DiagnosticKind::ConflictingCounterWrites,
                    ));
                }
                if let (Write::Impulse(_, _, _, a, true), Write::Impulse(_, _, _, b, true)) =
                    (merged.op, next.op)
                    && a != b
                {
                    return Err((
                        merged.rule.min(next.rule),
                        DiagnosticKind::ConflictingImpulseProfiles,
                    ));
                }
                if let (Write::Appearance(a), Write::Appearance(b)) = (merged.op, next.op)
                    && a != b
                {
                    return Err((
                        merged.rule.min(next.rule),
                        DiagnosticKind::ConflictingAppearanceWrites,
                    ));
                }
                if let (Write::HouseOutcome(a), Write::HouseOutcome(b)) = (merged.op, next.op)
                    && a != b
                {
                    return Err((
                        merged.rule.min(next.rule),
                        DiagnosticKind::ConflictingHouseOutcomeWrites,
                    ));
                }
                let choose_next = match (merged.op, next.op) {
                    (Write::Signal(_, a), Write::Signal(_, b)) => match (a.reset, b.reset) {
                        (Some(a), Some(b)) if a != b => b < a,
                        (None, Some(_)) => true,
                        (Some(_), None) => false,
                        _ => preferred_event(next.event) < preferred_event(merged.event),
                    },
                    _ => preferred_event(next.event) < preferred_event(merged.event),
                };
                if choose_next {
                    merged.event = next.event;
                    merged.damage_origin = next.damage_origin;
                }
                merged.op.merge(next.op);
                merged.rule = merged.rule.min(next.rule);
                read += 1;
            }
            match &mut merged.op {
                // Preview and commit share this final, same-bucket no-op check.
                Write::SurfaceSpan(id, enabled, _)
                    if self.surface_passability.span_enabled(*id) == *enabled =>
                {
                    continue;
                }
                Write::HouseOutcome(outcome) => {
                    let SlotTarget::House(house) = merged.target else {
                        unreachable!("house outcome requires a house target");
                    };
                    if self.house_outcomes[house.0 as usize] != crate::HouseOutcome::Active {
                        continue;
                    }
                    if *outcome == crate::HouseOutcome::Defeated {
                        budget.reserve(merged.rule)?;
                    }
                }
                Write::Counter(id, counter) => {
                    let Some(value) = self.counter_write_candidate(merged.target, *id, *counter)
                    else {
                        continue;
                    };
                    counter.amount = i128::from(value);
                    if !has_transfers {
                        budget.reserve(merged.rule)?;
                    }
                }
                Write::Heal(amount) => {
                    let SlotTarget::Entity(entity) = merged.target else {
                        unreachable!("heal target must be an entity");
                    };
                    let Some(healing) = self.heal_candidate(entity, *amount).filter(|&v| v > 0)
                    else {
                        continue;
                    };
                    *amount = healing;
                    budget.reserve(merged.rule)?;
                }
                Write::SetDamage(_) => continue,
                Write::Damage(_, damage) => {
                    let SlotTarget::Entity(entity) = merged.target else {
                        unreachable!("damage target must be an entity");
                    };
                    if *damage == 0 || self.entities.health.get(entity.slot).is_none() {
                        continue;
                    }
                    budget.reserve(merged.rule)?;
                }
                Write::Emit(..) => {
                    launch_capacity = launch_capacity
                        .checked_sub(1)
                        .ok_or((merged.rule, DiagnosticKind::EntityCapacity))?;
                    budget.reserve(merged.rule)?;
                }
                Write::Flight(f) => {
                    let slots = 1 + usize::from(f.count);
                    launch_capacity = launch_capacity
                        .checked_sub(slots)
                        .ok_or((merged.rule, DiagnosticKind::EntityCapacity))?;
                    self.prepare_flight(f, merged.rule, budget)?;
                }
                Write::Launch(template, source) => {
                    if let Some(q) = self.launch_queue(*template) {
                        reserved.push((*source, q, merged.rule));
                    }
                    let valid_target = match merged.target {
                        SlotTarget::Entity(target) => self.spatial_pose_slot(target).is_some(),
                        SlotTarget::Global => merged.event.target_cell.is_some_and(|cell| {
                            self.map.as_ref().and_then(|map| map.cell(cell)).is_some()
                        }),
                        _ => false,
                    };
                    if self.weapon_pose(*source).is_none() || !valid_target {
                        return Err((merged.rule, DiagnosticKind::InvalidTopology));
                    }
                    launch_capacity = launch_capacity
                        .checked_sub(1)
                        .ok_or((merged.rule, DiagnosticKind::EntityCapacity))?;
                }
                _ => {}
            }
            writes[kept] = merged;
            kept += 1;
        }
        // 外部弹道出生（ProduceEntity）在实体化时才调用发射，不经过 Write::Launch，
        // 但它与同桶效果发射竞争同一发射队列。把它并入 reserved 分组，使「同源同队列
        // 剩余名额不足」在提交前的预检阶段干净拒绝，而不是在提交阶段 .expect  panic。
        if let Some((source, template, rule)) = external_birth_launch
            && let Some(queue) = self.launch_queue(template)
        {
            reserved.push((source, queue, rule));
        }
        reserved.sort_unstable();
        for group in reserved.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
            let (source, queue, rule) = group[0];
            if group.len() > self.local_queue_free(source, queue) {
                return Err((rule, DiagnosticKind::EntityCapacity));
            }
        }
        writes.truncate(kept);
        self.reserve_tile_capacity(writes)?;
        if has_transfers {
            self.prepare_transfers(writes, budget, firepower, &retired, &owner_changes)?;
        }
        let fog = if self.fog_mode().is_some() {
            let mut origin = None;
            let ops: Vec<_> = writes
                .iter()
                .filter_map(|write| {
                    if let Write::Fog(op) = write.op {
                        origin = Some(
                            origin.map_or(write.rule, |old: EffectOrigin| old.min(write.rule)),
                        );
                        Some(op)
                    } else {
                        None
                    }
                })
                .collect();
            if let Some(origin) = origin {
                Some(
                    self.fog_prepare(&ops, &mut budget.topology_remaining)
                        .map_err(|()| (origin, DiagnosticKind::FogWorkLimit))?,
                )
            } else {
                None
            }
        } else {
            None
        };
        Ok(PreparedWrites {
            bindings,
            fog,
            remaining: rewrite.map_or(self.damage.remaining, |(remaining, _)| remaining),
            topology: prepared_topology,
            retired,
            refund_operations,
            revoked,
            placement_diagnostics,
            cell_contacts,
            owner_changes,
            transforms,
        })
    }
}
