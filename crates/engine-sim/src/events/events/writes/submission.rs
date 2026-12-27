// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(in crate::events_domain::events) fn authorize_prepared_writes(
        &mut self,
        prepared: PreparedWrites,
    ) -> AuthorizedWrites {
        self.mark_operation_refunds(&prepared.refund_operations);
        AuthorizedWrites {
            bindings: prepared.bindings,
            fog: prepared.fog,
            topology: prepared.topology,
            retired: prepared.retired,
            revoked: prepared.revoked,
            placement_diagnostics: prepared.placement_diagnostics,
            cell_contacts: prepared.cell_contacts,
            owner_changes: prepared.owner_changes,
            transforms: prepared.transforms,
        }
    }

    pub(in crate::events_domain::events) fn commit_writes<const TRACE: bool>(
        &mut self,
        writes: &[PendingWrite],
        prepared: &mut AuthorizedWrites,
        context: EventContext,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
    ) {
        if let Some(fog) = prepared.fog.take() {
            self.fog_commit(fog);
        }
        for (origin, kind) in prepared.placement_diagnostics.drain(..) {
            match origin {
                EffectOrigin::Event(rule) => self.diagnostics.push(Diagnostic {
                    frame: self.frame,
                    rule,
                    kind,
                }),
                EffectOrigin::Ability(..) | EffectOrigin::Cast(..) | EffectOrigin::Retirement => {
                    self.reject_ability(AbilityDiagnosticKind::PlacementSkipped(kind));
                }
            }
        }
        self.set_data_link_retirements(&prepared.retired);
        // Capture all damage multipliers before any topology or lifecycle write.
        let mut elevations = std::mem::take(&mut self.damage.elevation_factors);
        if !self.rules.elevation_model.damage_by_delta.is_empty() {
            elevations.extend(writes.iter().map(|write| {
                let (Write::Damage(..), SlotTarget::Entity(target)) = (write.op, write.target)
                else {
                    return 1_i64 << 32;
                };
                let (_, source, _) = damage_group(write, context.firepower);
                let event = write.event;
                let origin_z =
                    if event.bucket == Some(Bucket::ReachTarget) && source == event.source {
                        event
                            .entity()
                            .and_then(|entity| self.impact_origin_z(entity))
                    } else {
                        source.and_then(|source| self.weapon_pose(source).map(|pose| pose.z))
                    };
                origin_z.zip(self.spatial_pose_slot(target)).map_or(
                    1_i64 << 32,
                    |(origin, pose)| {
                        crate::weapons::elevation_factor(
                            &self.rules.elevation_model.damage_by_delta,
                            origin,
                            pose.z,
                        )
                    },
                )
            }));
        }
        if !prepared.topology.is_empty() {
            let notifications: Vec<_> = writes
                .iter()
                .filter_map(|write| {
                    let Write::Topology(op) = write.op else {
                        return None;
                    };
                    let (bucket, entity, host) = match op {
                        crate::topology::TopologyOp::Enter { entity, host } => {
                            (Bucket::EnterContainer, entity, host)
                        }
                        crate::topology::TopologyOp::Release { entity, .. }
                        | crate::topology::TopologyOp::Exit { entity, .. } => {
                            // Preflight orders operations by unique entity. Blocked optional
                            // exits reserve no cells and must not publish an exit event.
                            if prepared
                                .topology
                                .binary_search_by_key(&entity, |p| p.op.entity())
                                .is_err()
                            {
                                return None;
                            }
                            (Bucket::ExitContainer, entity, self.topology_host(entity)?)
                        }
                        _ => return None,
                    };
                    Some(Event {
                        bucket: Some(bucket),
                        subject: SlotTarget::Entity(entity),
                        source: Some(host),
                        target: Some(entity),
                        caster_house: write.event.caster_house,
                        target_cell: None,
                        target_surface: None,
                        depth: write.event.depth + 1,
                        sequence_parent: context.event.sequence_parent,
                    })
                })
                .collect();
            self.commit_topology(std::mem::take(&mut prepared.topology));
            queue.extend(notifications);
        }
        // Apply resource deletions first so a full quota can be recycled by
        // another insertion in the same successfully preflighted bucket.
        for write in writes {
            if let Write::TileSet(id, cell, 0) = write.op {
                self.tile_resources.set_amount(cell, id, 0, 0);
            }
        }
        for (index, &write) in writes.iter().enumerate().filter(|(_, write)| {
            !matches!(
                write.op,
                Write::Destroy
                    | Write::Topology(..)
                    | Write::Transform(..)
                    | Write::SurfaceSpan(..)
                    | Write::TileSet(_, _, 0)
            )
        }) {
            self.commit_write::<TRACE>(
                write,
                context,
                queue,
                chain,
                elevations.get(index).copied().unwrap_or(1_i64 << 32),
                &prepared.transforms,
            );
        }
        for op in prepared.revoked.drain(..) {
            self.withdraw_grant(op);
        }
        for (id, binding) in prepared.bindings.drain(..) {
            self.install_binding(id, binding);
        }
        // Lifecycle changes follow ordinary writes so cleanup sees links and
        // modifiers created by other targets in this same bucket.
        for (index, &write) in writes
            .iter()
            .enumerate()
            .filter(|(_, write)| matches!(write.op, Write::Transform(..)))
        {
            self.commit_write::<TRACE>(
                write,
                context,
                queue,
                chain,
                elevations.get(index).copied().unwrap_or(1_i64 << 32),
                &prepared.transforms,
            );
        }
        // Despawn after all writes so lifecycle cleanup removes any newly set links.
        for (index, &write) in writes
            .iter()
            .enumerate()
            .filter(|(_, write)| matches!(write.op, Write::Destroy))
        {
            self.commit_write::<TRACE>(
                write,
                context,
                queue,
                chain,
                elevations.get(index).copied().unwrap_or(1_i64 << 32),
                &prepared.transforms,
            );
        }
        // After normal lifecycle cleanup all affected leases have been released.
        for write in writes {
            if let Write::SurfaceSpan(id, enabled, _) = write.op
                && self.surface_passability.span_enabled(id) != enabled
            {
                let map = self.map.as_deref().expect("surface operation requires map");
                self.surface_passability.set(map, id, enabled);
                if !enabled {
                    let disabled: Vec<_> = self.surface_passability.section(id).nodes().collect();
                    self.cancel_surface_target_operations(&disabled);
                }
                for node in self
                    .surface_passability
                    .section(id)
                    .nodes()
                    .chain(self.surface_passability.neighbors(id).iter().copied())
                {
                    self.movement.mark_surface_change(node);
                }
            }
        }
        elevations.clear();
        self.damage.elevation_factors = elevations;
        self.finalize_data_link_transfers();
        self.clear_data_link_retirements();
        self.flush_pending_statuses::<TRACE>();
        queue.append(&mut prepared.cell_contacts);
        for mut event in prepared.owner_changes.drain(..) {
            event.sequence_parent = context.event.sequence_parent;
            queue.push(event);
        }
    }

    fn commit_write<const TRACE: bool>(
        &mut self,
        write: PendingWrite,
        context: EventContext,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
        elevation: i64,
        transforms: &[(
            SlotHandle,
            TemplateId,
            SpatialPose,
            Option<crate::movement::CellLease>,
        )],
    ) {
        let event = Event {
            sequence_parent: context.event.sequence_parent,
            ..write.event
        };
        match write.op {
            Write::Fog(_) => {} // The whole fog batch was committed before ordinary writes.
            Write::MapSight(present) => {
                if let SlotTarget::Entity(entity) = write.target {
                    self.commit_map_sight(entity, present);
                }
            }
            Write::MapShroud(radius, present) => {
                if let SlotTarget::Entity(entity) = write.target {
                    self.commit_map_shroud(entity, radius, present);
                }
            }
            Write::Emit(template, cell, surface, origin) => {
                let SlotTarget::House(house) = write.target else {
                    unreachable!()
                };
                let pose = self
                    .spawn_ground_pose(
                        template,
                        house,
                        Position::at_cell_center(cell),
                        surface,
                        None,
                    )
                    .expect("preflighted point");
                if self.rules.templates()[template.0 as usize]
                    .locomotor
                    .is_some()
                {
                    self.emit_projectile(pose, template, house, origin)
                        .expect("validated independent projectile");
                    return;
                }
                let id = self
                    .register_spawn(template, house, pose)
                    .expect("reserved point");
                self.spawn_topology_as_with_lease(id, template, pose.position, false, None);
                if self.presentation.is_some() {
                    self.record_presentation(crate::PresentationEvent::Emitted {
                        entity: self.registry.id(id).expect("emitted entity"),
                        template,
                        pose,
                    });
                }
                queue.push(Event {
                    bucket: Some(Bucket::Spawn),
                    subject: SlotTarget::Entity(id),
                    source: event.entity(),
                    caster_house: Some(house),
                    target: None,
                    target_cell: None,
                    target_surface: None,
                    depth: event.depth + 1,
                    sequence_parent: event.sequence_parent,
                });
            }
            Write::Flight(group) => {
                let SlotTarget::House(house) = write.target else {
                    unreachable!()
                };
                self.commit_flight(group, house, event, queue);
            }
            Write::PlacementSignal(_, signal) => {
                queue.push(placement::placement_signal(write, signal))
            }
            Write::PlaceEntity(_, cell) => {
                if let Some((cell, template)) = cell {
                    let SlotTarget::House(house) = write.target else {
                        unreachable!()
                    };
                    let mut born = self
                        .spawn_root(template, house, Position::at_cell_center(cell), None, 0)
                        .expect("preflighted cell placement");
                    born.depth = event.depth + 1;
                    born.sequence_parent = event.sequence_parent;
                    queue.push(born);
                }
            }
            Write::HouseOutcome(outcome) => {
                let SlotTarget::House(house) = write.target else {
                    unreachable!("house outcome requires a house target");
                };
                self.house_outcomes[house.0 as usize] = outcome;
                if outcome == crate::HouseOutcome::Defeated {
                    queue.push(Event {
                        bucket: Some(Bucket::HouseDefeated),
                        subject: SlotTarget::House(house),
                        source: None,
                        caster_house: event.caster_house,
                        target: None,
                        target_cell: None,
                        target_surface: None,
                        depth: event.depth + 1,
                        sequence_parent: event.sequence_parent,
                    });
                }
            }
            Write::Tag(tag, present) => self.commit_tag(write.target, tag, present),
            Write::Counter(id, counter) => {
                if self.presentation.is_some()
                    && counter.attributable
                    && let SlotTarget::House(house) = write.target
                    && let SlotTarget::Entity(source) = write.event.subject
                    && let EffectOrigin::Event(rule) = write.rule
                    && let Some(before) = counter
                        .prior
                        .or_else(|| self.counter_slot(write.target, id))
                    && let Ok(delta) = i64::try_from(counter.amount - i128::from(before))
                    && delta != 0
                {
                    self.observe_counter_commit(source, house, id, rule, delta);
                }
                self.commit_counter(write.target, id, counter.amount as i64, counter.prior);
                queue.push(Event {
                    sequence_parent: event.sequence_parent,
                    caster_house: event.caster_house,
                    ..Event::counter(write.target, id, event.depth + 1)
                });
            }
            Write::OperationDebit(..) => unreachable!("operation debit must be normalized"),
            Write::Signal(id, timer) => {
                let target = TimerTarget::from_subject(write.target).expect("valid timer target");
                let kind = TimerKind::Signal(id);
                if timer.cancel {
                    self.timers.cancel(target, kind);
                } else {
                    if let Some(delay) = timer.reset {
                        let due = self.frame.saturating_add(delay);
                        let source = if matches!(
                            event.bucket,
                            Some(Bucket::Damage(_) | Bucket::ReachTarget | Bucket::TilePulse(_))
                        ) {
                            event.source
                        } else {
                            event.source.or_else(|| event.entity())
                        };
                        self.timers
                            .set_with_caster(target, kind, due, event.caster_house, source);
                    }
                    if timer.paused.is_some() || timer.extend > 0 {
                        self.timers.edit_signal(
                            target,
                            kind,
                            self.frame,
                            timer.extend,
                            timer.paused,
                        );
                    }
                }
            }
            Write::Modifier(kind, source, modifier) => {
                if let SlotTarget::Entity(target) = write.target {
                    let factor = match modifier {
                        ModifierWrite::Remove => None,
                        ModifierWrite::Set(factor) => Some(factor),
                    };
                    if self.entities.modifiers.set(target, source, kind, factor) {
                        self.invalidate_effective_modifiers(target);
                    }
                    if modifiers::is_operation_speed(kind) {
                        self.operation_speed_changed(target);
                    }
                }
            }
            Write::Status(id, present) => {
                if let SlotTarget::Entity(target) = write.target {
                    if TRACE && !present && self.entities.statuses.contains(target, id) {
                        self.trace_entity(
                            self.registry.id(target),
                            RuleTraceEvent::Status {
                                status: id,
                                change: TraceStatusChange::Removed,
                                validator: None,
                                pulse: None,
                            },
                        );
                    }
                    let updates_speed = !present && self.status_updates_operation_speed(id);
                    self.set_status_presence(target, id, present);
                    if updates_speed {
                        self.operation_speed_changed(target);
                    }
                }
            }
            Write::Impulse(x, y, z, profile, explicit) => {
                if let SlotTarget::Entity(target) = write.target {
                    self.apply_impulse(target, (x, y, z), profile, explicit);
                }
            }
            Write::Heal(amount) => {
                let SlotTarget::Entity(target) = write.target else {
                    unreachable!("heal target must be an entity");
                };
                if let Some(next) = self.commit_heal(
                    target,
                    amount,
                    event.entity().or(event.source),
                    event.depth + 1,
                    event.sequence_parent,
                ) {
                    queue.push(next);
                }
            }
            Write::Damage(warhead, damage) => {
                let SlotTarget::Entity(target) = write.target else {
                    unreachable!("damage target must be an entity");
                };
                let token = chain.token(&mut self.damage);
                let (caster_house, source, firepower) = damage_group(&write, context.firepower);
                let depth = if event.depth == 0
                    && matches!(
                        write.rule,
                        EffectOrigin::Ability(..) | EffectOrigin::Cast(..)
                    ) {
                    // A shot starts its own damage chain. Later sequence stages
                    // and rule-derived damage still advance their inherited depth.
                    0
                } else {
                    event.depth + 1
                };
                self.damage.pending.push(Hit {
                    source,
                    target,
                    caster_house,
                    firepower,
                    elevation,
                    damage: damage.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
                    warhead,
                    depth,
                    chain: Some(token),
                    sequence_parent: event.sequence_parent,
                });
            }
            Write::AddField(id, cell, level, radius) => {
                self.add_field::<TRACE>(cell, id, level, radius)
            }
            Write::TileEffect(id, cell) => {
                let source = if matches!(
                    event.bucket,
                    Some(Bucket::Damage(_) | Bucket::ReachTarget | Bucket::TilePulse(_))
                ) {
                    event.source
                } else {
                    event.source.or_else(|| event.entity())
                };
                let def = &self.rules.tile_effects[id.0 as usize];
                self.tile_effects
                    .apply(cell, id, source, event.caster_house, self.frame, def);
            }
            Write::TileSet(resource, cell, amount) => {
                let due = self
                    .frame
                    .saturating_add(self.rules.tile_resources[resource.0 as usize].interval);
                self.tile_resources.set_amount(cell, resource, amount, due);
            }
            Write::PreventDeath => self.damage.prevent_death = true,
            Write::Appearance(value) => {
                if let SlotTarget::Entity(entity) = write.target
                    && self.is_alive_slot(entity)
                {
                    self.watch_identity_change(entity);
                    match value {
                        Some(face) => {
                            self.entities.appearances.insert(entity.slot, face);
                        }
                        None => {
                            self.entities.appearances.remove(entity.slot);
                        }
                    }
                }
            }
            Write::LinkEntities(source, child, link) => {
                if self.is_alive_slot(source) && self.is_alive_slot(child) {
                    self.materialize_data_link(source, child, link);
                }
            }
            Write::Enqueue(ability, request) => {
                self.commit_request(write.target, ability, request, write.event.bucket);
            }
            Write::Move(cell) => {
                let SlotTarget::Entity(entity) = write.target else {
                    unreachable!()
                };
                if self.accepts_flight_order(entity) {
                    let source = write.event.entity().filter(|&actor| actor != entity);
                    self.commit_prepared_air_movement(entity, cell, source);
                } else {
                    self.commit_prepared_movement(entity, cell);
                }
            }
            Write::SetDamage(_) => {}
            Write::Transfer(..) | Write::TileTransfer(..) | Write::TileAdd(..) => {
                unreachable!("transfers are resolved before commit")
            }
            Write::Topology(_) => unreachable!("topology committed as a batch"),
            Write::ReleaseOwners | Write::ClaimOwner(_) | Write::BindOwner(..) => {
                unreachable!("owner binding preflight")
            }
            Write::RecordOwner => {
                let SlotTarget::Entity(entity) = write.target else {
                    unreachable!()
                };
                self.record_owner(entity);
            }
            Write::TransferOwner(house) => {
                let SlotTarget::Entity(entity) = write.target else {
                    unreachable!()
                };
                self.forget_binding(entity);
                self.commit_owner_change(entity, house);
            }
            Write::RestoreOwner => {
                let SlotTarget::Entity(entity) = write.target else {
                    unreachable!()
                };
                let house = self
                    .saved_owner(entity)
                    .expect("preflighted owner snapshot");
                self.forget_binding(entity);
                self.commit_owner_change(entity, house);
                self.clear_saved_owner(entity);
            }
            Write::Transform(template, inherit, _) => {
                let SlotTarget::Entity(entity) = write.target else {
                    unreachable!()
                };
                let index = transforms
                    .binary_search_by_key(&entity, |entry| entry.0)
                    .expect("preflighted transform");
                let (_, _, mut pose, lease) = transforms[index];
                let house = self.owner_slot(entity).expect("live transform owner");
                if let Some(lease) = lease {
                    pose.position = crate::movement::slot_center(
                        lease,
                        self.ground_access_for_template(template, house).slots,
                    )
                    .expect("validated transform slot");
                    if pose.surface_id == 0 {
                        pose.z = self
                            .terrain_z(pose.position)
                            .expect("validated transform terrain");
                    }
                }
                if inherit.contains(engine_schema::TransformInherit::IN_PLACE) {
                    let presentation_source = self.presentation.as_ref().map(|_| {
                        (
                            self.registry.id(entity).expect("live transform identity"),
                            self.entities.templates[entity.slot as usize],
                            self.spatial_pose_slot(entity).expect("live transform pose"),
                        )
                    });
                    self.replace_template_in_place(
                        entity,
                        template,
                        pose,
                        lease,
                        inherit.contains(engine_schema::TransformInherit::LIFE_RATIO),
                    );
                    if let Some(profile) = self.template_air_profile(template)
                        && self.entities.vector_bodies.get(entity.slot).is_none()
                    {
                        self.take_off_controlled(entity, profile);
                    }
                    if let Some((old_entity, old_template, old_pose)) = presentation_source {
                        let new_pose = self.spatial_pose_slot(entity).unwrap_or(pose);
                        self.record_presentation(crate::PresentationEvent::EntityTransformed {
                            old_entity,
                            old_template,
                            old_pose,
                            new_entity: self.registry.id(entity).expect("transform identity"),
                            new_template: template,
                            new_pose,
                        });
                    }
                    queue.push(Event {
                        bucket: Some(Bucket::Spawn),
                        subject: SlotTarget::Entity(entity),
                        source: None,
                        caster_house: event.caster_house,
                        target: None,
                        target_cell: if inherit
                            .contains(engine_schema::TransformInherit::TARGET_CELL)
                        {
                            write.event.target_cell
                        } else {
                            None
                        },
                        target_surface: if inherit
                            .contains(engine_schema::TransformInherit::TARGET_CELL)
                        {
                            write.event.target_surface
                        } else {
                            None
                        },
                        depth: event.depth + 1,
                        sequence_parent: event.sequence_parent,
                    });
                } else {
                    let mut stocks = Vec::new();
                    for account in self.rules.counters() {
                        if let Some(r) = &account.reserve
                            && r.follow_transform
                        {
                            for item in &r.items {
                                if let Some(amount) =
                                    self.counter_slot(SlotTarget::Entity(entity), item.stock)
                                    && amount > 0
                                {
                                    stocks.push((item.stock, amount));
                                }
                            }
                        }
                    }
                    let carry = inherit.1.and_then(|id| {
                        self.counter_slot(SlotTarget::Entity(entity), id)
                            .map(|value| (id, value))
                    });
                    let hp = if inherit.contains(engine_schema::TransformInherit::LIFE_RATIO) {
                        let old_template = self.entities.templates[entity.slot as usize];
                        let old_max = self.rules.templates()[old_template.0 as usize]
                            .max_hp
                            .unwrap();
                        let new_max = self.rules.templates()[template.0 as usize].max_hp.unwrap();
                        let old_hp = *self.entities.health.get(entity.slot).unwrap();
                        Some(
                            ((i128::from(old_hp) * i128::from(new_max)) / i128::from(old_max))
                                .clamp(1, i128::from(new_max)) as i64,
                        )
                    } else {
                        None
                    };
                    let presentation_source = self.presentation.as_ref().map(|_| {
                        (
                            self.registry.id(entity).expect("live transform identity"),
                            self.entities.templates[entity.slot as usize],
                            self.spatial_pose_slot(entity).expect("live transform pose"),
                        )
                    });
                    let checkpoint = self.transfer_checkpoint(entity);
                    let carried_statuses =
                        self.entities.statuses.for_transform(&self.rules, entity);
                    // Preflight rejects children unless Contents is explicit and they all fit.
                    let binding = self.entities.ownership.get(entity.slot).copied();
                    let linked = self.entities.dependents.remove(entity.slot);
                    let passengers = self.entities.container_children.remove(entity.slot);
                    self.despawn_entity_with_refund::<TRACE>(entity, false);
                    let child = self
                        .register_spawn(template, house, pose)
                        .expect("preflighted birth capacity");
                    self.rekey_owner_links(entity, child, binding, linked);
                    self.spawn_topology_as_with_lease(child, template, pose.position, true, lease);
                    self.restore_transformed_statuses(child, carried_statuses);
                    if let Some(index) = passengers {
                        self.adopt_passengers(child, index);
                    }
                    self.pair_transformed_source(checkpoint, entity, child);
                    for (counter, amount) in stocks {
                        self.set_counter(SlotTarget::Entity(child), counter, amount);
                    }
                    if let Some(hp) = hp {
                        self.entities.health.insert(child.slot, hp);
                    }
                    if let Some((counter, value)) = carry {
                        self.set_counter(SlotTarget::Entity(child), counter, value);
                    }
                    if let Some((old_entity, old_template, old_pose)) = presentation_source {
                        self.record_presentation(crate::PresentationEvent::EntityTransformed {
                            old_entity,
                            old_template,
                            old_pose,
                            new_entity: self.registry.id(child).expect("new transform identity"),
                            new_template: template,
                            new_pose: pose,
                        });
                    }
                    queue.push(Event {
                        bucket: Some(Bucket::Spawn),
                        subject: SlotTarget::Entity(child),
                        source: None,
                        caster_house: event.caster_house,
                        target: None,
                        target_cell: if inherit
                            .contains(engine_schema::TransformInherit::TARGET_CELL)
                        {
                            write.event.target_cell
                        } else {
                            None
                        },
                        target_surface: if inherit
                            .contains(engine_schema::TransformInherit::TARGET_CELL)
                        {
                            write.event.target_surface
                        } else {
                            None
                        },
                        depth: event.depth + 1,
                        sequence_parent: event.sequence_parent,
                    });
                    if let Some((counter, value)) = carry
                        && value != self.rules.counters()[counter.0 as usize].initial
                    {
                        queue.push(Event {
                            sequence_parent: event.sequence_parent,
                            caster_house: Some(house),
                            ..Event::counter(SlotTarget::Entity(child), counter, event.depth + 1)
                        });
                    }
                }
            }
            Write::Launch(template, source) => {
                let firepower = context
                    .firepower
                    .expect("selected ability has a firepower factor");
                let owner = event
                    .caster_house
                    .expect("firing house captured in the event");
                match write.target {
                    SlotTarget::Entity(target) => self.launch_projectile_for_house(
                        source,
                        target,
                        template,
                        firepower,
                        owner,
                        context.burst_index,
                    ),
                    SlotTarget::Global => match event.target_surface {
                        Some(target) => self.launch_projectile_at_surface(
                            source,
                            target,
                            template,
                            firepower,
                            owner,
                            context.burst_index,
                        ),
                        None => self.launch_projectile_at_cell(
                            source,
                            event.target_cell.expect("validated ground target"),
                            template,
                            firepower,
                            owner,
                            context.burst_index,
                        ),
                    },
                    _ => unreachable!("validated projectile target"),
                }
                .expect("validated projectile and reserved birth capacity");
            }
            Write::SurfaceSpan(..) => unreachable!("surface writes commit after lifecycle"),
            Write::Destroy => {
                if let SlotTarget::Entity(entity) = write.target
                    && self.is_alive_slot(entity)
                {
                    let ability = match write.rule {
                        EffectOrigin::Ability(id, _) | EffectOrigin::Cast(_, _, id) => Some(id),
                        EffectOrigin::Event(_) | EffectOrigin::Retirement => None,
                    };
                    self.remove_entity::<TRACE>(entity, false, true, ability);
                }
            }
        }
    }
}
