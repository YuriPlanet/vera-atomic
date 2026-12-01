use super::parse::{Fixed, Index, Reader};
use super::schema;
use super::typed::*;
use super::{Diagnostic, Kind, Section, Symbol, error};
use crate::{Compilation, CounterDef, CounterId, Rules, Scope, Symbols, TagId, TemplateId};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
type Key = (String, String);

pub fn compile(
    sections: BTreeMap<Key, Section>,
    order: BTreeMap<Key, usize>,
    legacy: bool,
    mut errors: Vec<Diagnostic>,
) -> Result<Compilation, Vec<Diagnostic>> {
    let mut ordered: Vec<_> = sections.values().collect();
    if legacy {
        ordered.sort_by_key(|s| {
            order
                .get(&(s.kind.clone(), s.name.clone()))
                .copied()
                .unwrap_or(usize::MAX)
        });
    }
    let mut index = Index::new();
    let mut symbols = Symbols::default();
    let mut counts = BTreeMap::new();
    for s in &ordered {
        let kind = schema::kind(&s.kind).expect("validated kind");
        let bucket = if kind == Kind::Rule {
            Kind::Event
        } else {
            kind
        };
        let id = counts.entry(bucket).or_insert(0u32);
        index.insert((kind, s.name.clone()), *id);
        symbols.entries.push(Symbol {
            kind,
            id: *id,
            name: s.name.clone(),
            location: s.location.clone(),
        });
        match kind {
            Kind::Tag => {
                symbols.tags.insert(s.name.clone(), TagId(*id));
            }
            Kind::Counter => {
                symbols.counters.insert(s.name.clone(), CounterId(*id));
            }
            Kind::Entity => {
                symbols.templates.insert(s.name.clone(), TemplateId(*id));
            }
            Kind::Event | Kind::Rule => symbols.rules.push(s.location.clone()),
            _ => {}
        }
        *id += 1;
    }
    let mut tables = TypedTables {
        tag_count: *counts.get(&Kind::Tag).unwrap_or(&0) as usize,
        ..TypedTables::default()
    };
    for s in &ordered {
        let kind = schema::kind(&s.kind).unwrap();
        let mut r = Reader::new(s, &index, &mut errors);
        match kind {
            Kind::Tag => {}
            Kind::Counter => {
                let scope = r.required("Scope").unwrap_or(Scope::Entity);
                let min = r.required("Min").unwrap_or(0i64);
                let max = r.required("Max").unwrap_or(0i64);
                let initial = r.required("Initial").unwrap_or(0i64);
                if min > max || initial < min || initial > max {
                    r.errors.push(error(
                        &s.location.source,
                        &s.location.section,
                        s.location.line,
                        "invalid counter range or initial value",
                    ));
                }
                tables.counters.push(CounterDef {
                    scope,
                    min,
                    max,
                    initial,
                });
            }
            Kind::Event | Kind::Rule => {
                let event = r.required("Event").unwrap_or(EventOp::Spawn);
                let conditions = if kind == Kind::Rule {
                    r.required("Conditions")
                } else {
                    r.optional("Condition")
                }
                .unwrap_or_default();
                let effects = if kind == Kind::Rule {
                    r.required("Effects")
                } else {
                    r.optional("Effect")
                }
                .unwrap_or_default();
                tables.events.push(EventDef {
                    event,
                    conditions,
                    effects,
                    templates: Vec::new(),
                    global: kind == Kind::Rule,
                });
            }
            Kind::Entity => tables.entities.push(EntityDef {
                components: r.optional("Components").unwrap_or_default(),
                tags: r.optional("Tags").unwrap_or_default(),
                max_hp: r.optional("Vitality.MaxHP"),
                locomotor: r.optional("Locomotor"),
                weapon_slots: r.optional("Weapons.Slots").unwrap_or_default(),
                events: r.optional("Events").unwrap_or_default(),
                counters: r.optional("Counters").unwrap_or_default(),
                abilities: r.optional("Abilities").unwrap_or_default(),
                ui_bindings: r.optional("UiBindings").unwrap_or_default(),
                alpha: r.optional::<Fixed>("Appearance.Alpha").map(|v| v.0),
                collider_enabled: r.optional("Collider.Enabled"),
            }),
            Kind::Condition => tables.conditions.push(ConditionDef {
                op: r.optional("Op"),
                all: r.optional("All").unwrap_or_default(),
                any: r.optional("Any").unwrap_or_default(),
                not: r.optional("Not"),
            }),
            Kind::Effect => tables.effects.push(EffectDef {
                op: r.optional("Op"),
                sequence: r.optional("Sequence").unwrap_or_default(),
            }),
            Kind::Ability => tables.abilities.push(AbilityDef {
                trigger_mode: r.optional("TriggerMode"),
                target_filter: r.optional("TargetFilter"),
                cooldown: r.optional("Cooldown"),
                effects: r.optional("Effects").unwrap_or_default(),
                auto_charge: r.optional("AutoCharge"),
                charge_time: r.optional("ChargeTime"),
                cost_mode: r.optional("CostMode"),
                cast_steps: r.optional("CastSteps").unwrap_or_default(),
                cancel_on_right_click: r.optional("CancelOnRightClick"),
                step_connect: r.optional("StepConnect"),
                on_cancel_effect: r.optional("OnCancelEffect").unwrap_or_default(),
                queue_manager: r.optional("QueueManager"),
                produce_entity: r.optional("ProduceEntity"),
                eject_effect: r.optional("EjectEffect").unwrap_or_default(),
                data_link: r.optional("DataLink"),
            }),
            Kind::Filter => tables.filters.push(FilterDef {
                allow_relation: r.optional("AllowRelation").unwrap_or_default(),
                require_tags: r.optional("RequireTags").unwrap_or_default(),
                forbid_tags: r.optional("ForbidTags").unwrap_or_default(),
                conditions: r.optional("Condition").unwrap_or_default(),
            }),
            Kind::WeaponSlot => tables.weapon_slots.push(WeaponSlotDef {
                ability: r.optional("Ability"),
                select_conditions: r.optional("SelectCondition").unwrap_or_default(),
                target_filter: r.optional("TargetFilter"),
            }),
            Kind::UiBinding => tables.ui_bindings.push(UiBindingDef {
                source: r.optional("Source"),
                visual_slot: r.optional("VisualSlot"),
            }),
            Kind::CastStep => tables.cast_steps.push(CastStepDef {
                target_filter: r.optional("TargetFilter"),
                range: r.optional("Range"),
                inhibitor_filter: r.optional("InhibitorFilter"),
                guide_filter: r.optional("GuideFilter"),
                effects: r.optional("Effects").unwrap_or_default(),
            }),
            Kind::DataLink => tables.data_links.push(DataLinkDef {
                on_source_lost: r.required("OnSourceLost"),
                conditions: r.optional("Condition").unwrap_or_default(),
                apply_to_child: r.optional("ApplyToChild").unwrap_or_default(),
            }),
            Kind::QueueManager => tables.queue_managers.push(QueueManagerDef {
                mode: r.optional("Mode"),
            }),
            Kind::UiButton => tables.ui_buttons.push(UiButtonDef {
                panel: r.optional("Panel"),
                sort_weight: r.optional("SortWeight"),
                visible_conditions: r.optional("VisibleCondition").unwrap_or_default(),
                enabled_conditions: r.optional("EnabledCondition").unwrap_or_default(),
                on_click_effects: r.optional("OnClickEffect").unwrap_or_default(),
            }),
            Kind::Locomotor => tables.locomotors.push(LocomotorDef {
                mode: r.optional("Mode"),
            }),
            Kind::UiSlot => tables.ui_slots.push(UiSlotDef {
                color: r.optional("Color"),
            }),
            Kind::UiPanel => tables.ui_panels.push(UiPanelDef {}),
        }
        if kind == Kind::Entity && legacy && !s.fields.contains_key("Tags") {
            r.errors.push(error(
                &s.location.source,
                &s.location.section,
                s.location.line,
                "missing key Tags",
            ));
        }
        if kind == Kind::Entity {
            let tags = &tables.entities.last().expect("entity just compiled").tags;
            let mut seen = BTreeSet::new();
            if tags.iter().any(|tag| !seen.insert(*tag))
                && let Some(f) = s.fields.get("Tags")
            {
                r.report(f, "duplicate tag");
            }
        }
        let choices: &[&str] = match kind {
            Kind::Condition => &["Op", "All", "Any", "Not"],
            Kind::Effect => &["Op", "Sequence"],
            _ => &[],
        };
        if !choices.is_empty()
            && choices
                .iter()
                .filter(|k| s.fields.contains_key(**k))
                .count()
                != 1
        {
            r.errors.push(error(
                &s.location.source,
                &s.location.section,
                s.location.line,
                format!("expected exactly one of {}", choices.join(", ")),
            ));
        }
        for key in match kind {
            Kind::Entity => &["Vitality.MaxHP"][..],
            Kind::Ability => &["Cooldown", "ChargeTime"][..],
            Kind::CastStep => &["Range"][..],
            _ => &[],
        } {
            if let Some(f) = s.fields.get(*key)
                && f.value.parse::<i64>().is_ok_and(|n| n < 0)
            {
                r.report(f, format!("{key} cannot be negative"));
            }
        }
        if kind == Kind::Entity
            && let Some(f) = s.fields.get("Appearance.Alpha")
            && let Ok(v) = <Fixed as super::parse::Parse>::parse(&f.value, &index)
            && !(0..=(1i64 << 32)).contains(&v.0)
        {
            r.report(f, "Appearance.Alpha must be between 0 and 1");
        }
        r.finish();
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    for (template, entity) in tables.entities.iter().enumerate() {
        for event in &entity.events {
            tables.events[event.0 as usize]
                .templates
                .push(TemplateId(template as u32));
        }
    }
    check_cycles(&tables, &symbols, &sections, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }
    compute_unsupported(&mut tables);
    let rules = Rules(Arc::new(tables));
    Ok(Compilation { rules, symbols })
}

fn check_cycles(
    t: &TypedTables,
    symbols: &Symbols,
    sections: &BTreeMap<Key, Section>,
    errors: &mut Vec<Diagnostic>,
) {
    let mut edges: BTreeMap<(Kind, u32), Vec<(Kind, u32)>> = BTreeMap::new();
    for (id, c) in t.conditions.iter().enumerate() {
        let mut targets: Vec<_> = c.all.iter().chain(&c.any).copied().collect();
        targets.extend(c.not);
        if let Some(ConditionOp::Ref(x)) = c.op {
            targets.push(x);
        }
        edges.insert(
            (Kind::Condition, id as u32),
            targets
                .into_iter()
                .map(|x| (Kind::Condition, x.0))
                .collect(),
        );
    }
    for (id, e) in t.effects.iter().enumerate() {
        let mut targets = e.sequence.clone();
        if let Some(EffectOp::Ref(x)) = e.op {
            targets.push(x);
        }
        edges.insert(
            (Kind::Effect, id as u32),
            targets.into_iter().map(|x| (Kind::Effect, x.0)).collect(),
        );
    }
    let by_id: BTreeMap<_, _> = symbols
        .entries
        .iter()
        .map(|s| ((s.kind, s.id), s))
        .collect();
    let mut state = BTreeMap::new();
    for &root in edges.keys() {
        if state.get(&root) == Some(&2) {
            continue;
        }
        state.insert(root, 1);
        let mut stack = vec![(root, 0usize)];
        while let Some((node, next)) = stack.last_mut() {
            if *next == edges[node].len() {
                state.insert(*node, 2);
                stack.pop();
                continue;
            }
            let target = edges[node][*next];
            *next += 1;
            match state.get(&target) {
                Some(1) => {
                    let symbol = by_id[node];
                    let section = &sections[&(format!("{:?}", symbol.kind), symbol.name.clone())];
                    let field = section
                        .fields
                        .values()
                        .find(|f| {
                            super::parse::list(&f.value)
                                .is_ok_and(|items| items.contains(&by_id[&target].name.as_str()))
                        })
                        .map(|f| &f.location)
                        .unwrap_or(&section.location);
                    let start = stack.iter().position(|(n, _)| *n == target).unwrap_or(0);
                    let mut path: Vec<_> = stack[start..]
                        .iter()
                        .map(|(n, _)| by_id[n].location.section.as_str())
                        .collect();
                    path.push(by_id[&target].location.section.as_str());
                    errors.push(error(
                        &field.source,
                        &field.section,
                        field.line,
                        format!("eager composition cycle: {}", path.join(" -> ")),
                    ));
                    return;
                }
                Some(2) => {}
                _ => {
                    state.insert(target, 1);
                    stack.push((target, 0));
                }
            }
        }
    }
}
fn compute_unsupported(t: &mut TypedTables) {
    for (id, c) in t.counters.iter().enumerate() {
        if !matches!(c.scope, Scope::Entity | Scope::House) {
            t.unsupported_operations
                .push(RuntimeUnsupported::Counter(CounterId(id as u32)));
        }
    }
    for (id, e) in t.entities.iter().enumerate() {
        if e.components.iter().any(|c| {
            !matches!(
                c,
                Component::Transform | Component::Counters | Component::EcaHost
            )
        }) || !e.counters.is_empty()
            || e.max_hp.is_some()
            || e.locomotor.is_some()
            || !e.weapon_slots.is_empty()
            || !e.abilities.is_empty()
            || !e.ui_bindings.is_empty()
            || e.alpha.is_some()
            || e.collider_enabled.is_some()
        {
            t.unsupported_operations
                .push(RuntimeUnsupported::Entity(TemplateId(id as u32)));
        }
    }
    let actor_ok =
        |actor: ActorSelector| matches!(actor, ActorSelector::Self_ | ActorSelector::OwnerHouse);
    let scope_ok = |actor: ActorSelector, c: CounterId| {
        t.counters.get(c.0 as usize).is_some_and(|c| {
            matches!(
                (actor, c.scope),
                (ActorSelector::Self_, Scope::Entity) | (ActorSelector::OwnerHouse, Scope::House)
            )
        })
    };
    for (id, e) in t.events.iter().enumerate() {
        if !e.global && e.templates.is_empty() {
            continue;
        }
        let event_ok = matches!(e.event, EventOp::Spawn | EventOp::CounterChanged(_));
        let cond_ok = e.conditions.iter().all(|c| match *c {
            ConditionOp::Always | ConditionOp::CounterAtLeast { .. } => true,
            ConditionOp::HasTag { scope, .. } => matches!(scope, Scope::Entity | Scope::House),
            ConditionOp::HasActorTag(a, _) => actor_ok(a),
            ConditionOp::CounterGte(a, c, _) => scope_ok(a, c),
            _ => false,
        });
        let effects_ok = e.effects.iter().all(|e| match *e {
            EffectOp::AddCounter { .. } => true,
            EffectOp::SetTag { scope, .. } => matches!(scope, Scope::Entity | Scope::House),
            EffectOp::AddTag(a, _) => actor_ok(a),
            EffectOp::AddActorCounter(a, c, _) => scope_ok(a, c),
            _ => false,
        });
        if !(event_ok && cond_ok && effects_ok) {
            t.unsupported_operations
                .push(RuntimeUnsupported::Event(EventId(id as u32)));
        }
    }
}
