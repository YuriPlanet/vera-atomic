// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Typed-table framing and deferred typed-reference validation.
use super::*;

pub(crate) fn decode_tables(bytes: &[u8]) -> Result<TypedTables, &'static str> {
    let mut r = Decoder::new(bytes);
    if r.take(RULES_MAGIC.len())? != RULES_MAGIC {
        return Err("invalid rules signature");
    }
    let mut tables = TypedTables {
        tag_count: u32::decode(&mut r)? as usize,
        counters: Decode::decode(&mut r)?,
        entities: Decode::decode(&mut r)?,
        events: Decode::decode(&mut r)?,
        conditions: Decode::decode(&mut r)?,
        effects: Decode::decode(&mut r)?,
        abilities: Decode::decode(&mut r)?,
        filters: Decode::decode(&mut r)?,
        search_areas: Decode::decode(&mut r)?,
        area_priorities: Decode::decode(&mut r)?,
        ui_bindings: Decode::decode(&mut r)?,
        cast_steps: Decode::decode(&mut r)?,
        data_links: Decode::decode(&mut r)?,
        queue_managers: Decode::decode(&mut r)?,
        ui_buttons: Decode::decode(&mut r)?,
        locomotors: Decode::decode(&mut r)?,
        ui_slots: Decode::decode(&mut r)?,
        armors: Decode::decode(&mut r)?,
        warheads: Decode::decode(&mut r)?,
        cell_fields: Vec::new(),
        tile_effects: Decode::decode(&mut r)?,
        value_exprs: Decode::decode(&mut r)?,
        statuses: Decode::decode(&mut r)?,
        elevation_model: Decode::decode(&mut r)?,
        tile_resources: Decode::decode(&mut r)?,
        cell_placements: Decode::decode(&mut r)?,
        weighted_choices: Decode::decode(&mut r)?,
        cell_queries: Decode::decode(&mut r)?,
        pathfinding: Decode::decode(&mut r)?,
        surface_spans: Decode::decode(&mut r)?,
        surface_links: Decode::decode(&mut r)?,
        fog_of_war: Decode::decode(&mut r)?,
        diplomacy: None,
    };
    if bytes[r.offset..].starts_with(b"NAVIGATION\0") {
        r.take(11)?;
        let count = u32::decode(&mut r)? as usize;
        if count > tables.entities.len() {
            return Err("invalid threat record count");
        }
        let mut previous = None;
        for _ in 0..count {
            let index = u32::decode(&mut r)? as usize;
            if previous.is_some_and(|old| old >= index) {
                return Err("unordered threat records");
            }
            let entity = tables
                .entities
                .get_mut(index)
                .ok_or("invalid threat entity")?;
            entity.threat_strength = Decode::decode(&mut r)?;
            entity.threat_range = Decode::decode(&mut r)?;
            entity.threat_avoidance_coefficient = Decode::decode(&mut r)?;
            previous = Some(index);
        }
        tables.pathfinding.passage_rules = Decode::decode(&mut r)?;
        tables.pathfinding.following_trail_multiplier = Decode::decode(&mut r)?;
        tables.pathfinding.outside_playable_tag = Decode::decode(&mut r)?;
        tables.pathfinding.corridor_retry = Decode::decode(&mut r)?;
    }
    if bytes[r.offset..].starts_with(b"FIELDS\0") {
        r.take(7)?;
        tables.cell_fields = Decode::decode(&mut r)?;
        if tables.cell_fields.is_empty() {
            return Err("empty fields extension");
        }
    }
    if bytes[r.offset..].starts_with(b"DIPLOMACY\0") {
        r.take(b"DIPLOMACY\0".len())?;
        let policy = crate::DiplomacyDef {
            auto_target_lease_delay: u32::decode(&mut r)?,
            initial_scan_spread: u8::decode(&mut r)?,
            change_condition: Decode::decode(&mut r)?,
            minimum_alliances: u8::decode(&mut r)?,
            auto_target_exempt_tag: Decode::decode(&mut r)?,
        };
        if !(1..=32).contains(&policy.minimum_alliances) {
            return Err("invalid minimum alliances");
        }
        tables.diplomacy = Some(policy);
    }
    if r.offset != bytes.len() {
        return Err("trailing rules bytes");
    }
    for &(kind, id) in &r.references {
        let bound = match kind {
            "tag" => tables.tag_count,
            "counter" => tables.counters.len(),
            "entity" => tables.entities.len(),
            "event" => tables.events.len(),
            "status" => tables.statuses.len(),
            "condition" => tables.conditions.len(),
            "effect" => tables.effects.len(),
            "ability" => tables.abilities.len(),
            "filter" => tables.filters.len(),
            "search area" => tables.search_areas.len(),
            "ui binding" => tables.ui_bindings.len(),
            "cast step" => tables.cast_steps.len(),
            "data link" => tables.data_links.len(),
            "queue manager" => tables.queue_managers.len(),
            "ui button" => tables.ui_buttons.len(),
            "locomotor" => tables.locomotors.len(),
            "ui slot" => tables.ui_slots.len(),
            "armor" => tables.armors.len(),
            "cell field" => tables.cell_fields.len(),
            "tile effect" => tables.tile_effects.len(),
            "warhead" => tables.warheads.len(),
            "value expression" => tables.value_exprs.len(),
            "tile resource" => tables.tile_resources.len(),
            "cell placement" => tables.cell_placements.len(),
            "weighted choice" => tables.weighted_choices.len(),
            "cell query" => tables.cell_queries.len(),
            "surface span" => tables.surface_spans.len(),
            _ => return Err("unknown reference kind"),
        };
        if id as usize >= bound {
            return Err("rule reference out of range");
        }
    }
    if tables.tag_count > 1_000_000 {
        return Err("tag count limit");
    }
    if tables.search_areas.iter().any(|a| {
        a.priority_profile
            .is_some_and(|id| id as usize >= tables.area_priorities.len())
    }) {
        return Err("area priority out of range");
    }
    if tables
        .counters
        .iter()
        .any(|c| c.min > c.max || c.initial < c.min || c.initial > c.max)
    {
        return Err("invalid counter bounds");
    }
    if tables.pathfinding.invalid_runtime_field().is_some() {
        return Err("invalid pathfinding");
    }
    if !super::super::cycles::acyclic(&tables) {
        return Err("eager composition cycle");
    }
    super::validate::validate(&tables)?;
    if super::super::encode::encode(&tables) != bytes {
        return Err("noncanonical rules encoding");
    }
    Ok(tables)
}
