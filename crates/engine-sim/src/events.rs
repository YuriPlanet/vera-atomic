use super::*;

// Canonical commit order uses the target and operation ID, never the event name.
#[derive(Clone, Copy)]
pub(super) struct PendingWrite {
    target: SlotTarget,
    id: u32,
    kind: u8,
    value: i128,
    rule: EventId,
}

impl Sim {
    fn target(&self, event: Event, scope: Scope) -> Option<SlotTarget> {
        match scope {
            Scope::Entity => event
                .entity
                .filter(|e| self.is_alive_slot(*e))
                .map(SlotTarget::Entity),
            Scope::House => event.house.map(SlotTarget::House),
            Scope::Ally => event
                .house
                .and_then(|house| {
                    self.house_setup
                        .get(house.0 as usize)
                        .map(|h| AllianceId(h.alliance))
                })
                .or(event.alliance)
                .map(SlotTarget::Ally),
            Scope::Global => Some(SlotTarget::Global),
        }
    }
    fn actor_target(&self, event: Event, actor: ActorSelector) -> Option<SlotTarget> {
        match actor {
            ActorSelector::Self_ => self.target(event, Scope::Entity),
            ActorSelector::OwnerHouse => self.target(event, Scope::House),
            ActorSelector::OwnerAlliance => self.target(event, Scope::Ally),
            ActorSelector::OwnerSide => event
                .house
                .and_then(|house| self.house_setup.get(house.0 as usize))
                .map(|h| SlotTarget::Side(SideId(h.side))),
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
                .is_some_and(|target| self.has_tag_slot(target, tag) == present),
            Condition::CompareCounter {
                actor,
                counter,
                comparison,
                value,
            } => self
                .actor_target(event, actor)
                .and_then(|target| self.counter_slot(target, counter))
                .is_some_and(|actual| match comparison {
                    CounterComparison::Greater => actual > value,
                    CounterComparison::GreaterOrEqual => actual >= value,
                    CounterComparison::Less => actual < value,
                }),
            Condition::Always => true,
            _ => false,
        }
    }
    pub(super) fn drain(&mut self, root: Event, frame_derived: &mut usize, frame_fused: &mut bool) {
        if root
            .entity
            .is_some_and(|entity| !self.is_alive_slot(entity))
        {
            return;
        }
        let mut queue = std::mem::take(&mut self.chain);
        let mut writes = std::mem::take(&mut self.event_writes);
        queue.clear();
        queue.push(root);
        let mut cursor = 0;
        let mut derived = 0usize;
        'chain: while cursor < queue.len() {
            let event = queue[cursor];
            cursor += 1;
            writes.clear();
            let global = match event.counter {
                None => &self.spawn_rules,
                Some(id) => &self.counter_rules[id.0 as usize],
            };
            let template = event.entity.and_then(|entity| {
                let buckets =
                    &self.template_rules[self.entities.templates[entity.slot as usize].0 as usize];
                buckets
                    .binary_search_by_key(&event.counter.map(|id| id.0), |(event, _)| *event)
                    .ok()
                    .map(|position| &buckets[position].1)
            });
            // Evaluate all conditions and resolve selectors before committing writes.
            for &index in global.iter().chain(template.into_iter().flatten()) {
                let rule = &self.rules.rules()[index];
                if !rule.conditions.iter().all(|c| self.matches(event, c)) {
                    continue;
                }
                for effect in &rule.effects {
                    let (actor, id, kind, value) = match *effect {
                        Effect::SetTag {
                            actor,
                            tag,
                            present,
                        } => (actor, tag.0, 0, i128::from(present)),
                        Effect::AddCounter {
                            actor,
                            counter,
                            delta,
                        } => (actor, counter.0, 1, i128::from(delta)),
                        _ => unreachable!("unsupported attached effect rejected by try_new"),
                    };
                    if let Some(target) = self.actor_target(event, actor) {
                        writes.push(PendingWrite {
                            target,
                            id,
                            kind,
                            value,
                            rule: EventId(index as u32),
                        });
                    }
                }
            }
            writes.sort_unstable_by_key(|w| (w.target, w.kind, w.id));
            let mut i = 0;
            while i < writes.len() {
                let first = writes[i];
                let mut value = first.value;
                let mut rule = first.rule;
                i += 1;
                while i < writes.len()
                    && (writes[i].target, writes[i].kind, writes[i].id)
                        == (first.target, first.kind, first.id)
                {
                    if first.kind == 0 {
                        value = value.min(writes[i].value); // clear wins
                    } else {
                        value += writes[i].value;
                    }
                    if writes[i].rule.0 < rule.0 {
                        rule = writes[i].rule;
                    }
                    i += 1;
                }
                if first.kind == 0 {
                    let tag = TagId(first.id);
                    let present = value != 0;
                    match first.target {
                        SlotTarget::Entity(e) => self.set_entity_tag(e.slot, tag, present),
                        SlotTarget::House(h) => {
                            let house = &mut self.houses[h.0 as usize];
                            house
                                .tags
                                .set(self.house_tag_index[tag.0 as usize].unwrap(), present);
                            track(&mut house.components.tags, tag.0, present);
                        }
                        target => self.set_group_tag(target, tag, present),
                    }
                } else {
                    let counter = CounterId(first.id);
                    let old = self
                        .counter_slot(first.target, counter)
                        .expect("valid counter target");
                    let def = &self.rules.counters()[counter.0 as usize];
                    let value = (i128::from(old) + value)
                        .clamp(i128::from(def.min), i128::from(def.max))
                        as i64;
                    if value == old {
                        continue;
                    }
                    let kind = if event.depth >= MAX_EVENT_DEPTH {
                        Some(DiagnosticKind::DepthLimit)
                    } else if derived >= MAX_DERIVED_EVENTS {
                        Some(DiagnosticKind::EventLimit)
                    } else if *frame_derived >= MAX_FRAME_DERIVED_EVENTS {
                        *frame_fused = true;
                        Some(DiagnosticKind::FrameEventLimit)
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        self.diagnostics.push(Diagnostic {
                            frame: self.frame,
                            rule,
                            kind,
                        });
                        break 'chain;
                    }
                    self.set_counter(first.target, counter, value);
                    derived += 1;
                    *frame_derived += 1;
                    queue.push(Event {
                        counter: Some(counter),
                        depth: event.depth + 1,
                        ..event
                    });
                }
            }
        }
        queue.clear();
        writes.clear();
        self.chain = queue;
        self.event_writes = writes;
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
                    || rules.locomotors.get(id.0 as usize).is_none_or(|locomotor| {
                        locomotor.mode != Some(engine_schema::LocomotorMode::GroundTrack)
                            || !valid_speed(locomotor.speed)
                    })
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

fn valid_speed(speed: Option<i64>) -> bool {
    speed.is_some_and(|value| (1..=(1i64 << 32)).contains(&value))
}

#[cfg(test)]
mod tests {
    use super::valid_speed;

    #[test]
    fn validates_stored_speed_boundaries() {
        for value in [
            None,
            Some(0),
            Some(-1),
            Some(i64::MIN),
            Some((1i64 << 32) + 1),
        ] {
            assert!(!valid_speed(value));
        }
        assert!(valid_speed(Some(1)));
        assert!(valid_speed(Some(1i64 << 32)));
    }
}
