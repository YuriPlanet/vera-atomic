// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::Reader;

pub(super) fn parse(
    r: &mut Reader<'_>,
) -> (Option<u16>, Option<u16>, u16, Option<super::FirePorts>) {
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
    (
        container_capacity,
        container_size_limit,
        cargo_size,
        open.then_some(super::FirePorts {
            range_bonus: bonus.unwrap_or(0),
            alternate,
            blocked_by,
        }),
    )
}
