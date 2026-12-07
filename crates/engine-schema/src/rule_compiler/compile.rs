// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::CellOccupancy;
use super::parse::{AttachmentOffset, Fixed, Footprint, Index, RallyOffset, Reader};
use super::schema;
use super::typed::*;
use super::{Diagnostic, Kind, Section, Symbol, error};
use crate::{Compilation, CounterDef, CounterId, Rules, Scope, Symbols, TagId, TemplateId};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

mod area;
mod locomotor;
mod route;

type Key = (String, String);

pub fn compile(
    sections: BTreeMap<Key, Section>,
    mut errors: Vec<Diagnostic>,
) -> Result<Compilation, Vec<Diagnostic>> {
    let ordered: Vec<_> = sections.values().collect();
    let mut index = Index::default();
    let mut symbols = Symbols::default();
    let mut counts = BTreeMap::new();
    for s in &ordered {
        let kind = schema::kind(&s.kind).expect("validated kind");
        let id = counts.entry(kind).or_insert(0u32);
        index
            .symbols
            .entry(kind)
            .or_default()
            .insert(s.name.clone(), *id);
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
            Kind::Ability => {
                symbols.abilities.insert(s.name.clone(), AbilityId(*id));
            }
            Kind::Entity => {
                symbols.templates.insert(s.name.clone(), TemplateId(*id));
            }
            Kind::Event => symbols.rules.push(s.location.clone()),
            _ => {}
        }
        *id += 1;
    }
    index.named_values = counts.get(&Kind::ValueExpr).copied().unwrap_or_default();
    let mut tables = TypedTables {
        tag_count: *counts.get(&Kind::Tag).unwrap_or(&0) as usize,
        ..TypedTables::default()
    };
    for s in &ordered {
        let kind = schema::kind(&s.kind).unwrap();
        let mut r = Reader::new(s, &mut index, &mut errors);
        match kind {
            Kind::ValueExpr => tables
                .value_exprs
                .push(r.required("Expr").unwrap_or_default()),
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
            Kind::Event => {
                let event = r.required("Event").unwrap_or(EventOp::Spawn);
                let conditions = r.optional("Condition").unwrap_or_default();
                let effects = r.optional("Effect").unwrap_or_default();
                let global = r.optional("Global").unwrap_or(false);
                let order = r.optional("Order");
                if order.is_some()
                    && !matches!(
                        event,
                        EventOp::PreArmorDamage | EventOp::PreTakeDamage | EventOp::PreFatalDamage
                    )
                {
                    r.report(
                        &s.fields["Order"],
                        "Order requires a synchronous damage hook",
                    );
                }
                tables.events.push(EventDef {
                    event,
                    order,
                    conditions,
                    effects,
                    templates: Vec::new(),
                    global,
                });
            }
            Kind::Entity => {
                let vision_radius: u16 = r.optional("Vision.Radius").unwrap_or(0);
                if vision_radius > 64
                    && let Some(field) = s.fields.get("Vision.Radius")
                {
                    r.report(field, "Vision.Radius must be between 0 and 64");
                }
                let container_capacity: Option<u16> = r.optional("Container.Capacity");
                if container_capacity.is_some_and(|n| !(1..=256).contains(&n))
                    && let Some(field) = s.fields.get("Container.Capacity")
                {
                    r.report(field, "Container.Capacity must be between 1 and 256");
                }
                let footprint = r
                    .optional::<Footprint>("Footprint")
                    .map_or_else(Vec::new, |p| p.0);
                let footprint_surfaces: Option<super::terrain::SurfaceMask> =
                    r.optional("Footprint.Surfaces");
                if footprint_surfaces.is_some_and(|mask| mask.0 == 0 || mask.0 & !3 != 0)
                    && let Some(field) = s.fields.get("Footprint.Surfaces")
                {
                    r.report(field, "Footprint.Surfaces requires Ground and/or Water");
                }
                let blueprint = r.optional("Blueprint");
                if blueprint == Some(true) && !s.fields.contains_key("Footprint") {
                    r.report(&s.fields["Blueprint"], "Blueprint=yes requires Footprint");
                }
                let route_cycle = route::compile(&mut r);
                let collision_height = r.optional::<Fixed>("Collider.Height").map_or(0, |v| v.0);
                if !(0..=(1024_i64 << 32)).contains(&collision_height)
                    && let Some(field) = s.fields.get("Collider.Height")
                {
                    r.report(field, "Collider.Height must be between 0 and 1024 cells");
                }
                tables.entities.push(EntityDef {
                    vision_radius,
                    threat_strength: r.optional("Threat.Strength").unwrap_or(0),
                    threat_range: r.optional("Threat.Range").unwrap_or(0),
                    threat_avoidance_coefficient: r
                        .optional("ThreatAvoidanceCoefficient")
                        .unwrap_or(0),
                    occupancy: if r.optional::<bool>("OccupiesCell").unwrap_or(true) {
                        CellOccupancy::Exclusive
                    } else {
                        CellOccupancy::NonExclusive
                    },
                    route_cycle,
                    collision_height,
                    visibility_hidden_tag: r.optional("Visibility.HiddenTag"),
                    visibility_detector_tag: r.optional("Visibility.DetectorTag"),
                    visibility_detector_area: r.optional("Visibility.DetectorArea"),
                    container_capacity,
                    attachment_offset: r
                        .optional::<AttachmentOffset>("Attachment.Offset")
                        .map(|v| v.0),
                    footprint,
                    footprint_surfaces,
                    blueprint,
                    components: r.optional("Components").unwrap_or_default(),
                    tags: r.optional("Tags").unwrap_or_default(),
                    max_hp: r.optional("Vitality.MaxHP"),
                    armor: r.optional("Vitality.Armor"),
                    locomotor: r.optional("Locomotor"),
                    sub_cell_slots: r.optional("SubCellSlots"),
                    weapon_slots: r.optional("Weapons.Slots").unwrap_or_default(),
                    events: r.optional("Events").unwrap_or_default(),
                    statuses: r.optional("Statuses").unwrap_or_default(),
                    counters: r.optional("Counters").unwrap_or_default(),
                    abilities: r.optional("Abilities").unwrap_or_default(),
                    ui_bindings: r.optional("UiBindings").unwrap_or_default(),
                    alpha: r.optional::<Fixed>("Appearance.Alpha").map(|v| v.0),
                });
            }
            Kind::Status => {
                let mut modifiers: Vec<(ModifierKind, i64)> =
                    r.optional("Modifiers").unwrap_or_default();
                modifiers.sort_unstable_by_key(|entry| entry.0);
                if modifiers.windows(2).any(|pair| pair[0].0 == pair[1].0)
                    && let Some(field) = s.fields.get("Modifiers")
                {
                    r.report(field, "duplicate modifier kind");
                }
                let period: Option<u64> = r.optional("Period");
                let pulse = r.optional("Pulse");
                if s.fields.contains_key("Period") != s.fields.contains_key("Pulse") {
                    r.errors.push(error(
                        &s.location.source,
                        &s.location.section,
                        s.location.line,
                        "Period and Pulse must be specified together",
                    ));
                }
                if period == Some(0)
                    && let Some(field) = s.fields.get("Period")
                {
                    r.report(field, "Period must be positive");
                }
                let duration = r.optional::<u64>("Duration");
                if duration == Some(0)
                    && let Some(field) = s.fields.get("Duration")
                {
                    r.report(field, "Duration must be positive");
                }
                if s.fields.contains_key("OverridePriority")
                    && !s.fields.contains_key("OverrideLocomotor")
                    && let Some(field) = s.fields.get("OverridePriority")
                {
                    r.report(field, "OverridePriority requires OverrideLocomotor");
                }
                tables.statuses.push(StatusDef {
                    override_locomotor: r.optional("OverrideLocomotor"),
                    override_priority: r.optional("OverridePriority").unwrap_or_default(),
                    modifiers,
                    duration,
                    period,
                    pulse,
                    damage_response: r.optional("DamageResponse"),
                    disable_validator: r.optional("DisableValidator"),
                    remove_validator: r.optional("RemoveValidator"),
                });
            }
            Kind::Condition => tables.conditions.push(ConditionDef {
                op: r.optional("Op"),
                all: r.optional("All").unwrap_or_default(),
                any: r.optional("Any").unwrap_or_default(),
                not: r.optional("Not"),
            }),
            Kind::Effect => {
                let op = r.optional("Op");
                let sequence = r.optional("Sequence").unwrap_or_default();
                let mut set: Vec<EffectId> = r.optional("Set").unwrap_or_default();
                set.sort_unstable();
                if let Some(field) = s.fields.get("Set")
                    && field.value.trim().is_empty()
                {
                    r.report(field, "Set must contain at least one effect");
                }
                tables.effects.push(EffectDef { op, sequence, set });
            }
            Kind::Ability => tables.abilities.push(AbilityDef {
                trigger_mode: r.optional("TriggerMode"),
                start_conditions: r.optional("StartCondition").unwrap_or_default(),
                target_filter: r.optional("TargetFilter"),
                cooldown: r.optional("Cooldown"),
                effects: r.optional("Effects").unwrap_or_default(),
                charge_time: r.optional("ChargeTime"),
                cost_mode: r.optional("CostMode"),
                cost: r.optional("Cost"),
                cast_steps: r.optional("CastSteps").unwrap_or_default(),
                queue_manager: r.optional("QueueManager"),
                produce_entity: r.optional("ProduceEntity"),
                eject_effect: r.optional("EjectEffect").unwrap_or_default(),
                data_links: r.optional("DataLink").unwrap_or_default(),
            }),
            Kind::Filter => tables.filters.push(FilterDef {
                allow_relation: r.optional("AllowRelation").unwrap_or_default(),
                require_tags: r.optional("RequireTags").unwrap_or_default(),
                forbid_tags: r.optional("ForbidTags").unwrap_or_default(),
                conditions: r.optional("Condition").unwrap_or_default(),
            }),
            Kind::SearchArea => {
                let radius = r.required::<Fixed>("Radius").map_or(0, |v| v.0);
                if let Some(field) = s.fields.get("Radius")
                    && !(0..=(64_i64 << 32)).contains(&radius)
                {
                    r.report(field, "Radius must be between 0 and 64 cells");
                }
                let max_targets = r.optional::<u16>("MaxTargets").unwrap_or(1);
                if let Some(field) = s.fields.get("MaxTargets")
                    && !(1..=256).contains(&max_targets)
                {
                    r.report(field, "MaxTargets must be between 1 and 256");
                }
                let sort_mode = r.optional("SortMode").unwrap_or_default();
                let priority_profile = area::priority(&mut r, sort_mode).map(|profile| {
                    let id = u32::try_from(tables.area_priorities.len())
                        .expect("priority profiles exceed u32");
                    tables.area_priorities.push(profile);
                    id
                });
                tables.search_areas.push(SearchAreaDef {
                    radius,
                    shape: area::shape(&mut r),
                    sort_mode,
                    max_targets,
                    layer: r.optional("Layer"),
                    surface_id: r.optional("SurfaceId"),
                    index_tag: r.optional("IndexTag"),
                    target_filter: r.optional("TargetFilter"),
                    priority_profile,
                });
            }
            Kind::WeaponSlot => {
                let area = r.optional::<SearchAreaId>("SearchArea");
                let burst = r.optional::<u16>("Burst").unwrap_or(1);
                let burst_delay = r.optional::<u32>("BurstDelay").unwrap_or(0);
                if !(1..=256).contains(&burst)
                    && let Some(field) = s.fields.get("Burst")
                {
                    r.report(field, "Burst must be between 1 and 256");
                }
                if burst > 1 && burst_delay == 0 {
                    let field = s.fields.get("BurstDelay").or_else(|| s.fields.get("Burst"));
                    if let Some(field) = field {
                        r.report(field, "Burst greater than 1 requires positive BurstDelay");
                    }
                }
                tables.weapon_slots.push(WeaponSlotDef {
                    // SearchArea sections sort before WeaponSlot sections.
                    search_area: area.map(|id| tables.search_areas[id.0 as usize]),
                    ability: r.optional("Ability"),
                    select_conditions: r.optional("SelectCondition").unwrap_or_default(),
                    target_filter: r.optional("TargetFilter"),
                    burst,
                    burst_delay,
                });
            }
            Kind::UiBinding => tables.ui_bindings.push(UiBindingDef {
                source: r.optional("Source"),
                visual_slot: r.optional("VisualSlot"),
            }),
            Kind::CastStep => {
                let input = r.optional("Input");
                let capture_area = r.optional("CaptureArea");
                let auto_search_area = r.optional("AutoSearchArea");
                let auto_search_origin = r.optional("AutoSearchOrigin");
                let target_filter = r.optional("TargetFilter");
                let effects = r.optional("Effects").unwrap_or_default();
                if !s.fields.contains_key("Input")
                    && let Some(field) = s.fields.get("AutoSearchArea")
                {
                    r.report(field, "AutoSearchArea requires Input");
                }
                if !s.fields.contains_key("AutoSearchArea")
                    && let Some(field) = s.fields.get("AutoSearchOrigin")
                {
                    r.report(field, "AutoSearchOrigin requires AutoSearchArea");
                }
                tables.cast_steps.push(CastStepDef {
                    input,
                    capture_area,
                    auto_search_area,
                    auto_search_origin,
                    target_filter,
                    effects,
                });
            }
            Kind::DataLink => tables.data_links.push(DataLinkDef {
                on_source_lost: r.required("OnSourceLost"),
                transfer_filter: r.optional("TransferFilter"),
                conditions: r.optional("Condition").unwrap_or_default(),
                apply_to_child: r.optional("ApplyToChild").unwrap_or_default(),
            }),
            Kind::QueueManager => {
                let scope = r.optional("Scope");
                if scope.is_some_and(|value| !matches!(value, Scope::Entity | Scope::House))
                    && let Some(field) = s.fields.get("Scope")
                {
                    r.report(field, "Scope must be Entity or House");
                }
                let concurrency = r.optional("Concurrency");
                if concurrency.is_some_and(|value| !(1..=256).contains(&value))
                    && let Some(field) = s.fields.get("Concurrency")
                {
                    r.report(field, "Concurrency must be between 1 and 256");
                }
                let capacity = r.optional("Capacity");
                if capacity.is_some_and(|value| !(1..=256).contains(&value))
                    && let Some(field) = s.fields.get("Capacity")
                {
                    r.report(field, "Capacity must be between 1 and 256");
                }
                let exit_offsets: Vec<(i32, i32)> = r.optional("ExitOffsets").unwrap_or_default();
                if let Some(field) = s.fields.get("ExitOffsets") {
                    if exit_offsets.len() > 256 {
                        r.report(field, "ExitOffsets must contain at most 256 offsets");
                    }
                    let mut seen = BTreeSet::new();
                    if exit_offsets.iter().any(|offset| !seen.insert(*offset)) {
                        r.report(field, "duplicate ExitOffsets entry");
                    }
                }
                tables.queue_managers.push(QueueManagerDef {
                    mode: r.optional("Mode"),
                    scope,
                    concurrency,
                    capacity,
                    exit_offsets,
                    rally_offset: r.optional::<RallyOffset>("RallyOffset").map(|v| v.0),
                });
            }
            Kind::UiButton => tables.ui_buttons.push(UiButtonDef {
                panel: r.optional("Panel"),
                sort_weight: r.optional("SortWeight"),
                visible_conditions: r.optional("VisibleCondition").unwrap_or_default(),
                enabled_conditions: r.optional("EnabledCondition").unwrap_or_default(),
            }),
            Kind::ElevationModel => {
                tables.elevation_model = super::elevation::compile(&mut r);
            }
            Kind::SurfaceSpan => tables.surface_spans.push(super::navigation::span(&mut r)),
            Kind::SurfaceLink => tables.surface_links.push(super::navigation::link(&mut r)),
            Kind::Pathfinding => {
                tables.pathfinding = super::pathfinding::compile(&mut r);
            }
            Kind::FogOfWar => tables.fog_of_war = super::fog::compile(&mut r),
            Kind::TileResource => {
                tables
                    .tile_resources
                    .push(super::tile_resource::compile(&mut r));
            }
            Kind::Locomotor => tables.locomotors.push(locomotor::compile(&mut r)),
            Kind::CellPlacement => tables
                .cell_placements
                .push(super::cell_placement::compile(&mut r)),
            Kind::CellQuery => tables.cell_queries.push(super::cell_query::compile(&mut r)),
            Kind::UiSlot => tables.ui_slots.push(UiSlotDef {
                color: r.optional("Color"),
            }),
            Kind::UiPanel => tables.ui_panels.push(UiPanelDef {}),
            Kind::Armor => tables.armors.push(ArmorDef {
                parent: r.optional("Parent"),
            }),
            Kind::TileEffect => {
                let duration = r.required::<i64>("Duration").unwrap_or(0);
                let interval = r.required::<i64>("Interval").unwrap_or(0);
                let signal = r.required("Signal").unwrap_or(EventId(0));
                for (key, value) in [("Duration", duration), ("Interval", interval)] {
                    if value <= 0
                        && let Some(field) = s.fields.get(key)
                    {
                        r.report(field, format!("{key} must be positive"));
                    }
                }
                tables.tile_effects.push(TileEffectDef {
                    duration,
                    interval,
                    signal,
                });
            }
            Kind::Warhead => {
                let cell_spread = r.optional::<Fixed>("CellSpread").map_or(0, |v| v.0);
                let percent_at_max = r
                    .optional::<Fixed>("PercentAtMax")
                    .map_or(1_i64 << 32, |v| v.0);
                if let Some(field) = s.fields.get("CellSpread")
                    && !(0..=(16_i64 << 32)).contains(&cell_spread)
                {
                    r.report(field, "CellSpread must be between 0 and 16 cells");
                }
                if let Some(field) = s.fields.get("PercentAtMax") {
                    if !(0..=(1_i64 << 32)).contains(&percent_at_max) {
                        r.report(field, "PercentAtMax must be between 0 and 1");
                    }
                    if cell_spread == 0 {
                        r.report(field, "PercentAtMax requires positive CellSpread");
                    }
                }
                let mut verses: Vec<(ArmorId, i64)> = r.optional("Verses").unwrap_or_default();
                verses.sort_unstable_by_key(|entry| entry.0);
                if verses.windows(2).any(|pair| pair[0].0 == pair[1].0)
                    && let Some(field) = s.fields.get("Verses")
                {
                    r.report(field, "duplicate armor response");
                }
                tables.warheads.push(WarheadDef {
                    verses,
                    cell_spread,
                    percent_at_max,
                    splash_shape: r.optional("SplashShape").unwrap_or_default(),
                    splash_layer: r.optional("SplashLayer").unwrap_or_default(),
                    splash_surface_id: r.optional("SplashSurfaceId").unwrap_or_default(),
                });
            }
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
            Kind::Effect => &["Op", "Sequence", "Set"],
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
            && let Ok(v) = <Fixed as super::parse::Parse>::parse(&f.value, r.index)
            && !(0..=(1i64 << 32)).contains(&v.0)
        {
            r.report(f, "Appearance.Alpha must be between 0 and 1");
        }
        r.finish();
    }
    check_entity_components(&mut tables, &ordered, &mut errors);
    for (ability, section) in tables
        .abilities
        .iter()
        .zip(ordered.iter().filter(|s| s.kind == "Ability"))
    {
        let mut has_previous_selection = false;
        for &step_id in &ability.cast_steps {
            let Some(step) = tables.cast_steps.get(step_id.0 as usize) else {
                continue;
            };
            if step.auto_search_origin == Some(AutoSearchOrigin::Previous)
                && !has_previous_selection
                && let Some(field) = section.fields.get("CastSteps")
            {
                errors.push(error(
                    &field.location.source,
                    &field.location.section,
                    field.location.line,
                    "AutoSearchOrigin=Previous requires an earlier CastStep with Input",
                ));
            }
            has_previous_selection |= step.input.is_some();
        }
        if let Some(cost) = ability.cost {
            let field = &section.fields["Cost"];
            if !matches!(
                tables.counters[cost.counter.0 as usize].scope,
                Scope::House | Scope::Entity
            ) {
                errors.push(error(
                    &field.location.source,
                    &field.location.section,
                    field.location.line,
                    "Cost counter must have House or Entity scope",
                ));
            }
            if !section.fields.contains_key("CostMode") {
                errors.push(error(
                    &field.location.source,
                    &field.location.section,
                    field.location.line,
                    "Cost requires CostMode",
                ));
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    for (entity, section) in tables
        .entities
        .iter()
        .zip(ordered.iter().filter(|s| s.kind == "Entity"))
    {
        let Some(cycle) = &entity.route_cycle else {
            continue;
        };
        let valid_counters = cycle.counters.iter().all(|id| {
            entity.counters.contains(id)
                && tables
                    .counters
                    .get(id.0 as usize)
                    .is_some_and(|c| c.scope == Scope::Entity)
        });
        let valid_source = match &cycle.source {
            RouteCycleSource::TileResources(resources) => {
                resources.iter().copied().collect::<BTreeSet<_>>().len() == resources.len()
            }
            RouteCycleSource::EntityFilter { signal, .. } => {
                entity.events.contains(signal)
                    && tables
                        .events
                        .get(signal.0 as usize)
                        .is_some_and(|event| event.event == EventOp::CustomSignal(*signal))
            }
        };
        if !valid_counters
            || !valid_source
            || cycle.signal.is_none_or(|id| !entity.events.contains(&id))
        {
            errors.push(error(&section.location.source, &section.location.section, section.location.line,
                "RouteCycle requires unique resources or a mounted source signal, mounted Entity counters and a mounted depot signal"));
        }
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
    tables.weighted_choices = std::mem::take(&mut index.inline_weighted_choices);
    super::cell_placement::check(&tables, &sections, &mut errors);
    super::cycles::check(&tables, &symbols, &sections, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }
    check_armor_depth(&tables, &ordered, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }
    tables.value_exprs.extend(index.inline_values);
    let rules = Rules(Arc::new(tables));
    Ok(Compilation { rules, symbols })
}

fn check_armor_depth(tables: &TypedTables, ordered: &[&Section], errors: &mut Vec<Diagnostic>) {
    const MAX_DEPTH: u16 = 256;
    let sections = ordered.iter().filter(|section| section.kind == "Armor");
    let mut depths = vec![None; tables.armors.len()];
    let mut path = Vec::new();
    for (start, section) in sections.enumerate() {
        let mut cursor = Some(start);
        let mut depth = 0;
        while let Some(index) = cursor {
            if let Some(known) = depths[index] {
                depth = known;
                break;
            }
            path.push(index);
            cursor = tables.armors[index].parent.map(|parent| parent.0 as usize);
        }
        while let Some(index) = path.pop() {
            depth = (depth + 1).min(MAX_DEPTH + 1);
            depths[index] = Some(depth);
        }
        if depths[start].unwrap() > MAX_DEPTH {
            errors.push(error(
                &section.location.source,
                &section.location.section,
                section.location.line,
                "armor inheritance exceeds 256 definitions",
            ));
        }
    }
}

fn check_entity_components(
    t: &mut TypedTables,
    ordered: &[&Section],
    errors: &mut Vec<Diagnostic>,
) {
    for (entity, section) in t
        .entities
        .iter_mut()
        .zip(ordered.iter().filter(|s| s.kind == "Entity"))
    {
        let required = [
            (
                "Collider.Height",
                section
                    .fields
                    .contains_key("Collider.Height")
                    .then_some(Component::Collider),
            ),
            ("Vitality.MaxHP", entity.max_hp.map(|_| Component::Vitality)),
            ("Vitality.Armor", entity.armor.map(|_| Component::Vitality)),
            (
                "Weapons.Slots",
                (!entity.weapon_slots.is_empty()).then_some(Component::Weapons),
            ),
            (
                "Counters",
                (!entity.counters.is_empty()).then_some(Component::Counters),
            ),
            (
                "Abilities",
                (!entity.abilities.is_empty()).then_some(Component::Abilities),
            ),
            (
                "UiBindings",
                (!entity.ui_bindings.is_empty()).then_some(Component::UiBindings),
            ),
            (
                "Appearance.Alpha",
                entity.alpha.map(|_| Component::Appearance),
            ),
        ];
        let explicit = section.fields.contains_key("Components");
        for (key, component) in required {
            let Some(component) = component else { continue };
            if entity.components.contains(&component) {
                continue;
            }
            if explicit {
                let field = &section.fields[key];
                errors.push(error(
                    &field.location.source,
                    &field.location.section,
                    field.location.line,
                    format!("{key} requires component {component:?} in Components"),
                ));
            } else {
                entity.components.push(component);
            }
        }
    }
}
