// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Only mapped objects have authority. Use the same initial-scene resolver as converted maps.
use super::{tiles::pair, *};
use engine_client::ini::Section;
use engine_map::{
    CellCoord,
    native::StructureRecord,
    retail::{LoadedMap, OverlayRecord, TerrainRecord},
};
use std::collections::BTreeSet;

pub(super) fn collect(
    map: &mut LoadedMap,
    sections: Vec<Section>,
    mapping: &Mapping,
) -> Result<Vec<Section>> {
    let mut rest = Vec::new();
    let mut seen = BTreeSet::new();
    for s in sections {
        if !matches!(
            s.name.as_str(),
            "Terrain" | "Structures" | "Resources" | "Overlays" | "Decorations"
        ) {
            rest.push(s);
            continue;
        }
        for (key, (line, value)) in s.fields {
            let (x, y) = pair(&key)?;
            let cell = CellCoord { x, y };
            let (name, data) = value
                .split_once(',')
                .map_or((value.as_str(), None), |(n, d)| (n.trim(), Some(d.trim())));
            let id = name.to_ascii_lowercase();
            if map.map.is_playable(cell) != Some(true)
                || !seen.insert((
                    if s.name == "Resources" {
                        "Overlays".to_owned()
                    } else {
                        s.name.clone()
                    },
                    cell,
                ))
            {
                return Err(format!("line {line}: invalid object placement {key}").into());
            }
            match s.name.as_str() {
                "Terrain" if data.is_none() && mapping.terrain.contains_key(&id) => {
                    map.objects.terrain.push(TerrainRecord {
                        cell,
                        name: name.into(),
                        entity_selected: true,
                    });
                }
                "Structures" if data.is_none() && mapping.structures.contains_key(&id) => {
                    map.objects.structures.push(StructureRecord {
                        cell,
                        key,
                        owner: "Neutral".into(),
                        type_id: name.into(),
                        health: 256,
                        facing: 0,
                    });
                }
                "Overlays" if mapping.overlays.contains_key(&id) => {
                    use engine_map::retail::OverlayEntityKind::{AuthoredPickup, Wall};
                    let wall = mapping.projection.dynamic_walls.contains(&id);
                    let crate_type = mapping.projection.dynamic_crates.contains(&id);
                    if wall == crate_type || (crate_type && data.is_some()) {
                        return Err(format!(
                            "line {line}: ambiguous overlay or invalid damage stage for {name}"
                        )
                        .into());
                    }
                    let stage = data.unwrap_or("0").parse::<u8>()?;
                    if stage > 15 {
                        return Err(format!("line {line}: damage stage exceeds four bits").into());
                    }
                    map.objects.overlays.push(OverlayRecord {
                        cell,
                        id: 255,
                        name: Some(name.into()),
                        data: Some(stage << 4),
                        tiberium: false,
                        wall,
                        crate_type,
                        entity_selected: Some(if wall { Wall } else { AuthoredPickup }),
                    });
                }
                "Decorations"
                    if !id.is_empty()
                        && id.len() <= 64
                        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') =>
                {
                    map.objects.overlays.push(OverlayRecord {
                        cell,
                        id: 255,
                        name: Some(name.into()),
                        data: Some(data.unwrap_or("0").parse()?),
                        wall: false,
                        tiberium: false,
                        crate_type: false,
                        entity_selected: None,
                    });
                }
                "Resources" if mapping.resources.contains(&id) => {
                    let n = data.ok_or("expected resource,amount")?.parse::<u8>()?;
                    if !(1..=12).contains(&n) {
                        return Err(format!("line {line}: expected 1..12").into());
                    }
                    map.objects.overlays.push(OverlayRecord {
                        cell,
                        id: 255,
                        name: Some(name.into()),
                        data: Some(n - 1),
                        tiberium: true,
                        wall: false,
                        crate_type: false,
                        entity_selected: None,
                    });
                }
                _ => {
                    return Err(format!(
                        "[{}] line {line}: unbound object {value} at {key}",
                        s.name
                    )
                    .into());
                }
            }
        }
    }
    Ok(rest)
}
