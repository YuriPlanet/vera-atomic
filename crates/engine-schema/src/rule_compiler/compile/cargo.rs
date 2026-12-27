// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::AttachmentOffset;
use super::Reader;
use crate::{MuzzleOffset, TagId};

pub(super) struct CargoSpec {
    pub capacity: Option<u16>,
    pub size_limit: Option<u16>,
    pub max_depth: Option<u8>,
    pub cargo_size: u16,
    pub fire: Option<super::FirePorts>,
    pub nested_fire: bool,
    pub sling: Option<super::SlingDef>,
    pub muzzle: MuzzleOffset,
    pub alternate_flh: Vec<(i64, i64, i64)>,
}

const OPEN_TOP_DAMAGE_MULTIPLIER: i64 = (6_i64 << 32) / 5;

fn parse_lepton_flh(r: &mut Reader<'_>, key: &'static str) -> Option<(i64, i64, i64)> {
    let field = r.section.fields.get(key)?;
    if field.value.starts_with("Offset3(") {
        return r.optional::<AttachmentOffset>(key).map(|v| v.0);
    }
    r.mark_seen(key);
    let mut parts = field.value.split(',');
    let mut out = [0_i64; 3];
    for coord in &mut out {
        let Some(v) = parts
            .next()
            .and_then(|s| s.trim().parse::<i64>().ok())
            .and_then(|v| v.checked_mul(1 << 24))
        else {
            r.report(
                field,
                format!("{key} expects three integer leptons or Offset3(x,y,z)"),
            );
            return None;
        };
        *coord = v;
    }
    if parts.next().is_some() {
        r.report(field, format!("{key} expects x,y,z"));
        return None;
    }
    match AttachmentOffset::checked((out[0], out[1], out[2])) {
        Ok(v) => Some(v.0),
        Err(err) => {
            r.report(field, format!("{key}: {err}"));
            None
        }
    }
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

    let max_depth = r.optional::<u8>("Container.MaxDepth");
    if max_depth.is_some_and(|n| {
        container_capacity.is_none() || !(1..=crate::EntityDef::MAX_CONTAINER_DEPTH).contains(&n)
    }) {
        r.report(
            &s.fields["Container.MaxDepth"],
            "Container.MaxDepth requires Container.Capacity and 1..3 edges",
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
    let platform_fire = r
        .optional::<bool>("Container.PlatformFire")
        .unwrap_or(false);
    if platform_fire && !open {
        r.report(
            &s.fields["Container.PlatformFire"],
            "Container.PlatformFire requires Container.FireFromHost",
        );
    }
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
    let body = parse_lepton_flh(r, "Muzzle.FireFLH");
    let world = r
        .optional::<AttachmentOffset>("Muzzle.WorldOffset")
        .map(|v| v.0);
    let muzzle = match (body, world) {
        (Some(_), Some(_)) => {
            r.report(
                &s.fields["Muzzle.WorldOffset"],
                "Muzzle.WorldOffset conflicts with Muzzle.FireFLH",
            );
            MuzzleOffset::Center
        }
        (Some(v), None) => MuzzleOffset::Body(v),
        (None, Some(v)) => MuzzleOffset::World(v),
        (None, None) => MuzzleOffset::Center,
    };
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
        max_depth,
        cargo_size,
        fire: open.then_some(super::FirePorts {
            range_bonus: bonus.unwrap_or(0),
            alternate,
            platform_fire,
            blocked_by,
            damage_multiplier,
        }),
        nested_fire: nested,
        sling,
        muzzle,
        alternate_flh,
    }
}
