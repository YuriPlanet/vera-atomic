// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Source trace is for local diagnostics only. Never ship original rows or map bytes.
use super::*;
use engine_map::{
    CellCoord,
    retail::{LoadedMap, is_bridge_overlay},
};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scenery {
    Rock,
    Rubble,
}

#[derive(Default)]
pub(super) struct Registry {
    terrain: BTreeSet<String>,
    images: BTreeMap<String, String>,
    overlays: Vec<String>,
    scenery: BTreeMap<String, Scenery>,
}
impl Registry {
    pub(super) fn ground_rock(&self, id: u8, name: &str) -> bool {
        self.overlays
            .get(usize::from(id))
            .is_some_and(|registered| {
                name.eq_ignore_ascii_case(registered)
                    && self.scenery.get(registered) == Some(&Scenery::Rock)
            })
    }

    pub(super) fn load(source: &impl ArchiveSource) -> Result<Self> {
        let ini = source
            .read("rulesmd.ini", 16 * 1024 * 1024)?
            .ok_or("rulesmd.ini missing")?;
        let mut terrain = BTreeSet::new();
        let mut images = BTreeMap::new();
        let mut overlays = Vec::new();
        let mut scenery = BTreeMap::new();
        let mut section = String::new();
        for row in engine_schema::ini_text::lines(&String::from_utf8_lossy(&ini)) {
            if let Some(s) = row.section() {
                section = s.to_ascii_uppercase();
                continue;
            }
            if let Some((key, value)) = row.pair() {
                let name = value.trim().to_ascii_uppercase();
                match section.as_str() {
                    "TERRAINTYPES" => {
                        terrain.insert(name);
                    }
                    "OVERLAYTYPES" => {
                        if !overlays.contains(&name) {
                            overlays.push(name);
                        }
                    }
                    _ if matches!(
                        key.trim().to_ascii_lowercase().as_str(),
                        "isarock" | "isrubble"
                    ) && matches!(name.as_str(), "YES" | "TRUE" | "1") =>
                    {
                        if key.trim().eq_ignore_ascii_case("IsARock") {
                            scenery.insert(section.clone(), Scenery::Rock);
                        } else {
                            scenery.entry(section.clone()).or_insert(Scenery::Rubble);
                        }
                    }
                    _ if key.trim().eq_ignore_ascii_case("Image") => {
                        images.insert(section.clone(), name);
                    }
                    _ => {}
                }
            }
        }
        Ok(Self {
            terrain,
            images,
            overlays,
            scenery,
        })
    }
    pub(super) fn catalog(
        &self,
        source: &impl ArchiveSource,
        mapping: &Mapping,
        overlay: bool,
    ) -> Result<Vec<Value>> {
        let mut rows = vec![];
        let (names, templates): (Vec<_>, _) = if overlay {
            (self.overlays.iter().collect(), &mapping.overlays)
        } else {
            (self.terrain.iter().collect(), &mapping.terrain)
        };
        for name in names {
            let image = self.images.get(name).unwrap_or(name);
            let mut assets = BTreeMap::new();
            let mut shapes = BTreeMap::new();
            for ext in ["tem", "sno", "urb", "ubn", "des", "lun", "shp"] {
                let file = format!("{image}.{ext}");
                if let Some(bytes) = source.read(&file, 16 * 1024 * 1024)? {
                    assets.insert(ext, bytes.len());
                    if let Ok(shp) = engine_assets::shp_file::ShpFile::from_bytes_bounded(
                        &bytes,
                        16 * 1024 * 1024,
                    ) {
                        let nonempty = shp
                            .frames
                            .iter()
                            .filter(|frame| frame.pixels.iter().any(|p| *p != 0))
                            .count();
                        shapes.insert(
                            ext,
                            json!({
                                "width":shp.width, "height":shp.height,
                                "frames":shp.frames.len(), "nonempty":nonempty
                            }),
                        );
                    }
                }
            }
            rows.push(json!({
                "name":name, "image":image, "assetBytes":assets,"shapes":shapes,
                "template":templates.get(&name.to_ascii_lowercase())
            }));
        }
        Ok(rows)
    }
}
pub(super) fn map_names(source: &impl ArchiveSource) -> Result<BTreeMap<i32, String>> {
    let mut names = BTreeMap::new();
    for pkt in [
        "missions.pkt",
        "missionsmd.pkt",
        "mpmaps.ini",
        "mpmapsmd.ini",
    ] {
        let Some(bytes) = source.read(pkt, 4 * 1024 * 1024)? else {
            continue;
        };
        for token in String::from_utf8_lossy(&bytes)
            .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-' | '.'))
        {
            let stem = token.split('.').next().unwrap();
            if stem.is_empty() || stem.len() > 63 {
                continue;
            }
            for ext in ["MAP", "MPR", "YRM"] {
                let name = format!("{}.{ext}", stem.to_ascii_uppercase());
                names.insert(engine_assets::mix_hash::mix_hash(&name), name);
            }
        }
    }
    Ok(names)
}

#[derive(Default)]
pub(super) struct Report {
    pub stats: BTreeMap<String, BTreeMap<String, usize>>,
    pub records: Vec<Value>,
    pub routes: super::crossings::Routes,
}
impl Report {
    pub(super) fn bind(
        &mut self,
        compiled: &engine_schema::Compilation,
        visuals: Option<&super::super::VisualConfig>,
    ) {
        for row in &mut self.records {
            if row["authority"] != "entity" {
                continue;
            }
            let Some(id) = row["template"]
                .as_str()
                .and_then(|name| compiled.symbols.template(name))
            else {
                continue;
            };
            let def = &compiled.rules.templates()[id.0 as usize];
            row["destructible"] = json!(def.max_hp.is_some());
            row["footprint"] = json!(def.footprint);
            if let Some(v) = visuals {
                let image = v.definition(id.0).map(|def| &def.image);
                row["visualBound"] = json!(image.is_some());
                row["packImage"] = json!(image);
            }
        }
    }

    pub(super) fn count(&mut self, kind: &str, name: &str) {
        *self
            .stats
            .entry(kind.into())
            .or_default()
            .entry(name.to_ascii_uppercase())
            .or_default() += 1;
    }
}

// Only the four elevated bridge anchors stamp multiple cells. Broken spans
// may have no adjacent anchor. Validate the local stamp, not connectivity.
fn bridge_stamp(id: u8, anchor: CellCoord, loaded: &LoadedMap, line: usize) -> Result<()> {
    let (dx, dy) = match id {
        24 | 237 => (0, -1),
        25 | 238 => (-1, 0),
        _ => (0, 0),
    };
    for n in 0..=3 {
        let c = CellCoord {
            x: anchor.x + dx * n,
            y: anchor.y + dy * n,
        };
        if loaded.map.cell(c).is_none()
            && (loaded.map.retains_outside_playable() || loaded.playable_area_contains(c))
        {
            return Err(format!(
                "[OverlayPack] line {line}: bridge {id} at {anchor:?} has missing endpoint {c:?}"
            )
            .into());
        }
    }
    Ok(())
}

fn tube(
    raw: &str,
    map: &engine_map::StaticMap,
    line: usize,
) -> Result<(Value, engine_map::SurfaceLink)> {
    let f = raw
        .split(',')
        .map(|s| s.trim().parse::<i32>())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| format!("[Tubes] line {line}: expected integers"))?;
    if f.len() < 7 || !(0..8).contains(&f[2]) {
        return Err(format!("[Tubes] line {line}: malformed entry").into());
    }
    let end = f[5..]
        .iter()
        .position(|v| *v == -1)
        .ok_or_else(|| format!("[Tubes] line {line}: missing terminator"))?;
    if !(1..=99).contains(&end) || f[5..5 + end].iter().any(|d| !(0..8).contains(d)) {
        return Err(format!("[Tubes] line {line}: invalid path").into());
    }
    for i in [0, 3] {
        let c = CellCoord {
            x: f[i],
            y: f[i + 1],
        };
        if map.cell(c).is_none() || (f[0], f[1]) == (f[3], f[4]) {
            return Err(format!("[Tubes] line {line}: invalid endpoint {c:?}").into());
        }
    }
    let link = super::crossings::tube(&f[..5 + end])
        .map_err(|err| format!("[Tubes] line {line}: {err}"))?;
    Ok((
        json!({"section":"tubes","line":line,"entry":&f[..2],"exit":&f[3..5],"direction":f[2],"path":&f[5..5+end],"ticks":link.transit_ticks,"status":"projected"}),
        link,
    ))
}
fn warn(receipt: &mut Receipt, kind: &str) {
    *receipt.warnings.entry(kind.into()).or_default() += 1;
}

pub(super) fn report(
    bytes: &[u8],
    raw: Records,
    loaded: &LoadedMap,
    mapping: &Mapping,
    registry: &Registry,
    receipt: &mut Receipt,
    detail: bool,
) -> Result<Report> {
    let mut report = Report::default();
    let mut section = String::new();
    let mut pack_line = 0;
    let mut data_line = 0;
    let mut terrain_lines = BTreeMap::new();
    let mut structure_lines = BTreeMap::new();
    let mut legacy = 128;
    let text = String::from_utf8_lossy(bytes);
    for row in engine_schema::ini_text::lines(text.trim_start_matches('\u{feff}')) {
        let line = row.number;
        if let Some(s) = row.section() {
            section = s.to_ascii_lowercase();
            match section.as_str() {
                "overlaypack" => pack_line = line,
                "overlaydatapack" => data_line = line,
                _ => {}
            }
            continue;
        }
        let Some((key, value)) = row.pair() else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match section.as_str() {
            "basic"
                if key.eq_ignore_ascii_case("newiniformat")
                    && value.parse::<i32>().unwrap_or(0) >= 4 =>
            {
                legacy = 1000
            }
            "terrain" => {
                terrain_lines.insert(key.to_owned(), line);
            }
            "structures" => {
                structure_lines.insert(key.to_ascii_lowercase(), line);
            }
            "tubes" => {
                let (record, link) = tube(value, &loaded.map, line)?;
                report.routes.links.push(link);
                report.count("tubes", "explicit");

                if detail {
                    report.records.push(record);
                }
            }
            "units" | "infantry" | "aircraft" | "smudge" | "smudges" => {
                let f: Vec<_> = value.split(',').map(str::trim).collect();
                let decal = section.starts_with("smudge");
                let index = if decal { 1 } else { 3 };
                let name = f.get(usize::from(!decal)).copied().unwrap_or("unknown");
                report.count(&section, name);
                warn(receipt, &format!("{section} without binding omitted"));
                if detail {
                    report.records.push(json!({
                        "section":section,"line":line,"key":key,"name":name,
                        "owner":(!decal).then(||f.first()),"x":f.get(index),"y":f.get(index+1),
                        "status":"unbound","visible":false,"destructible":false,"authority":"none"
                    }));
                }
            }
            "waypoints" => {
                report.count("waypoints", "authored");
                if detail && let Ok(p) = value.parse::<i32>() {
                    report.records.push(
                        json!({"section":section,"line":line,"key":key,"x":p%1000,"y":p/1000}),
                    );
                }
            }
            "triggers" | "scripts" | "events" | "actions" | "taskforces" | "teamtypes"
            | "scripttypes" | "tags" | "aitriggertypes" => {
                warn(receipt, "script records not executed");
                if detail {
                    report
                        .records
                        .push(json!({"section":section,"line":line,"status":"not executed"}));
                }
            }
            _ if matches!(
                key.to_ascii_lowercase().as_str(),
                "strength"
                    | "cost"
                    | "primary"
                    | "secondary"
                    | "techlevel"
                    | "prerequisite"
                    | "rof"
                    | "damage"
                    | "power"
                    | "armor"
                    | "speed"
                    | "lightintensity"
            ) =>
            {
                warn(receipt, "legacy rule overrides not executed");
                if detail {
                    report.records.push(
                        json!({"section":section,"line":line,"key":key,"status":"not executed"}),
                    );
                }
            }
            _ => {}
        }
    }

    let tiles: BTreeMap<_, _> = loaded.visuals.cells.iter().map(|t| (t.coord, t)).collect();
    for (cell, name) in raw.terrain {
        report.count("terrain", &name);
        let inside = loaded.map.is_playable(cell) == Some(true);
        let template = mapping
            .terrain
            .get(&name.to_ascii_lowercase())
            .filter(|_| inside);
        if template.is_none() && inside {
            warn(
                receipt,
                if mapping.terrain.is_empty() {
                    "unmapped terrain retained as static obstacle"
                } else {
                    "unmapped terrain omitted"
                },
            );
        }
        if detail {
            let line = terrain_lines.get(&(cell.y * legacy + cell.x).to_string());
            report.records.push(json!({"section":"terrain","line":line,"name":name,"x":cell.x,"y":cell.y,
                "template":template,"authority":if template.is_some(){"entity"}else if !inside{"outside"}else if mapping.terrain.is_empty(){"static"}else{"none"},
                "art":format!("{}.{}",registry.images.get(&name.to_ascii_uppercase()).unwrap_or(&name),loaded.visuals.theater.extension()),
                "tile":tiles.get(&cell).and_then(|t|loaded.visuals.theater.filename(t.tile_index as usize)),
                "land":loaded.map.cell(cell).map(|v|v.land_type),"subtile":tiles.get(&cell).map(|t|t.subtile),"blocked":loaded.map.cell(cell).map(|c|c.blocked),
                "fixture":loaded.map.fixture_anchor(cell),"presentation":if template.is_some(){"pack"}else{"none"},
                "damage":if template.is_some(){"rules"}else{"none"}}));
        }
    }
    for s in &loaded.objects.structures {
        report.count("structures", &s.type_id);
        let template = mapping.structures.get(&s.type_id.to_ascii_lowercase());
        let inside = loaded.map.is_playable(s.cell) == Some(true);
        if template.is_none() {
            warn(receipt, "unmapped structures omitted");
        } else if !inside {
            warn(receipt, "structure anchor outside playfield");
        }
        if detail {
            report.records.push(json!({
                "section":"structures","line":structure_lines.get(&s.key),"name":s.type_id,
                "owner":s.owner,"x":s.cell.x,"y":s.cell.y,"template":template,
                "authority":if !inside {"outside"} else if template.is_some(){"entity"}else{"none"},
                "presentation":if template.is_some() && inside {"pack"}else{"none"},
                "damage":if template.is_some() && inside {"rules"}else{"none"}
            }));
        }
    }
    if let Some(pack) = raw.overlay {
        let live: BTreeMap<_, _> = loaded
            .objects
            .overlays
            .iter()
            .map(|o| (o.cell, o))
            .collect();
        for (index, id) in pack.into_iter().enumerate().filter(|(_, v)| *v != 255) {
            let c = CellCoord {
                x: (index % 512) as i32,
                y: (index / 512) as i32,
            };
            let item = live.get(&c);
            let name = item
                .and_then(|v| v.name.as_ref())
                .or_else(|| registry.overlays.get(id as usize))
                .map(String::as_str)
                .unwrap_or("unknown");
            let key = name.to_ascii_lowercase();
            report.count("overlay", name);
            let data = raw.overlay_data.as_ref().map(|a| a[index]);
            let entity = item.is_some_and(|o| o.entity_selected.is_some());
            let resource = item.is_some_and(|o| o.tiberium && mapping.resources.contains(&key));
            let blocked = loaded.map.cell(c).is_some_and(|t| t.blocked);
            if is_bridge_overlay(id) {
                report.count("bridge", name);
                if loaded.playable_area_contains(c) {
                    bridge_stamp(id, c, loaded, pack_line)?;
                }
            } else if item.is_some()
                && !entity
                && !resource
                && !registry.scenery.contains_key(&name.to_ascii_uppercase())
            {
                warn(receipt, "unbound overlays retain map projection");
            }
            if detail {
                report.records.push(json!({"section":"overlaypack","line":pack_line,"index":index,"dataLine":data_line,"data":data,"x":c.x,"y":c.y,"name":name,"id":id,
                "authority":if item.is_none(){"outside"}else if is_bridge_overlay(id){"surface"}else if entity{"entity"}else if resource{"tile-resource"}else if blocked{"static"}else{"map"},
                "template":mapping.overlays.get(&key),"damage":if entity{"rules"}else{"none"},
                "blocked":blocked,"land":loaded.map.cell(c).map(|t|t.land_type),"presentation":if resource||entity{"pack"}else{"map"}}));
            }
        }
    }
    Ok(report)
}

pub(super) struct Records {
    terrain: Vec<(CellCoord, String)>,
    overlay: Option<Vec<u8>>,
    overlay_data: Option<Vec<u8>>,
}
impl Records {
    pub(super) fn take(map: &engine_map::native::NativeMap) -> Self {
        Self {
            terrain: map.terrain.clone(),
            overlay: map.overlay.clone(),
            overlay_data: map.overlay_data.clone(),
        }
    }
}

/// VERA resolves indices beyond the theater lookup to ClearTile. Inside the
/// registry only an explicitly obsolete set may have no image. Corrupt TMPs
/// and missing active art still fail the normal material checks.
pub(super) fn normalize_tiles(
    map: &mut engine_map::native::NativeMap,
    theater: &engine_map::theater::Theater,
    control: &[u8],
    source: &impl ArchiveSource,
) -> std::result::Result<Vec<Value>, engine_map::MapError> {
    let mut retired = BTreeSet::new();
    let mut section = None;
    for row in engine_schema::ini_text::lines(&String::from_utf8_lossy(control)) {
        if let Some(name) = row.section() {
            section = name
                .to_ascii_lowercase()
                .strip_prefix("tileset")
                .and_then(|s| s.parse::<usize>().ok());
        } else if let Some((k, v)) = row.pair()
            && k.trim().eq_ignore_ascii_case("setname")
            && v.trim().to_ascii_lowercase().starts_with("obsolete ")
            && let Some(id) = section
            && let Some(range) = theater.tile_set(id)
        {
            retired.extend(range);
        }
    }
    let mut decisions = BTreeMap::new();
    let mut notes = Vec::new();
    for t in &mut map.cells {
        if t.tile < 0 || t.tile == 65535 {
            continue;
        }
        let fallback = if let Some(v) = decisions.get(&t.tile) {
            *v
        } else {
            let id = theater.translate(t.tile)? as usize;
            let fallback = id >= theater.len()
                || (retired.contains(&id)
                    && theater.filename(id).is_some_and(|name| {
                        matches!(source.read(&name, 16 * 1024 * 1024), Ok(None))
                    }));
            decisions.insert(t.tile, fallback);
            fallback
        };
        if fallback {
            notes.push(json!({"section":"isomappack5","x":t.coord.x,"y":t.coord.y,"original":t.tile,"subtile":t.subtile,"resolution":"ClearTile"}));
            t.tile = 65535;
            t.subtile = 0;
        }
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn high_bridge_stamp_requires_ground_but_not_a_second_span() {
        use engine_map::{
            native::MapHeader,
            retail::{RetailObjects, TerrainVisuals},
            theater::Theater,
        };
        let loaded = LoadedMap {
            header: MapHeader {
                theater: "TEMPERATE".into(),
                size: [0, 0, 4, 4],
                local_size: [0, 0, 4, 4],
            },
            visuals: TerrainVisuals {
                theater: Theater::from_ini("test", b"", "tem").unwrap(),
                cells: vec![],
            },
            objects: RetailObjects::default(),
            lighting: None,
            map: engine_map::StaticMap::from_cells_with_playability(
                (0..4)
                    .map(|x| {
                        (
                            CellCoord { x, y: 2 },
                            engine_map::TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: true,
                                edges: 0,
                                land_type: 0,
                            },
                            true,
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        };
        let anchor = CellCoord { x: 3, y: 2 };
        assert!(bridge_stamp(25, anchor, &loaded, 9).is_ok());
        assert!(bridge_stamp(24, anchor, &loaded, 9).is_err());
    }

    #[test]
    fn validate_directed_tubes_without_requiring_reverse_path() {
        let map = engine_map::StaticMap::from_cells(
            (0..=2)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        engine_map::TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 0,
                        },
                    )
                })
                .collect(),
        )
        .unwrap();
        let full = tube("0,0,2,2,0,2,2,-1", &map, 7).unwrap().1;
        let interior = tube("0,0,2,2,0,2,-1", &map, 7).unwrap().1;
        assert_eq!(full, interior);
        assert_eq!(full.transit_ticks, 16);
        assert!(tube("0,0,2,2,0,6,-1", &map, 7).is_err());
        for raw in [
            "0,0,2,3,0,2,-1",
            "0,0,2,0,0,2,-1",
            "0,0,2,2,0,2,2",
            "0,0,2,2,0,9,-1",
        ] {
            assert!(
                tube(raw, &map, 7)
                    .unwrap_err()
                    .to_string()
                    .contains("line 7")
            );
        }
    }
}
