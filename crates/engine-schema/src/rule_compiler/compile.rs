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
mod armor;
use armor::check_armor_depth;
mod locomotor;
mod route;

mod field;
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
            externally_bindable: s.externally_bindable.unwrap_or(false),
            private_to_preset_pack: s.private_to_preset_pack,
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
                let container_capacity = r.optional::<u16>("Container.Capacity");
                let container_size_limit = r.optional::<u16>("Container.SizeLimit");
                let cargo_size = r.optional::<u16>("CargoSize").unwrap_or(1);
                for (key, size) in [
                    ("Container.Capacity", container_capacity),
                    ("Container.SizeLimit", container_size_limit),
                    ("CargoSize", Some(cargo_size)),
                ] {
                    if size.is_some_and(|n| !(1..=256).contains(&n))
                        && let Some(field) = s.fields.get(key)
                    {
                        r.report(field, format!("{key} must be between 1 and 256"));
                    }
                }
                if container_size_limit.is_some() && container_capacity.is_none() {
                    r.report(
                        &s.fields["Container.SizeLimit"],
                        "Container.SizeLimit requires Container.Capacity",
                    );
                }
                let footprint = r
                    .optional::<Footprint>("Footprint")
                    .map_or_else(Vec::new, |p| p.0);
                let mut surfaces = |key| {
                    let mask = r.optional::<super::terrain::SurfaceMask>(key);
                    if mask.is_some_and(|m| m.0 == 0 || m.0 & !3 != 0)
                        && let Some(field) = s.fields.get(key)
                    {
                        r.report(field, format!("{key} requires Ground and/or Water"));
                    }
                    mask
                };
                let footprint_surfaces = surfaces("Footprint.Surfaces");
                let footprint_adjacent = surfaces("Footprint.Adjacent");
                let exit_surfaces = surfaces("ExitSurfaces");
                let blueprint = r.optional("Blueprint").unwrap_or(false);
                if blueprint && !s.fields.contains_key("Footprint") {
                    r.report(&s.fields["Blueprint"], "Blueprint=yes requires Footprint");
                }
                let assistance = if s.fields.keys().any(|k| k.starts_with("Assist.")) {
                    let area = r.required("Assist.Area");
                    let role = r.required("Assist.SourceAbility");
                    area.zip(role).map(|(area, source_ability)| Assistance {
                        area,
                        source_ability,
                        while_charging: r.optional("Assist.WhileCharging"),
                        depth: r.optional("Assist.Depth").unwrap_or(1),
                        cooldown: r.optional("Assist.Cooldown").unwrap_or(0),
                        interval: r.optional("Assist.Interval"),
                    })
                } else {
                    None
                };
                let aim = if s.fields.keys().any(|k| k.starts_with("Aim.")) {
                    let turn_rate = r.optional::<u8>("Aim.TurnRate").unwrap_or(0);
                    Some(AimAxis {
                        turn_rate,
                        tolerance: r.optional("Aim.Tolerance").unwrap_or(0),
                        hold_frames: r.optional("Aim.HoldFrames").unwrap_or(0),
                        return_rate: r.optional("Aim.ReturnRate").unwrap_or(turn_rate),
                    })
                } else {
                    None
                };
                let provider = r.optional::<TagId>("Placement.ProviderTag");
                let range = r.optional::<u16>("Placement.Range");
                if provider.is_some() != range.is_some()
                    && let Some(f) = s
                        .fields
                        .get("Placement.Range")
                        .or_else(|| s.fields.get("Placement.ProviderTag"))
                {
                    r.report(f, "Placement requires Range and ProviderTag");
                }
                let route_cycle = route::compile(&mut r);
                let collision_height = r.optional::<Fixed>("Collider.Height").map_or(0, |v| v.0);
                if !(0..=(1024_i64 << 32)).contains(&collision_height)
                    && let Some(field) = s.fields.get("Collider.Height")
                {
                    r.report(field, "Collider.Height must be between 0 and 1024 cells");
                }
                let abilities = r
                    .optional::<Vec<AbilityId>>("Abilities")
                    .unwrap_or_default();
                let mut seen = BTreeSet::new();
                if abilities.iter().any(|ability| !seen.insert(*ability))
                    && let Some(field) = s.fields.get("Abilities")
                {
                    r.report(field, "duplicate ability mount");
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
                    cargo_size,
                    container_size_limit,
                    exit_surfaces,
                    attachment_offset: r
                        .optional::<AttachmentOffset>("Attachment.Offset")
                        .map(|v| v.0),
                    footprint,
                    footprint_surfaces,
                    footprint_adjacent,
                    blueprint,
                    aim,
                    assistance,
                    production_limit: r.optional("ProductionLimit"),
                    production_requires_placement: r
                        .optional("ProductionRequiresPlacement")
                        .unwrap_or(false),
                    placement: provider.zip(range),
                    tags: r.optional("Tags").unwrap_or_default(),
                    max_hp: r.optional("Vitality.MaxHP"),
                    armor: r.optional("Vitality.Armor"),
                    locomotor: r.optional("Locomotor"),
                    sub_cell_slots: r.optional("SubCellSlots").unwrap_or_default(),
                    events: r.optional("Events").unwrap_or_default(),
                    statuses: r.optional("Statuses").unwrap_or_default(),
                    counters: r.optional("Counters").unwrap_or_default(),
                    abilities,
                    ui_bindings: r.optional("UiBindings").unwrap_or_default(),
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
            Kind::Ability => {
                let burst = r.optional::<u16>("Burst").unwrap_or(1);
                let burst_delay = r.optional::<u32>("BurstDelay").unwrap_or(0);
                let cost = r.optional("Cost");
                let mode = r.optional("CostMode");
                if s.fields.contains_key("Cost") != s.fields.contains_key("CostMode") {
                    let field = s
                        .fields
                        .get("Cost")
                        .or_else(|| s.fields.get("CostMode"))
                        .unwrap();
                    r.report(field, "Cost requires CostMode and vice versa");
                }
                let queue_manager = r.optional("QueueManager");
                let produce_entity = r.optional("ProduceEntity");
                if produce_entity.is_none()
                    && let Some(field) = s.fields.get("ProductPlacement")
                {
                    r.report(field, "ProductPlacement requires ProduceEntity");
                }
                tables.abilities.push(AbilityDef {
                    trigger_mode: r.optional("TriggerMode"),
                    start_conditions: r.optional("StartCondition").unwrap_or_default(),
                    search_area: r.optional("SearchArea"),
                    select_conditions: r.optional("SelectCondition").unwrap_or_default(),
                    burst,
                    burst_delay,
                    target_filter: r.optional("TargetFilter"),
                    cooldown: match (r.optional("Cooldown"), r.optional("CooldownKey")) {
                        (Some(n), Some(key)) => Cooldown::Shared(n, key),
                        (Some(n), None) => Cooldown::Local(n),
                        (None, Some(_)) => {
                            r.report(&s.fields["CooldownKey"], "CooldownKey requires Cooldown");
                            Cooldown::None
                        }
                        (None, None) => Cooldown::None,
                    },
                    effects: r.optional("Effects").unwrap_or_default(),
                    charge_time: r.optional("ChargeTime"),
                    payment: cost
                        .zip(mode)
                        .map(|(cost, mode)| AbilityPayment { cost, mode }),
                    cast_steps: r.optional("CastSteps").unwrap_or_default(),
                    queue_manager,
                    produce_entity,
                    charge_modifier: r.optional("ChargeModifier").unwrap_or(
                        if queue_manager.is_some() {
                            ModifierKind::BuildSpeed
                        } else {
                            ModifierKind::RechargeSpeed
                        },
                    ),
                    product_placement: r
                        .optional("ProductPlacement")
                        .unwrap_or(ProductPlacement::Target),
                    eject_effect: r.optional("EjectEffect").unwrap_or_default(),
                    data_links: r.optional("DataLink").unwrap_or_default(),
                });
            }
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
                    sample_footprints: r.optional("SampleFootprints").unwrap_or(false),
                    index_tag: r.optional("IndexTag"),
                    target_filter: r.optional("TargetFilter"),
                    priority_profile,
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
                let approach_adjacent = r.optional("ApproachAdjacent").unwrap_or(false);
                if approach_adjacent
                    && (input != Some(CastInput::Entity) || target_filter.is_none())
                {
                    r.report(
                        &s.fields["ApproachAdjacent"],
                        "ApproachAdjacent requires entity input and TargetFilter",
                    );
                }
                tables.cast_steps.push(CastStepDef {
                    approach_adjacent,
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
                retain_queue: r.optional("RetainQueue"),
                reuse_delay: r.optional("ReuseDelay").unwrap_or(0),
                conditions: r.optional("Condition").unwrap_or_default(),
                apply_to_child: r.optional("ApplyToChild").unwrap_or_default(),
            }),
            Kind::QueueManager => {
                let scope = r.optional("Scope").unwrap_or(Scope::Entity);
                if !matches!(scope, Scope::Entity | Scope::House)
                    && let Some(field) = s.fields.get("Scope")
                {
                    r.report(field, "Scope must be Entity or House");
                }
                let concurrency = r.optional("Concurrency").unwrap_or(1);
                if !(1..=256).contains(&concurrency)
                    && let Some(field) = s.fields.get("Concurrency")
                {
                    r.report(field, "Concurrency must be between 1 and 256");
                }
                let capacity = r.optional("Capacity").unwrap_or(1);
                if !(1..=256).contains(&capacity)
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
                if concurrency > capacity
                    && let Some(f) = s.fields.get("Concurrency")
                {
                    r.report(f, "Concurrency exceeds Capacity");
                }
                let service = s
                    .fields
                    .keys()
                    .any(|key| key.starts_with("Service."))
                    .then(|| {
                        Some(ServiceDef {
                            offset: r.required::<AttachmentOffset>("Service.Offset")?.0,
                            facing: r.optional("Service.Facing"),
                            period: r.required("Service.Period")?,
                            pulse: r.required("Service.Pulse")?,
                            resource: r.required("Service.Resource")?,
                            client_tag: r.required("Service.ClientTag")?,
                        })
                    })
                    .flatten();
                let queue = QueueManagerDef {
                    service,
                    scope,
                    concurrency,
                    capacity,
                    exit_offsets,
                    rally_offset: r.optional::<RallyOffset>("RallyOffset").map(|v| v.0),
                };
                if !queue.valid_service() {
                    r.report(&s.fields["Service.Offset"],"Service requires exits, no rally offset, local XY inside the exit cell, height in [0,64] and positive period");
                }
                tables.queue_managers.push(queue);
            }
            Kind::UiButton => tables.ui_buttons.push(UiButtonDef {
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
            Kind::UiSlot => tables.ui_slots.push(UiSlotDef {}),
            Kind::Armor => tables.armors.push(ArmorDef {
                parent: r.optional("Parent"),
            }),
            Kind::CellField => tables.cell_fields.push(field::compile(&mut r)),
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
                let mut verses: Vec<(ArmorId, i64)> = r.optional("Verses").unwrap_or_default();
                verses.sort_unstable_by_key(|entry| entry.0);
                if verses.windows(2).any(|pair| pair[0].0 == pair[1].0)
                    && let Some(field) = s.fields.get("Verses")
                {
                    r.report(field, "duplicate armor response");
                }
                tables.warheads.push(WarheadDef { verses });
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
        r.finish();
    }
    for (motion, section) in tables
        .locomotors
        .iter()
        .zip(ordered.iter().filter(|s| s.kind == "Locomotor"))
    {
        if !motion.valid_launch_link(&tables.data_links) {
            let loc = &section.location;
            errors.push(error(
                &loc.source,
                &loc.section,
                loc.line,
                "invalid launch policy: LaunchLink requires Detach, RetainQueue, no MirrorBurst and 0 < LaunchDelay < Lifetime. ClimbHeight requires positive Speed, Acceleration, ClimbPitch in (0,1], InitialAim=None and no conflicting guidance",
            ));
        }
    }
    for (link, section) in tables
        .data_links
        .iter()
        .zip(ordered.iter().filter(|s| s.kind == "DataLink"))
    {
        if !link.valid_retention(&tables.queue_managers) {
            let loc = &section.location;
            errors.push(error(&loc.source, &loc.section, loc.line,
                "ReuseDelay requires RetainQueue with entity scope, no service and no transfer to unrelated sources"));
        }
    }
    for (ability, section) in tables
        .abilities
        .iter_mut()
        .zip(ordered.iter().filter(|s| s.kind == "Ability"))
    {
        if !section.fields.contains_key("ProductPlacement")
            && ability.produce_entity.is_some()
            && ability
                .queue_manager
                .and_then(|id| tables.queue_managers.get(id.0 as usize))
                .is_some_and(|q| !q.exit_offsets.is_empty())
        {
            ability.product_placement = ProductPlacement::Exit {
                delay: 0,
                transfer: false,
            };
        }
        if !ability.valid_placement(&tables.queue_managers) {
            errors.push(error(
                &section.location.source,
                &section.location.section,
                section.location.line,
                "ProductPlacement=Exit requires QueueManager.ExitOffsets. Transfer requires positive delay, one product, no targeting steps and no PayOnCast",
            ));
        }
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
        if let Some((key, message)) = ability.invalid_timing() {
            let loc = section
                .fields
                .get(key)
                .or_else(|| section.fields.get("Burst"))
                .map_or(&section.location, |f| &f.location);
            errors.push(error(&loc.source, &loc.section, loc.line, message));
        }
        if !ability.valid_retained_birth(&tables.data_links) {
            let loc = &section.location;
            errors.push(error(
                &loc.source,
                &loc.section,
                loc.line,
                "RetainQueue requires a single linked product and the matching QueueManager",
            ));
        }
        if !ability.valid_payment(&tables.counters) {
            let loc = &section.fields["Cost"].location;
            errors.push(error(
                &loc.source,
                &loc.section,
                loc.line,
                "Cost counter must have House or Entity scope and a positive amount",
            ));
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
        if let Some(message) = entity.invalid_component(
            &tables.locomotors,
            &tables.statuses,
            &tables.abilities,
            &tables.search_areas,
        ) {
            errors.push(error(
                &section.location.source,
                &section.location.section,
                section.location.line,
                message,
            ));
        }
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
    for (field, section) in tables
        .cell_fields
        .iter()
        .zip(ordered.iter().filter(|s| s.kind == "CellField"))
    {
        if !field.valid(&tables.events) {
            let l = &section.location;
            errors.push(error(
                &l.source,
                &l.section,
                l.line,
                "CellField needs positive limits and intervals, RadiusPadding in [0,1) \
                 and a subscribed OnCustomSignal matching PulseSignal",
            ));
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
