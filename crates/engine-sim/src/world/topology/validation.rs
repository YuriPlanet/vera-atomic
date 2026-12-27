// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

pub(crate) fn template_unsupported_field(
    def: &engine_schema::EntityDef,
    has_map: bool,
    ballistic: bool,
) -> Option<&'static str> {
    let footprint = &def.footprint;
    if def.attachment_foreign && def.attachment_offset.is_none() {
        return Some("Attachment.Foreign (requires Attachment.Offset)");
    }
    if def
        .footprint_surfaces
        .is_some_and(|mask| mask.0 == 0 || mask.0 & !3 != 0)
    {
        return Some("Footprint.Surfaces (requires Ground and/or Water)");
    }
    if def.footprint_surfaces.is_some() && (!has_map || ballistic || def.locomotor.is_some()) {
        return Some("Footprint.Surfaces (requires a mapped stationary ground template)");
    }
    if def
        .footprint_adjacent
        .is_some_and(|mask| mask.0 == 0 || mask.0 & !3 != 0)
    {
        return Some("Footprint.Adjacent (requires Ground and/or Water)");
    }
    if def.footprint_adjacent.is_some()
        && (!has_map || ballistic || def.locomotor.is_some() || !def.blueprint)
    {
        return Some("Footprint.Adjacent (requires a mapped stationary blueprint)");
    }
    if def
        .exit_surfaces
        .is_some_and(|m| !has_map || ballistic || m.0 == 0 || m.0 & !3 != 0)
    {
        return Some("ExitSurfaces (requires mapped factory with valid surfaces)");
    }
    if def.container_max_depth.is_some_and(|n| {
        def.container_capacity.is_none()
            || !(1..=engine_schema::EntityDef::MAX_CONTAINER_DEPTH).contains(&n)
    }) {
        return Some("Container.MaxDepth");
    }
    if (def.count_members && def.container_capacity.is_none())
        || !(1..=256).contains(&def.cargo_size)
        || def
            .fire_from_host
            .is_some_and(|n| def.container_capacity.is_none() || n.range_bonus > 64)
        || def
            .container_size_limit
            .is_some_and(|n| def.container_capacity.is_none() || !(1..=256).contains(&n))
    {
        return Some("CargoSize / Container.SizeLimit");
    }
    if def
        .container_capacity
        .is_some_and(|capacity| !has_map || ballistic || !(1..=256).contains(&capacity))
    {
        return Some("Container.Capacity (requires a mapped ground template)");
    }
    if def.attachment_offset.is_some_and(|(x, y, z)| {
        !has_map
            || ballistic
            || [x, y, z]
                .iter()
                .any(|v| !(-(64_i64 << 32)..=(64_i64 << 32)).contains(v))
    }) {
        return Some("Attachment.Offset (requires a mapped ground template and a bounded offset)");
    }
    if def.blueprint && (!has_map || ballistic || footprint.is_empty()) {
        return Some("Blueprint (requires a mapped ground template with Footprint)");
    }
    if footprint.is_empty() {
        return None;
    }
    if !has_map
        || ballistic
        || footprint.len() > 256
        || (footprint.len() > 1 && def.locomotor.is_some())
    {
        return Some("Footprint (multi-cell footprints require a stationary ground template)");
    }
    let mut sorted = footprint.clone();
    sorted.sort_unstable();
    (!sorted.contains(&(0, 0))
        || sorted
            .iter()
            .any(|&(x, y)| !(-64..=64).contains(&x) || !(-64..=64).contains(&y))
        || sorted.windows(2).any(|pair| pair[0] == pair[1]))
    .then_some("Footprint offsets (expected unique offsets within 64 cells including the anchor)")
}
