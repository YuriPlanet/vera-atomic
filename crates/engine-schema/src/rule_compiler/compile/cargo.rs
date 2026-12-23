// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::super::parse::Parse as _;
use super::Reader;
use crate::TagId;

pub(super) struct CargoSpec {
    pub capacity: Option<u16>,
    pub size_limit: Option<u16>,
    pub cargo_size: u16,
    pub fire: Option<super::FirePorts>,
    pub nested_fire: bool,
    pub sling: Option<super::SlingDef>,
    pub muzzle_flh: Option<(i64, i64, i64)>,
    pub alternate_flh: Vec<(i64, i64, i64)>,
}

const OPEN_TOP_DAMAGE_MULTIPLIER: i64 = (6_i64 << 32) / 5;

fn parse_lepton_flh(r: &mut Reader<'_>, key: &'static str) -> Option<(i64, i64, i64)> {
    r.mark_seen(key);
    let field = r.section.fields.get(key)?;
    let value = field.value.trim();
    let parts: Vec<&str> = if value.starts_with("Offset3(") && value.ends_with(')') {
        value["Offset3(".len()..value.len() - 1]
            .split(',')
            .map(str::trim)
            .collect()
    } else {
        value.split(',').map(str::trim).collect()
    };
    if parts.len() != 3 {
        r.report(field, format!("{key} expects x,y,z"));
        return None;
    }
    let mut out = [0_i64; 3];
    for (i, part) in parts.iter().enumerate() {
        let parsed = if value.starts_with("Offset3(") {
            super::Fixed::parse(part, r.index).map(|f| f.0)
        } else {
            part.parse::<i64>()
                .map(|v| v << 24)
                .map_err(|_| "integer expected".to_string())
        };
        match parsed {
            Ok(v) => out[i] = v,
            Err(err) => {
                r.report(field, format!("{key} invalid coordinate: {err}"));
                return None;
            }
        }
    }
    Some((out[0], out[1], out[2]))
}

pub(super) fn parse(r: &mut Reader<'_>) -> CargoSpec {
    let s = r.section;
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

    let open = r
        .optional::<bool>("Container.FireFromHost")
        .unwrap_or(false);
    let alternate = r
        .optional::<bool>("Container.AlternateFire")
        .unwrap_or(false);
    if alternate && !open {
        r.report(
            &s.fields["Container.AlternateFire"],
            "alternating fire requires Container.FireFromHost",
        );
    }
    let nested = r.optional::<bool>("Container.NestedFire").unwrap_or(false);
    let blocked_by = r.optional("Container.FireBlockedBy");
    if blocked_by.is_some() && !open {
        r.report(
            &s.fields["Container.FireBlockedBy"],
            "requires Container.FireFromHost",
        );
    }
    let bonus = r.optional::<u8>("Container.RangeBonus");
    if open && container_capacity.is_none() {
        r.report(
            &s.fields["Container.FireFromHost"],
            "fire from host requires Container.Capacity",
        );
    }
    if bonus.is_some_and(|x| !open || x > 64) {
        r.report(
            &s.fields["Container.RangeBonus"],
            "range bonus needs Container.FireFromHost and 0..64 cells",
        );
    }
    let damage_multiplier = r
        .optional::<super::Fixed>("Container.DamageMultiplier")
        .map_or(OPEN_TOP_DAMAGE_MULTIPLIER, |v| v.0);
    if damage_multiplier <= 0
        && let Some(field) = s.fields.get("Container.DamageMultiplier")
    {
        r.report(field, "Container.DamageMultiplier must be positive");
    }
    let sling = if s.fields.keys().any(|k| k.starts_with("Container.Sling")) {
        let capacity = r.optional::<u16>("Container.SlingCapacity").unwrap_or(0);
        if !(1..=16).contains(&capacity)
            && let Some(field) = s.fields.get("Container.SlingCapacity")
        {
            r.report(field, "Container.SlingCapacity must be between 1 and 16");
        }
        let size_limit = r.optional::<u16>("Container.SlingSizeLimit").unwrap_or(256);
        if !(1..=256).contains(&size_limit)
            && let Some(field) = s.fields.get("Container.SlingSizeLimit")
        {
            r.report(field, "Container.SlingSizeLimit must be between 1 and 256");
        }
        let range = r.optional::<u16>("Container.SlingRange").unwrap_or(0);
        if range > 64
            && let Some(field) = s.fields.get("Container.SlingRange")
        {
            r.report(field, "Container.SlingRange must be between 0 and 64");
        }
        let require_tags = r
            .optional::<Vec<TagId>>("Container.SlingRequireTags")
            .unwrap_or_default();
        let offset = parse_lepton_flh(r, "Container.SlingOffset").unwrap_or((0, 0, 0));
        Some(super::SlingDef {
            capacity,
            size_limit,
            range,
            require_tags,
            offset,
        })
    } else {
        None
    };
    let muzzle_flh = parse_lepton_flh(r, "Muzzle.FireFLH");
    let mut alternate_flh = Vec::new();
    for key in [
        "AlternateFLH0",
        "AlternateFLH1",
        "AlternateFLH2",
        "AlternateFLH3",
        "AlternateFLH4",
    ] {
        if let Some(flh) = parse_lepton_flh(r, key) {
            alternate_flh.push(flh);
        } else if s.fields.contains_key(key) {
            alternate_flh.push((0, 0, 0));
        }
    }
    if nested && container_capacity.is_none() && sling.is_none() {
        r.report(
            &s.fields["Container.NestedFire"],
            "nested fire requires Container.Capacity or Container.SlingCapacity",
        );
    }
    CargoSpec {
        capacity: container_capacity,
        size_limit: container_size_limit,
        cargo_size,
        fire: open.then_some(super::FirePorts {
            range_bonus: bonus.unwrap_or(0),
            alternate,
            blocked_by,
            damage_multiplier,
        }),
        nested_fire: nested,
        sling,
        muzzle_flh,
        alternate_flh,
    }
}
