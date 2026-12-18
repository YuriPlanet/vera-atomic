// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Material placement is resolved before visual transitions. No world tick work.
use super::{tiles::*, *};
use engine_client::ini::{Fields, Section, sections};
use engine_map::{
    CellCoord as C, StaticMap, TerrainCell, matching_edge,
    native::MapHeader,
    retail::{LoadedMap, RetailObjects, TerrainVisualCell, TerrainVisuals, border_mask, material},
    theater::{Biomes, Theater},
};
use engine_schema::LandType;
use std::collections::BTreeSet;

#[cfg(test)]
mod tests;

fn coord(s: &str) -> Result<C> {
    let (x, y) = pair(s)?;
    Ok(C { x, y })
}
fn rect(s: &str) -> Result<impl Iterator<Item = C>> {
    let fields = s
        .split(',')
        .map(|s| s.trim().parse::<i32>())
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let [x, y, w, h]: [i32; 4] = fields.try_into().map_err(|_| "expected x,y,width,height")?;
    if !(1..=512).contains(&w)
        || !(1..=512).contains(&h)
        || x.checked_add(w).is_none()
        || y.checked_add(h).is_none()
    {
        return Err("invalid rectangle".into());
    }
    Ok((x..x + w).flat_map(move |x| (y..y + h).map(move |y| C { x, y })))
}
fn parse(text: &str) -> Result<Vec<Section>> {
    Ok(sections(
        "Atomic terrain",
        text.trim_start_matches('\u{feff}'),
        65535,
    )?)
}
pub fn is_native(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok_and(|s| {
        engine_schema::ini_text::lines(s.trim_start_matches('\u{feff}'))
            .find(|line| !line.content.is_empty())
            .and_then(|s| s.section())
            == Some("AtomicMap")
    })
}
pub fn native(
    text: &str,
    parts: &mut cncnet::map::MapParts,
    catalog: &Catalog,
) -> Result<(LoadedMap, Vec<Section>, String)> {
    let mut iter = parse(text)?.into_iter();
    let header = iter
        .next()
        .filter(|s| s.name == "AtomicMap")
        .ok_or("missing AtomicMap")?;
    let mut f = header.fields;
    let (w, h) = pair(&need(&mut f, "Size")?)?;
    let default = need(&mut f, "Default")?;
    let theater = catalog.profile(default.split_once('.').ok_or("expected set.tile")?.0)?;
    let image = &catalog.get(&default, C { x: 0, y: 0 })?.art.image;
    let ext = image.rsplit_once('.').ok_or("invalid TMP image")?.1;
    let mut cells = vec![];
    let mut tiles = vec![];
    for c in rect(&format!("0,0,{w},{h}"))? {
        cells.push((
            c,
            TerrainCell {
                height: 0,
                ramp: 0,
                blocked: false,
                edges: 0,
                land_type: 0,
            },
        ));
        tiles.push(TerrainVisualCell {
            coord: c,
            tile_index: 0,
            subtile: 0,
            ramp: Some(0),
        });
    }
    parts.player_limit = 32;
    for (k, (_, s)) in f {
        let n: usize = k
            .strip_prefix("Start.")
            .ok_or_else(|| format!("unknown {k}"))?
            .parse()?;
        if n >= parts.player_limit || parts.starts.insert(n, coord(&s)?).is_some() {
            return Err(format!("invalid start {n}").into());
        }
    }
    let size = [0, 0, w, h];
    let loaded = LoadedMap {
        header: MapHeader {
            theater,
            size,
            local_size: size,
        },
        map: StaticMap::from_cells(cells)?,
        objects: RetailObjects::default(),
        lighting: None,
        visuals: TerrainVisuals {
            theater: Theater::from_materials(ext, vec![])?,
            cells: tiles,
        },
    };
    Ok((loaded, iter.collect(), default))
}
#[derive(Clone)]
struct Paint {
    key: String,
    sub: u8,
    land: Option<LandType>,
    height: Option<i16>,
    manual: bool,
    art_only: bool,
}
impl Paint {
    fn default_ground(key: &str) -> Self {
        Self {
            key: key.into(),
            sub: 0,
            land: None,
            height: None,
            manual: false,
            art_only: false,
        }
    }
    fn parse(mut f: Fields) -> Result<(Self, bool)> {
        let key = need(&mut f, "Tile")?;
        let sub = take(&mut f, "Subtile")
            .map(|n| n.parse::<u8>())
            .transpose()?;
        let land = take(&mut f, "LandType").map(|s| s.parse()).transpose()?;
        let height = take(&mut f, "Height").map(|s| s.parse()).transpose()?;
        let manual = match take(&mut f, "Transition").as_deref() {
            None | Some("Auto") => false,
            Some("Manual") => true,
            _ => return Err("expected Auto or Manual".into()),
        };
        let art_only = match take(&mut f, "VisualOnly").as_deref() {
            None | Some("no") => false,
            Some("yes") if land.is_none() && height.is_none() => true,
            _ => return Err("invalid VisualOnly or conflicting logical override".into()),
        };
        finish(f)?;
        Ok((
            Self {
                key,
                sub: sub.unwrap_or(0),
                land,
                height,
                manual,
                art_only,
            },
            sub.is_some(),
        ))
    }
}
fn place(
    f: Fields,
    c: C,
    catalog: &mut Catalog,
    src: &impl ArchiveSource,
    placed: &mut BTreeMap<C, Paint>,
) -> Result<()> {
    let (p, single) = Paint::parse(f)?;
    let key = &p.key;
    let grid = catalog.grid(key, c, src)?;
    let mut used = false;
    for (i, part) in grid.cells.iter().enumerate() {
        if part.is_none() || (single && i != usize::from(p.sub)) {
            continue;
        }
        let mut at = c;
        if !single {
            at.x =
                at.x.checked_add((i as u32 % grid.width) as i32)
                    .ok_or("x overflow")?;
            at.y =
                at.y.checked_add((i as u32 / grid.width) as i32)
                    .ok_or("y overflow")?;
        }
        if placed
            .insert(
                at,
                Paint {
                    sub: i as u8,
                    ..p.clone()
                },
            )
            .is_some()
        {
            return Err(format!("overlapping tile {key} at {at:?}").into());
        }
        used = true;
    }
    if !used {
        return Err(format!("missing subtile {key} at {c:?}").into());
    }
    Ok(())
}
pub fn apply(
    loaded: &mut LoadedMap,
    mut catalog: Catalog,
    mut layer: Vec<Section>,
    patch: &str,
    default: Option<&str>,
    source: &impl ArchiveSource,
    receipt: &mut Receipt,
) -> Result<()> {
    let mut placed = BTreeMap::new();
    let mut fills = BTreeMap::new();
    let mut biomes = Biomes::new();
    let mut explicit = Biomes::new();
    layer.extend(parse(patch)?);
    for s in layer {
        let mut fields = s.fields;
        if let Some(key) = s.name.strip_prefix("Paint:") {
            let at = coord(key)?;
            if let Some(set) = take(&mut fields, "Appearance")
                && explicit.insert(at, catalog.profile(&set)?).is_some()
            {
                return Err(format!("duplicate appearance at {at:?}").into());
            }
            place(fields, at, &mut catalog, source, &mut placed)?;
            if placed.len() > loaded.visuals.cells.len() {
                return Err(format!("template exceeds map near {at:?}").into());
            }
        } else if s.name.starts_with("Fill:") {
            let bounds = need(&mut fields, "Rect")?;
            let cells = rect(&bounds)?;
            let (paint, single) = Paint::parse(fields)?;
            for c in cells {
                let key = &paint.key;
                if loaded.map.is_playable(c) != Some(true) {
                    return Err(format!("{key} outside map at {c:?}").into());
                }
                let grid = catalog.grid(key, c, source)?;
                if (!single && grid.cells.len() != 1)
                    || !matches!(grid.cells.get(paint.sub as usize), Some(Some(_)))
                {
                    return Err(format!("{key} requires a valid fill subtile at {c:?}").into());
                }
                if fills.insert(c, paint.clone()).is_some() {
                    return Err(format!("overlapping fill {key} at {c:?}").into());
                }
            }
        } else if s.name.starts_with("Biome:") {
            let profile = catalog.profile(&need(&mut fields, "TileSet")?)?;
            for c in rect(&need(&mut fields, "Rect")?)? {
                if loaded.map.is_playable(c) != Some(true)
                    || biomes.insert(c, profile.clone()).is_some()
                {
                    return Err(format!("{} overlap or outside map at {c:?}", s.name).into());
                }
            }
            finish(fields)?;
        } else if s.name == "Appearance" {
            for (key, (_, set)) in fields {
                let c = coord(&key)?;
                if loaded.map.is_playable(c) != Some(true)
                    || explicit.insert(c, catalog.profile(&set)?).is_some()
                {
                    return Err(format!("duplicate or invalid appearance at {c:?}").into());
                }
            }
        } else {
            return Err(format!("unexpected section {}", s.name).into());
        }
    }
    for (c, p) in fills {
        placed.entry(c).or_insert(p);
    }
    biomes.extend(explicit);
    for (&coord, p) in &placed {
        if loaded.map.is_playable(coord) != Some(true) {
            return Err(format!("{} outside map at {coord:?}", p.key).into());
        }
    }
    if let Some(key) = default {
        let base = catalog.grid(key, C { x: 0, y: 0 }, source)?;
        if base.cells.len() != 1 || base.cells[0].is_none() {
            return Err("Default requires a one-cell TMP".into());
        }
        for cell in &loaded.visuals.cells {
            placed
                .entry(cell.coord)
                .or_insert_with(|| Paint::default_ground(key));
        }
    }
    let mut changed = BTreeSet::new();
    for (&c, p) in &placed {
        let (raw, ramp, z) = catalog.grid(&p.key, c, source)?.cells[p.sub as usize].unwrap();
        let mut cell = loaded.map.cell(c).unwrap();
        if p.art_only {
            if default.is_some() {
                return Err(format!("VisualOnly requires an existing base map at {c:?}").into());
            }
            if cell.ramp != ramp {
                return Err(format!("{} visual slope mismatch at {c:?}", p.key).into());
            }
            continue;
        }
        let land = p
            .land
            .or(catalog.get(&p.key, c)?.land)
            .map(|l| l as u8)
            .or_else(|| material(raw))
            .ok_or_else(|| format!("{} invalid land at {c:?}", p.key))?;
        let before = cell;
        cell.height = p.height.unwrap_or(if default.is_some() {
            i16::from(z)
        } else {
            cell.height
        });
        cell.ramp = ramp;
        cell.land_type = land;
        cell.blocked =
            matches!(land, 5 | 6) || (raw == 5 && land == 0) || (default.is_none() && cell.blocked);
        loaded.map.replace_base(c, cell)?;
        if default.is_some() || before != cell {
            changed.insert(c);
        }
    }
    refresh_edges(&mut loaded.map, &changed)?;
    let visuals = &mut loaded.visuals;
    let mut gaps = 0;
    let mut first_gap = None;
    for tile in &mut visuals.cells {
        let c = tile.coord;
        let Some(p) = placed.get(&c) else {
            tile.tile_index = catalog.index(
                visuals
                    .theater
                    .material(tile.tile_index as usize)
                    .ok_or("missing source material")?,
            );
            continue;
        };
        let mut key = &p.key;
        let def = catalog.get(key, c)?;
        if !p.manual
            && let Some(group) = &def.group
        {
            let mask = border_mask(neighbors(c), |n| {
                let Some(other) = placed.get(&n) else {
                    return loaded.map.cell(n).is_none();
                };
                catalog
                    .get(&other.key, n)
                    .ok()
                    .and_then(|v| v.group.as_ref())
                    .is_some_and(|g| g == group || def.joins.contains(g))
            });
            if mask != 0 {
                if let Some(next) = def.transitions.get(&mask) {
                    key = next;
                } else {
                    gaps += 1;
                    first_gap.get_or_insert_with(|| format!("missing LAT transitions; retained authored tiles (first: {key}, mask {mask}, {},{})",c.x,c.y));
                }
            }
        }
        let key = key.clone();
        let grid = catalog.grid(&key, c, source)?;
        let Some(Some((_, ramp, _))) = grid.cells.get(p.sub as usize) else {
            return Err(format!("{key} missing transition part at {c:?}").into());
        };
        if *ramp != loaded.map.cell(c).unwrap().ramp {
            return Err(format!("{key} transition changes slope at {c:?}").into());
        }
        tile.ramp = Some(*ramp);
        tile.subtile = p.sub;
        let art = catalog.get(&key, c)?.art.clone();
        tile.tile_index = catalog.index(&art);
    }
    if let Some(message) = first_gap {
        receipt.warnings.insert(message, gaps);
    }
    let mut theater = Theater::from_materials(visuals.theater.extension(), catalog.materials)?;
    theater.biomes = biomes;
    visuals.theater = theater;
    Ok(())
}
fn neighbors(c: C) -> [C; 4] {
    [(0, -1), (1, 0), (0, 1), (-1, 0)].map(|(dx, dy)| C {
        x: c.x + dx,
        y: c.y + dy,
    })
}
pub(super) fn refresh_edges(map: &mut StaticMap, changed: &BTreeSet<C>) -> Result<()> {
    for &c in changed {
        let mut cell = map.cell(c).unwrap();
        for (bit, n) in neighbors(c).into_iter().cycle().skip(1).take(4).enumerate() {
            let Some(mut other) = map.cell(n) else {
                continue;
            };
            let open = !cell.blocked
                && !other.blocked
                && matching_edge((cell.height, cell.ramp), (other.height, other.ramp), bit);
            let back = (bit + 2) % 4;
            cell.edges = cell.edges & !(1 << bit) | (u8::from(open) << bit);
            other.edges = other.edges & !(1 << back) | (u8::from(open) << back);
            map.replace_base(n, other)?;
        }
        map.replace_base(c, cell)?;
    }
    Ok(())
}
pub fn registry(text: &str) -> Result<Catalog> {
    Catalog::parse(parse(text)?)
}
