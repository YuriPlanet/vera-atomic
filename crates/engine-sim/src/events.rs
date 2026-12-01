use super::*;

impl Sim {
    fn target(&self, event: Event, scope: Scope) -> Option<ScopeTarget> {
        match scope {
            Scope::Entity => event
                .entity
                .filter(|e| self.is_alive(*e))
                .map(ScopeTarget::Entity),
            Scope::House => event.house.map(ScopeTarget::House),
            Scope::Ally => event
                .house
                .and_then(|house| {
                    self.house_setup
                        .get(house.0 as usize)
                        .map(|h| AllianceId(h.alliance))
                })
                .or(event.alliance)
                .map(ScopeTarget::Ally),
            Scope::Global => Some(ScopeTarget::Global),
        }
    }
    fn actor_target(&self, event: Event, actor: ActorSelector) -> Option<ScopeTarget> {
        match actor {
            ActorSelector::Self_ => self.target(event, Scope::Entity),
            ActorSelector::OwnerHouse => self.target(event, Scope::House),
            ActorSelector::OwnerAlliance => self.target(event, Scope::Ally),
            ActorSelector::OwnerSide => event
                .house
                .and_then(|house| self.house_setup.get(house.0 as usize))
                .map(|h| ScopeTarget::Side(SideId(h.side))),
            ActorSelector::Global => self.target(event, Scope::Global),
            _ => None,
        }
    }
    fn matches(&self, event: Event, condition: &Condition) -> bool {
        match *condition {
            Condition::HasTag {
                actor,
                tag,
                present,
            } => self
                .actor_target(event, actor)
                .is_some_and(|target| self.has_tag(target, tag) == present),
            Condition::CompareCounter {
                actor,
                counter,
                comparison,
                value,
            } => self
                .actor_target(event, actor)
                .and_then(|target| self.counter(target, counter))
                .is_some_and(|actual| match comparison {
                    CounterComparison::Greater => actual > value,
                    CounterComparison::GreaterOrEqual => actual >= value,
                    CounterComparison::Less => actual < value,
                }),
            Condition::Always => true,
            _ => false,
        }
    }
    pub(super) fn drain(&mut self, root: Event) {
        if root.entity.is_some_and(|entity| !self.is_alive(entity)) {
            return;
        }
        if match root.counter {
            None => self.spawn_rules.is_empty(),
            Some(id) => self.counter_rules[id.0 as usize].is_empty(),
        } {
            return;
        }
        let mut queue = std::mem::take(&mut self.chain);
        queue.clear();
        queue.push(root);
        let mut cursor = 0;
        let mut derived = 0usize;
        'chain: while cursor < queue.len() {
            let event = queue[cursor];
            cursor += 1;
            let count = match event.counter {
                None => self.spawn_rules.len(),
                Some(id) => self.counter_rules[id.0 as usize].len(),
            };
            for bucket_index in 0..count {
                let index = match event.counter {
                    None => self.spawn_rules[bucket_index],
                    Some(id) => self.counter_rules[id.0 as usize][bucket_index],
                };
                let rule = &self.rules.rules()[index];
                if (!rule.global
                    && event.entity.is_none_or(|entity| {
                        !rule
                            .templates
                            .contains(&self.templates[entity.slot as usize])
                    }))
                    || !rule.conditions.iter().all(|c| self.matches(event, c))
                {
                    continue;
                }
                let effect_count = rule.effects.len();
                let rule_id = EventId(index as u32);
                for effect_index in 0..effect_count {
                    let effect = self.rules.rules()[index].effects[effect_index];
                    match effect {
                        Effect::SetTag {
                            actor,
                            tag,
                            present,
                        } => {
                            if let Some(target) = self.actor_target(event, actor) {
                                match target {
                                    ScopeTarget::Entity(e) => {
                                        self.set_entity_tag(e.slot, tag, present);
                                    }
                                    ScopeTarget::House(h) => {
                                        let house = &mut self.houses[h.0 as usize];
                                        house.tags.set(
                                            self.house_tag_index[tag.0 as usize].unwrap(),
                                            present,
                                        );
                                        track(&mut house.components.tags, tag.0, present);
                                    }
                                    target => self.set_group_tag(target, tag, present),
                                }
                            }
                        }
                        Effect::AddCounter {
                            actor,
                            counter,
                            delta,
                        } => {
                            if let Some(target) = self.actor_target(event, actor)
                                && let Some(value) = self.counter_candidate(target, counter, delta)
                            {
                                let kind = if event.depth >= MAX_EVENT_DEPTH {
                                    Some(DiagnosticKind::DepthLimit)
                                } else if derived >= MAX_DERIVED_EVENTS {
                                    Some(DiagnosticKind::EventLimit)
                                } else {
                                    None
                                };
                                if let Some(kind) = kind {
                                    self.diagnostics.push(Diagnostic {
                                        frame: self.frame,
                                        rule: rule_id,
                                        kind,
                                    });
                                    break 'chain;
                                }
                                self.set_counter(target, counter, value);
                                derived += 1;
                                queue.push(Event {
                                    counter: Some(counter),
                                    depth: event.depth + 1,
                                    ..event
                                });
                            }
                        }
                        _ => unreachable!("unsupported attached effect rejected by try_new"),
                    }
                }
            }
        }
        queue.clear();
        self.chain = queue;
    }
}

/// Capability checks belong to the executor, not the static compiler.
pub(super) fn compute_unsupported(rules: &Rules, has_map: bool) -> Vec<RuntimeUnsupported> {
    let mut unsupported = Vec::new();
    for (id, e) in rules.templates().iter().enumerate() {
        if e.components.iter().any(|c| {
            !matches!(
                c,
                Component::Transform | Component::Counters | Component::EcaHost
            ) && !(has_map && matches!(c, Component::LocomotorTrack | Component::CommandQueue))
        }) || !e.counters.is_empty()
            || e.max_hp.is_some()
            || (e.components.contains(&Component::LocomotorTrack) && e.locomotor.is_none())
            || e.locomotor.is_some_and(|id| {
                !has_map
                    || rules.locomotors[id.0 as usize].mode
                        != Some(engine_schema::LocomotorMode::GroundTrack)
            })
            || !e.weapon_slots.is_empty()
            || !e.abilities.is_empty()
            || !e.ui_bindings.is_empty()
            || e.alpha.is_some()
            || e.collider_enabled.is_some()
        {
            unsupported.push(RuntimeUnsupported::Entity(TemplateId(id as u32)));
        }
    }
    let actor_ok = |actor| {
        matches!(
            actor,
            ActorSelector::Self_
                | ActorSelector::OwnerHouse
                | ActorSelector::OwnerAlliance
                | ActorSelector::OwnerSide
                | ActorSelector::Global
        )
    };
    let scope_ok = |actor, counter: CounterId| {
        rules.counters().get(counter.0 as usize).is_some_and(|c| {
            matches!(
                (actor, c.scope),
                (ActorSelector::Self_, Scope::Entity)
                    | (ActorSelector::OwnerHouse, Scope::House)
                    | (ActorSelector::OwnerAlliance, Scope::Ally)
                    | (ActorSelector::Global, Scope::Global)
            )
        })
    };
    for (id, e) in rules.rules().iter().enumerate() {
        if !e.global && e.templates.is_empty() {
            continue;
        }
        let event_ok = matches!(e.event, EventKind::Spawn | EventKind::CounterChanged(_));
        let conditions_ok = e.conditions.iter().all(|c| match *c {
            Condition::Always => true,
            Condition::HasTag { actor, .. } => actor_ok(actor),
            Condition::CompareCounter { actor, counter, .. } => scope_ok(actor, counter),
            _ => false,
        });
        let effects_ok = e.effects.iter().all(|effect| match *effect {
            Effect::SetTag { actor, .. } => actor_ok(actor),
            Effect::AddCounter { actor, counter, .. } => scope_ok(actor, counter),
            _ => false,
        });
        if !(event_ok && conditions_ok && effects_ok) {
            unsupported.push(RuntimeUnsupported::Event(EventId(id as u32)));
        }
    }
    unsupported
}
