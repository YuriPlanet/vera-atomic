// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::*;

impl Sim {
    /// Combined Q32.32 factor in stable source order, or None for a stale entity ID.
    pub fn modifier_factor(
        &self,
        entity: EntityId,
        kind: engine_schema::ModifierKind,
    ) -> Option<i64> {
        self.registry
            .get(entity)
            .map(|handle| self.combined_modifier(handle, kind))
    }
    pub fn new(rules: Rules, house_count: u32) -> Self {
        Self::try_new(rules, house_count).expect("simulation rules contain unsupported operations")
    }
    /// Rejects attached operations that this simulation cannot execute.
    pub fn try_new(rules: Rules, house_count: u32) -> Result<Self, InitError> {
        if house_count > MAX_PLAYERS {
            return Err(InitError {
                player_limit_exceeded: true,
                ..InitError::default()
            });
        }
        let setups = (0..house_count)
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect();
        Self::try_new_inner(rules, setups, None, None, None)
    }
    pub fn try_new_on_map(
        rules: Rules,
        houses: Vec<HouseSetup>,
        map: Arc<StaticMap>,
    ) -> Result<Self, InitError> {
        if houses.len() > MAX_PLAYERS as usize {
            return Err(InitError {
                player_limit_exceeded: true,
                ..InitError::default()
            });
        }
        Self::try_new_inner(rules, houses, Some(map), None, None)
    }
    pub(crate) fn try_new_inner(
        rules: Rules,
        setups: Vec<HouseSetup>,
        map: Option<Arc<StaticMap>>,
        prepared_resources: Option<tile_resources::TileResources>,
        fog_mode: Option<engine_schema::FogMode>,
    ) -> Result<Self, InitError> {
        let house_count = setups.len() as u32;
        let event_rules = events::EventRules::new(&rules);
        let mut unsupported = events::compute_unsupported(&rules, &event_rules, map.is_some());
        if fog_mode.is_some() && !rules.fog_of_war().enabled {
            unsupported.reject(
                RuntimeUnsupported::FogOfWar,
                None,
                RuntimeUnsupportedReason::Field("room mode requires enabled FogOfWar"),
            );
        }
        events::validate_placement_houses(&rules, house_count, &mut unsupported);
        let gather = gather::Gather::new(&rules, map.is_some(), &mut unsupported);
        if !unsupported.details.is_empty() {
            return Err(unsupported);
        }
        let map = super::navigation_map::assemble(&rules, map).map_err(|navigation| InitError {
            navigation: Some(navigation),
            ..InitError::default()
        })?;
        let watches = crate::watch::WatchState::new(&rules, map.as_deref(), house_count)?;
        let surface_passability =
            super::passability::SurfacePassability::new(&rules, map.as_deref());
        let ui_button_validation = ui_view::UiButtonValidationCache::new(&rules);
        let tag_count = rules.tag_count();
        let counter_count = rules.counters().len();
        let mut timers = timers::Timers::default();
        event_rules.arm_global(&mut timers);
        let mut house_counter_index = vec![None; counter_count];
        let mut initials = Vec::new();
        for (id, def) in rules.counters().iter().enumerate() {
            if def.scope == Scope::House {
                house_counter_index[id] = Some(initials.len());
                initials.push(def.initial);
            }
        }
        let houses = (0..house_count)
            .map(|_| House {
                counters: initials.clone(),
                ..House::default()
            })
            .collect();
        let rules_fingerprint = rules.simulation_fingerprint();
        let threat_sources_fingerprint = rules.threat_sources_fingerprint();
        let auto_production = auto_production::AutoProduction::new(&rules, house_count as usize);
        let mut house_tags = house_tags::HouseTags::new(house_count as usize);
        house_tags.watch_rules(&rules);
        let map_fingerprint = map.as_ref().map(|map| map.fingerprint());
        let mut movement = movement::Movement::new(map.clone());
        movement.prewarm_zones(map.as_deref(), &rules);
        let fields = world::fields::CellFields::new(map.as_deref());
        let tile_effects = tile_effects::TileEffects::new(map.as_deref());
        let nonexclusive = nonexclusive::Nonexclusive::new(map.clone());
        let tile_resources = match prepared_resources {
            Some(resources) => resources,
            None => tile_resources::TileResources::prepare(map.as_deref(), &rules, None).map_err(
                |error| match error {
                    tile_resources::TileResourceInitError::Rule(id) => {
                        scene::resource_rule_error(id)
                    }
                    _ => unreachable!("no scene entries"),
                },
            )?,
        };
        let weapons = weapons::Weapons::new(&rules, map.as_deref());
        let queue_automatic_inputs = rules
            .abilities
            .iter()
            .enumerate()
            .map(|(index, def)| {
                def.search_area.is_some()
                    && def.queue_manager.is_some()
                    && abilities::validate_automatic_cast_fields(
                        &rules,
                        engine_schema::AbilityId(index as u32),
                        map.is_some(),
                        crate::abilities_domain::validation::ValidationContext::QueueLane,
                    )
                    .is_ok()
            })
            .collect();
        let fog = if rules.fog_of_war().enabled {
            let Some(bounds) = map.as_deref().and_then(|map| map.bounds()) else {
                unsupported.reject(
                    RuntimeUnsupported::FogOfWar,
                    None,
                    RuntimeUnsupportedReason::Field("enabled FogOfWar requires a nonempty map"),
                );
                return Err(unsupported);
            };
            let mode = fog_mode.unwrap_or(rules.fog_of_war().mode);
            let Some(fog) = world::fog::FogState::new(bounds, house_count as usize, mode) else {
                unsupported.reject(
                    RuntimeUnsupported::FogOfWar,
                    None,
                    RuntimeUnsupportedReason::Field("FogOfWar storage exceeds available capacity"),
                );
                return Err(unsupported);
            };
            let mut fog = fog;
            if watches.as_ref().is_some_and(|w| w.observes()) {
                fog.watch_changes();
            }
            fog.refresh_alliances(&setups);
            Some(fog)
        } else {
            None
        };
        let mut spatial = spatial::SpatialIndex::new(map.as_deref());
        spatial.configure_centers(rules.templates());
        let detection_bounds = visibility::detection_bounds(&rules, &spatial);
        spatial.configure_tags(
            rules.tag_count(),
            rules
                .search_areas
                .iter()
                .filter_map(|area| area.index_tag)
                .chain(
                    rules
                        .statuses
                        .iter()
                        .filter_map(|s| s.policy.visibility.map(|v| v.detector_tag)),
                )
                .chain(
                    rules
                        .templates()
                        .iter()
                        .flat_map(|entity| {
                            [
                                entity.visibility_detector_tag,
                                entity.identity.detector_tag,
                                entity
                                    .identity
                                    .intent
                                    .map(engine_schema::IntentSignal::detector),
                            ]
                        })
                        .flatten(),
                ),
        );
        let production = production::Production::new(&rules, house_count as usize);
        Ok(Self {
            rules,
            rules_fingerprint,
            threat_sources_fingerprint,
            frame: 0,
            halted: false,
            entities: EntityStore::new(tag_count, counter_count),
            registry: identity::EntityRegistry::default(),
            houses,
            house_outcomes: vec![HouseOutcome::Active; house_count as usize],
            house_tags,
            auto_production,
            alliances: scopes::new_groups(setups.iter().map(|h| h.alliance)),
            sides: scopes::new_groups(setups.iter().map(|h| h.side)),
            house_setup: setups,
            global: Group::default(),
            map,
            map_fingerprint,
            surface_passability,
            movement,
            house_counter_index,
            roots: Vec::new(),
            cell_entry_events: Vec::new(),
            nonexclusive,
            cell_contact_work_remaining: nonexclusive::CONTACT_WORK_PER_FRAME,
            cell_contact_budget_exhausted: false,
            operation_counter_events: Vec::new(),
            pending_operation_funds: Vec::new(),
            flushing_operation_funds: false,
            retiring_accounts: Vec::new(),
            chain: Vec::new(),
            diagnostics: Vec::new(),
            event_rules,
            watches,
            event_writes: events::BucketWrites::default(),
            sequences: events::Sequences::default(),
            timers,
            cooldowns: cooldowns::Cooldowns::default(),
            elapsed_timers: Vec::new(),
            damage: damage::Damage::default(),
            fields,
            tile_effects,
            tile_resources,
            gather,
            vector_scratch: vector_body::Scratch::default(),
            vector_collision_budget_exhausted: false,
            vector_body_credit: 0,
            effect_work_remaining: MAX_FRAME_EFFECT_WORK,
            topology_work_remaining: topology::preflight::MAX_TOPOLOGY_WORK,
            attachment_slots: Vec::new(),
            area_work_remaining: MAX_FRAME_AREA_WORK,
            tile_placements_remaining: TILE_PLACEMENTS_PER_FRAME,
            weapons,
            spatial,
            fog,
            detection_bounds,
            production,
            queue_automatic_inputs,
            abilities: abilities::Abilities::default(),
            operation_store: operation_store::OperationStore::new(counter_count),
            ui_button_validation,
            rule_trace: None,
            presentation: None,
        })
    }
    /// Diagnostics from the most recent attempted frame, in deterministic order.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Whether a vector step was deferred because its collision work was exhausted.
    pub fn vector_collision_budget_exhausted(&self) -> bool {
        self.vector_collision_budget_exhausted
    }
    pub(crate) fn despawn_entity<const TRACE: bool>(&mut self, entity: SlotHandle) {
        self.despawn_entity_with_refund::<TRACE>(entity, true);
    }
    pub(crate) fn despawn_entity_with_refund<const TRACE: bool>(
        &mut self,
        entity: SlotHandle,
        refund: bool,
    ) {
        self.remove_entity::<TRACE>(entity, refund, false, None, None);
    }
    pub(crate) fn destroy_entity_with_refund<const TRACE: bool>(
        &mut self,
        entity: SlotHandle,
        refund: bool,
    ) {
        self.remove_entity::<TRACE>(entity, refund, true, None, None);
    }
    pub(crate) fn remove_entity<const TRACE: bool>(
        &mut self,
        entity: SlotHandle,
        refund: bool,
        destroyed: bool,
        ability: Option<engine_schema::AbilityId>,
        contact_source: Option<SlotHandle>,
    ) {
        self.retire_exit_track::<TRACE>(entity, destroyed);
        self.watch_retire(entity, destroyed);
        self.drop_owner_links(entity);
        self.forget_producer(entity, false);
        let owns_retirement = self.retiring_accounts.is_empty();
        if owns_retirement {
            self.retiring_accounts = self.topology_subtree(entity);
        }
        let owns_link_batch = !self.data_link_batch_active();
        if owns_link_batch {
            self.set_data_link_retirements(&[]);
        }
        if self.entities.service_clients.get(entity.slot).is_some()
            || self.controlled_service(entity).is_some()
        {
            self.invalidate_service_clients(entity);
        }
        let observation = if destroyed {
            self.capture_presentation_destruction(entity, ability, contact_source)
        } else {
            None
        };
        self.retire_entity_operations(entity, refund, &[]);
        self.operation_store.detach_entity_payer(entity);
        self.despawn_topology_children::<TRACE>(entity, refund, destroyed);
        self.remove_data_links(entity);
        let slot = entity.slot;
        let house = self.entities.owners[slot as usize];
        self.change_product_count(house, self.entities.templates[slot as usize], -1);
        self.auto_production.unmount(house, entity);
        for &tag in &self.entities.entity_components[slot as usize].tags {
            self.house_tags.change(house, TagId(tag), false);
            if let Some(w) = &mut self.watches {
                w.owned(house, TagId(tag));
            }
            self.auto_production.wake_tag(house, TagId(tag));
        }
        self.clear_map_sources(entity);
        if let Some(pose) = self.spatial_pose_slot(entity) {
            if !self.topology_blueprint_pending(entity) {
                self.fog_sight(
                    house,
                    self.entities.templates[slot as usize],
                    pose.position.cell_floor(),
                    false,
                );
            }
            let membership =
                spatial::Membership::for_pose(pose, self.entities.health.get(slot).is_some());
            self.spatial.remove(entity, pose.position, membership);
        }
        self.surface_passability.crossings.remove(entity.slot);
        self.spatial.clear_tags(entity);
        self.weapons.despawn(entity);
        self.timers.remove_entity(entity);
        self.cooldowns.retire_all(entity);
        self.release_topology_occupancy(entity);
        if let Some(observation) = observation {
            self.record_presentation(observation);
        }
        if TRACE {
            let id = self.registry.id(entity);
            for status in self.entities.statuses.ids(entity) {
                self.trace_entity(
                    id,
                    RuleTraceEvent::Status {
                        status,
                        change: TraceStatusChange::Removed,
                        validator: None,
                        pulse: None,
                    },
                );
            }
        }
        self.registry.remove(entity);
        let speed_targets = self.entities.modifiers.speed_targets(entity);
        self.entities.despawn(entity);
        for target in speed_targets {
            self.operation_speed_changed(target);
        }
        if owns_link_batch {
            self.finalize_data_link_transfers();
            self.clear_data_link_retirements();
        }
        if owns_retirement {
            self.retiring_accounts.clear();
        }
        self.settle_service_releases();
    }
    pub(crate) fn add_counter(&mut self, target: SlotTarget, id: CounterId, delta: i64) -> bool {
        let Some(value) = self.counter_candidate(target, id, i128::from(delta)) else {
            return false;
        };
        self.set_counter(target, id, value);
        true
    }
    pub(crate) fn counter_candidate(
        &self,
        target: SlotTarget,
        id: CounterId,
        delta: i128,
    ) -> Option<i64> {
        let def = &self.rules.counters()[id.0 as usize];
        let old = self.counter_slot(target, id).expect("valid counter target");
        let value =
            (i128::from(old) + delta).clamp(i128::from(def.min), i128::from(def.max)) as i64;
        (value != old).then_some(value)
    }
    pub(crate) fn set_entity_tag(&mut self, slot: u32, tag: TagId, present: bool) {
        let entity = SlotHandle {
            slot,
            generation: self.entities.generations[slot as usize],
        };
        let old = self.has_tag_slot(SlotTarget::Entity(entity), tag);
        self.entities.set_tag(slot, tag.0, present);
        self.sync_link_tag(entity, tag, old);
    }
    pub(crate) fn set_counter(&mut self, target: SlotTarget, id: CounterId, value: i64) {
        self.commit_counter(target, id, value, None);
    }
    pub(crate) fn commit_counter(
        &mut self,
        target: SlotTarget,
        id: CounterId,
        value: i64,
        prior: Option<i64>,
    ) {
        if let Some(w) = &mut self.watches {
            w.counter(target, id);
        }
        let nondefault = value != self.rules.counters()[id.0 as usize].initial;
        match target {
            SlotTarget::Entity(e) => {
                let increased = self.counter_slot(target, id).is_some_and(|old| value > old);
                self.entities.set_counter(e.slot, id.0, value, nondefault);
                self.auto_production.wake_entity_counter(e, id, increased);
                if increased {
                    self.queue_operation_funds(operation_store::PayerAccount::Entity(e), id);
                }
            }
            SlotTarget::House(h) => {
                let (value, increased) = if self.rules.counters()[id.0 as usize].reserve.is_some() {
                    let before = prior
                        .or_else(|| self.counter_slot(target, id))
                        .expect("valid house");
                    (self.settle_account(h, id, value), value > before)
                } else {
                    (
                        value,
                        value
                            > self.houses[h.0 as usize].counters
                                [self.house_counter_index[id.0 as usize].unwrap()],
                    )
                };
                let nondefault = value != self.rules.counters()[id.0 as usize].initial;
                let house = &mut self.houses[h.0 as usize];
                let old = &mut house.counters[self.house_counter_index[id.0 as usize].unwrap()];
                self.auto_production.wake_counter(h, id, increased);
                *old = value;
                track(&mut house.changed_counters, id.0, nondefault);
                if increased {
                    self.queue_operation_funds(operation_store::PayerAccount::House(h), id);
                }
            }
            target => {
                if let SlotTarget::Ally(AllianceId(group)) = target {
                    scopes::ensure_group(&mut self.alliances, group);
                }
                let group = self.group_mut(target).expect("valid group");
                match (
                    group.counters.binary_search_by_key(&id, |entry| entry.0),
                    nondefault,
                ) {
                    (Ok(i), true) => group.counters[i].1 = value,
                    (Err(i), true) => group.counters.insert(i, (id, value)),
                    (Ok(i), false) => {
                        group.counters.remove(i);
                    }
                    (Err(_), false) => {}
                }
                self.prune_unreferenced_group(target);
            }
        }
    }
}
