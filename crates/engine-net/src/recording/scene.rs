// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Trusted scene layout with surface IDs in the current replay format.

use super::*;
use engine_sim::{
    InitialEntitySpawn, InitialScene, InitialTileResource, MAX_ACTIVE_TILE_RESOURCES,
};

pub(super) fn write(out: &mut Vec<u8>, scene: &InitialScene) -> io::Result<()> {
    out.push(scene.fog_mode.map_or(0, |mode| 1 + mode.wire()));
    count_to(
        out,
        scene.replace_resource_cells.len(),
        MAX_ACTIVE_TILE_RESOURCES,
    )?;
    for id in &scene.replace_resource_cells {
        u32_to(out, id.0);
    }
    count_to(out, scene.resources.len(), MAX_ACTIVE_TILE_RESOURCES)?;
    for item in &scene.resources {
        out.extend_from_slice(&item.cell.x.to_le_bytes());
        out.extend_from_slice(&item.cell.y.to_le_bytes());
        u32_to(out, item.resource.0);
        out.extend_from_slice(&item.amount.to_le_bytes());
    }
    count_to(out, scene.spawns.len(), MAX_ENTITIES)?;
    for item in &scene.spawns {
        if item.house.0 >= MAX_PLAYERS {
            return Err(invalid("scene player slot exceeds capacity"));
        }
        out.extend_from_slice(&item.cell.x.to_le_bytes());
        out.extend_from_slice(&item.cell.y.to_le_bytes());
        u32_to(out, item.template.0);
        u32_to(out, item.house.0);
        out.extend_from_slice(&item.surface_id.to_le_bytes());
        out.extend_from_slice(&item.facing.to_le_bytes());
        out.push(u8::from(item.health_override.is_some()));
        if let Some(hp) = item.health_override {
            out.extend_from_slice(&hp.to_le_bytes());
        }
    }
    Ok(())
}

pub(super) fn read(input: &mut Input<'_>) -> io::Result<InitialScene> {
    let fog_mode = match input.take::<1>()?[0] {
        0 => None,
        code => Some(
            engine_schema::FogMode::from_wire(code - 1)
                .ok_or_else(|| invalid("invalid scene fog mode"))?,
        ),
    };
    let replace_resource_cells =
        input.list(MAX_ACTIVE_TILE_RESOURCES, |r| Ok(TileResourceId(r.u32()?)))?;
    let resources = input.list(MAX_ACTIVE_TILE_RESOURCES, |r| {
        Ok(InitialTileResource {
            cell: r.cell()?,
            resource: TileResourceId(r.u32()?),
            amount: r.i64()?,
        })
    })?;
    let spawns = input.list(MAX_ENTITIES, |r| {
        Ok(InitialEntitySpawn {
            cell: r.cell()?,
            template: TemplateId(r.u32()?),
            house: r.house()?,
            surface_id: u16::from_le_bytes(r.take()?),
            facing: u16::from_le_bytes(r.take()?),
            health_override: if r.bool()? { Some(r.i64()?) } else { None },
        })
    })?;
    Ok(InitialScene {
        fog_mode,
        replace_resource_cells,
        resources,
        spawns,
    })
}
