// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Author-facing tile families. Resolution is lazy, with no global numeric IDs.
use super::*;
use engine_assets::tmp_file::TmpFile;
use engine_client::ini::{Fields, Section};
use engine_map::{CellCoord, theater::TileMaterial};
use engine_schema::LandType;

pub(super) fn take(f: &mut Fields, key: &str) -> Option<String> {
    f.remove(key).map(|(_, v)| v)
}
pub(super) fn need(f: &mut Fields, k: &str) -> Result<String> {
    take(f, k)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing {k}").into())
}
pub(super) fn finish(f: Fields) -> Result<()> {
    if let Some((key, (line, _))) = f.first_key_value() {
        return Err(format!("line {line}: unknown field {key}").into());
    }
    Ok(())
}
pub(super) fn pair(s: &str) -> Result<(i32, i32)> {
    let (x, y) = s.split_once(',').ok_or("expected x,y")?;
    Ok((x.trim().parse()?, y.trim().parse()?))
}
fn ident(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
#[derive(Default)]
pub(super) struct Catalog {
    sets: BTreeMap<String, (String, String)>,
    defs: BTreeMap<String, Def>,
    pub(super) materials: Vec<TileMaterial>,
    cache: BTreeMap<TileMaterial, u32>,
    headers: BTreeMap<String, Grid>,
    count: usize,
}
pub(super) struct Grid {
    pub width: u32,
    pub cells: Vec<Option<(u8, u8, u8)>>,
}
#[derive(Clone)]
pub(super) struct Def {
    pub art: TileMaterial,
    pub land: Option<LandType>,
    pub group: Option<String>,
    pub joins: Vec<String>,
    pub transitions: BTreeMap<u32, String>,
}
impl Catalog {
    pub fn parse(sections: Vec<Section>) -> Result<Self> {
        let mut catalog = Self::default();
        let (sets, tiles): (Vec<_>, Vec<_>) = sections
            .into_iter()
            .partition(|s| s.name.starts_with("TileSet:"));
        for s in sets {
            let name = &s.name[8..];
            let mut f = s.fields;
            let pal = need(&mut f, "Palette")?;
            let profile = need(&mut f, "Profile")?.to_ascii_uppercase();
            if !ident(name)
                || !ident(&profile)
                || catalog.sets.insert(name.into(), (pal, profile)).is_some()
            {
                return Err(format!("invalid or duplicate TileSet {name}").into());
            }
            for (k, (_, image)) in f {
                let tile = k
                    .strip_prefix("Tile.")
                    .ok_or_else(|| format!("unexpected {k} in {}", s.name))?;
                catalog.add(
                    &format!("{name}.{tile}"),
                    [("Image".into(), (s.line, image))].into(),
                )?;
            }
        }
        for s in tiles {
            let key = s
                .name
                .strip_prefix("Tile:")
                .ok_or_else(|| format!("unknown section {}", s.name))?;
            catalog.add(key, s.fields)?;
        }
        let mut numbers = std::collections::BTreeSet::new();
        for (k, def) in &catalog.defs {
            if def.art.seed <= u32::from(u16::MAX)
                && !numbers.insert((k.split_once('.').unwrap().0, def.art.seed))
            {
                return Err(format!("duplicate Number for {k}").into());
            }
            for other in def.transitions.values() {
                if !catalog.defs.contains_key(other) {
                    return Err(format!("{k}: unknown transition {other}").into());
                }
            }
        }
        Ok(catalog)
    }
    fn add(&mut self, k: &str, mut f: Fields) -> Result<()> {
        let (set, name) = k.split_once('.').ok_or("expected set.tile")?;
        let palette = self
            .sets
            .get(set)
            .ok_or_else(|| format!("{k}: unknown TileSet"))?
            .0
            .clone();
        let variants = match take(&mut f, "Variants").as_deref() {
            None | Some("yes") => true,
            Some("no") => false,
            _ => return Err("Variants expects yes/no".into()),
        };
        let image = need(&mut f, "Image")?.to_ascii_lowercase();
        let seed = take(&mut f, "Number")
            .map(|n| n.parse::<u16>())
            .transpose()?
            .map(u32::from)
            .unwrap_or_else(|| {
                u32::from_str_radix(&digest(k.as_bytes())[..8], 16).unwrap() | 0x80000000
            });
        let art = TileMaterial {
            palette: palette.to_ascii_lowercase(),
            image,
            variants,
            seed,
            shadow: take(&mut f, "Shadow").map(|n| n.parse()).transpose()?,
        };
        let land = take(&mut f, "LandType").map(|v| v.parse()).transpose()?;
        let group = take(&mut f, "Group");
        let joins: Vec<String> = take(&mut f, "Connect")
            .map(|s| s.split(',').map(|v| v.trim().to_string()).collect())
            .unwrap_or_default();
        let mut transitions = BTreeMap::new();
        for (key, (line, val)) in f {
            let mask = key
                .strip_prefix("Transition.")
                .ok_or_else(|| format!("line {line}: unexpected {key}"))?
                .parse::<u32>()?;
            if !(1..=15).contains(&mask) || transitions.insert(mask, val).is_some() {
                return Err(format!("{k}: invalid transition {mask}").into());
            }
        }
        if !ident(name)
            || !art.valid()
            || art.shadow.is_some_and(|id| id >= 65535)
            || joins.iter().any(|name| !ident(name))
            || group.as_ref().is_some_and(|v| !ident(v))
            || group.is_none() && (!joins.is_empty() || !transitions.is_empty())
        {
            return Err(format!("{k}: invalid tile or group").into());
        }
        if self
            .defs
            .insert(
                k.into(),
                Def {
                    art,
                    land,
                    group,
                    joins,
                    transitions,
                },
            )
            .is_some()
        {
            return Err(format!("duplicate tile {k}").into());
        }
        Ok(())
    }
    pub fn get(&self, key: &str, c: CellCoord) -> Result<&Def> {
        self.defs
            .get(key)
            .ok_or_else(|| format!("undefined tile {key} at {c:?}").into())
    }
    pub fn profile(&self, key: &str) -> Result<String> {
        self.sets
            .get(key)
            .map(|v| v.1.clone())
            .ok_or_else(|| format!("unknown TileSet {key}").into())
    }
    pub fn index(&mut self, art: &TileMaterial) -> u32 {
        *self.cache.entry(art.clone()).or_insert_with(|| {
            let id = self.materials.len() as u32;
            self.materials.push(art.clone());
            id
        })
    }
    pub fn grid(&mut self, key: &str, c: CellCoord, source: &impl ArchiveSource) -> Result<&Grid> {
        let art = &self.get(key, c)?.art;
        let file = art.image.clone();
        if !self.headers.contains_key(&file) {
            let load = || -> Result<Grid> {
                let bytes = source.read(&file, 16 * 1024 * 1024)?.ok_or("missing TMP")?;
                let tmp = TmpFile::from_bytes_bounded(&bytes, 4 * 1024 * 1024)?;
                if tmp.tile_width != 60
                    || tmp.tile_height != 30
                    || tmp.tiles.is_empty()
                    || tmp.tiles.len() > 256
                    || tmp.template_width == 0
                {
                    return Err("unsupported TMP geometry".into());
                }
                let cells = tmp
                    .tiles
                    .iter()
                    .map(|t| t.as_ref().map(|t| (t.terrain_type, t.ramp_type, t.height)))
                    .collect();
                Ok(Grid {
                    width: tmp.template_width,
                    cells,
                })
            };
            let grid = load().map_err(|e| format!("{key} ({file}) at {c:?}: {e}"))?;
            self.count += grid.cells.len();
            if self.count > 65536 {
                return Err("too many TMP subtiles".into());
            }
            self.headers.insert(file.clone(), grid);
        }
        Ok(&self.headers[&file])
    }
}
