// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Atomic scene envelope. The logical payload is the same VAMAP used by F9.
//! Names remain unbound until the selected room and pack are known.
use super::{
    bundle,
    cncnet::{map::MapParts, pack::Manifest},
};
use engine_map::{
    CellCoord,
    native::{MapHeader, StructureRecord},
    retail::*,
    theater::{Theater, TileMaterial},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};

pub(crate) mod cache;
pub use cache::publish;
const MAGIC: &[u8] = b"VASCENE\n";
pub const LIMIT: u64 = 64 * 1024 * 1024;
pub fn native(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// Capture author inputs by map content, independent of room and map filename.
#[derive(Default)]
pub struct Layers {
    pub registry: String,
    pub patch: String,
    pub key: String,
}
impl Layers {
    pub fn read(pack: Option<&Path>, hash: &str) -> io::Result<Self> {
        let Some(root) = pack else {
            return Ok(Self::default());
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad("invalid source hash"));
        }
        let file = |path: &Path| -> io::Result<String> {
            match super::cncnet::bounded_read(path, 4 * 1024 * 1024) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
                other => String::from_utf8(other?).map_err(|_| bad("map layer requires UTF-8")),
            }
        };
        let registry = file(&root.join("tiles.ini"))?;
        let patch = file(&root.join("maps").join(format!("{hash}.ini")))?;
        let key = digest(
            format!(
                "{}:{}",
                digest(registry.as_bytes()),
                digest(patch.as_bytes())
            )
            .as_bytes(),
        );
        Ok(Self {
            registry,
            patch,
            key,
        })
    }
}

/// Offline terrain-to-portal mapping. Offsets are in map cells.
#[derive(Clone, Debug)]
pub struct PortalMapping {
    pub cover: String,
    pub subtile: u8,
    pub inward: [i32; 2],
    pub max_approach: u8,
}

/// Read only pack mappings. Do not resolve country, house or template IDs here.
pub struct Mapping {
    pub fingerprint: String,
    pub projection: ProjectionOptions,
    pub portals: BTreeMap<String, PortalMapping>,
    pub structures: BTreeMap<String, String>,
    pub terrain: BTreeMap<String, String>,
    pub resources: BTreeSet<String>,
    pub overlays: BTreeMap<String, String>,
}
pub fn mapping(dir: Option<&Path>) -> io::Result<Mapping> {
    let mut m = Mapping {
        fingerprint: String::new(),
        projection: Default::default(),
        portals: BTreeMap::new(),
        structures: BTreeMap::new(),
        terrain: BTreeMap::new(),
        resources: BTreeSet::new(),
        overlays: BTreeMap::new(),
    };
    if let Some(path) = dir {
        m.fingerprint = digest(&super::cncnet::bounded_read(
            &path.join("skirmish.ini"),
            4 * 1024 * 1024,
        )?);
        if let Some(config) = Manifest::read(path, 0)?.retail {
            m.projection = config.projection();
            // A playable anchor can have a footprint that extends into the map border.
            m.projection.retain_outside_playable = true;
            m.portals = config.portals;
            m.structures = config.structures;
            m.terrain = config.trees;
            m.resources = config
                .ore_overlays
                .into_iter()
                .chain(config.gem_overlays)
                .collect();
            m.overlays = config
                .walls
                .into_iter()
                .map(|(k, v)| (k, v.template))
                .chain(config.crates.into_iter().map(|(k, v)| (k, v.template)))
                .collect();
        }
    }
    Ok(m)
}
#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub layers: String,
    pub source: String,
    pub mapping: String,
    pub dependencies: BTreeMap<String, Option<String>>,
    pub warnings: BTreeMap<String, usize>,
}
type Material = (String, String, bool, u32, Option<u32>);
type Tile = (i32, i32, u32, u8, Option<u8>);
type Overlay = (
    i32,
    i32,
    u8,
    Option<String>,
    Option<u8>,
    bool,
    bool,
    bool,
    u8,
);
type Structure = (String, String, String, i32, i32, i32, u8);
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    receipt: Receipt,
    theater: String,
    size: [i32; 4],
    local: [i32; 4],
    extension: String,
    materials: Vec<Material>,
    biomes: Vec<(i32, i32, String)>,
    lighting: Option<[f32; 6]>,
    tiles: Vec<Tile>,
    terrain: Vec<(i32, i32, String, bool)>,
    overlays: Vec<Overlay>,
    structures: Vec<Structure>,
    starts: Vec<(usize, i32, i32)>,
    player_limit: usize,
    supports_standard: bool,
    typed_layer: String,
}
pub struct Scene {
    pub loaded: LoadedMap,
    pub parts: MapParts,
    pub receipt: Receipt,
}
impl Scene {
    pub fn encode(self) -> io::Result<Vec<u8>> {
        let LoadedMap {
            map,
            header,
            objects,
            visuals,
            lighting,
        } = self.loaded;
        let mut index = BTreeMap::new();
        let mut materials = Vec::new();
        let mut tiles = Vec::with_capacity(visuals.cells.len());
        for t in visuals.cells {
            let id = *index
                .entry(t.tile_index)
                .or_insert_with(|| materials.len() as u32);
            if id as usize == materials.len() {
                let art = visuals
                    .theater
                    .material(t.tile_index as usize)
                    .ok_or_else(|| bad("missing material"))?;
                materials.push((
                    art.image.clone(),
                    art.palette.clone(),
                    art.variants,
                    art.seed,
                    art.shadow,
                ));
            }
            tiles.push((t.coord.x, t.coord.y, id, t.subtile, t.ramp));
        }
        let m = Metadata {
            receipt: self.receipt,
            theater: header.theater,
            size: header.size,
            local: header.local_size,
            extension: visuals.theater.extension().into(),
            materials,
            biomes: visuals
                .theater
                .biomes
                .into_iter()
                .map(|(c, name)| (c.x, c.y, name))
                .collect(),
            tiles,
            lighting: lighting
                .map(|l| [l.ambient, l.rgb[0], l.rgb[1], l.rgb[2], l.ground, l.level]),
            terrain: objects
                .terrain
                .into_iter()
                .map(|o| (o.cell.x, o.cell.y, o.name, o.entity_selected))
                .collect(),
            overlays: objects
                .overlays
                .into_iter()
                .map(|o| {
                    (
                        o.cell.x,
                        o.cell.y,
                        o.id,
                        o.name,
                        o.data,
                        o.wall,
                        o.tiberium,
                        o.crate_type,
                        match o.entity_selected {
                            None => 0,
                            Some(OverlayEntityKind::Wall) => 1,
                            Some(OverlayEntityKind::Crate) => 2,
                            Some(OverlayEntityKind::AuthoredPickup) => 3,
                        },
                    )
                })
                .collect(),
            structures: objects
                .structures
                .into_iter()
                .map(|o| {
                    (
                        o.key, o.owner, o.type_id, o.health, o.cell.x, o.cell.y, o.facing,
                    )
                })
                .collect(),
            starts: self
                .parts
                .starts
                .into_iter()
                .map(|(i, c)| (i, c.x, c.y))
                .collect(),
            player_limit: self.parts.player_limit,
            supports_standard: self.parts.supports_standard,
            typed_layer: self.parts.typed_layer,
        };
        let logic = bundle::encode_map(&map)?;
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&[0; 32]);
        out.extend_from_slice(&(logic.len() as u32).to_le_bytes());
        out.extend_from_slice(&logic);
        serde_json::to_writer(&mut out, &m)?;
        if out.len() as u64 > LIMIT {
            return Err(bad("oversize Atomic scene"));
        }
        let sum = Sha256::digest(&out[40..]);
        out[8..40].copy_from_slice(&sum);
        Ok(out)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() < 44
            || bytes.len() as u64 > LIMIT
            || !native(bytes)
            || Sha256::digest(&bytes[40..])[..] != bytes[8..40]
        {
            return Err(bad("corrupt Atomic scene"));
        }
        let n = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
        if n > bytes.len() - 44 {
            return Err(bad("truncated VAMAP"));
        }
        let map = bundle::decode_map(&bytes[44..44 + n])?;
        let m: Metadata = serde_json::from_slice(&bytes[44 + n..])?;
        let mut theater = Theater::from_materials(
            &m.extension,
            m.materials
                .into_iter()
                .map(|(image, palette, variants, seed, shadow)| TileMaterial {
                    image,
                    palette,
                    variants,
                    seed,
                    shadow,
                })
                .collect(),
        )
        .map_err(io::Error::other)?;
        let mut profiles = BTreeSet::new();
        for (x, y, name) in m.biomes {
            let coord = CellCoord { x, y };
            profiles.insert(name.clone());
            if name.is_empty()
                || name.len() > 63
                || profiles.len() > 32
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                || map.is_playable(coord) != Some(true)
                || theater.biomes.insert(coord, name).is_some()
            {
                return Err(bad("invalid biome anchor"));
            }
        }
        if !(1..=engine_sim::MAX_PLAYERS as usize).contains(&m.player_limit)
            || m.receipt.dependencies.len() > 65536
            || m.theater.is_empty()
            || m.theater.len() > 63
            || !m
                .theater
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(bad("invalid map header"));
        }
        let mut starts = BTreeMap::new();
        let mut occupied = BTreeSet::new();
        for (i, x, y) in m.starts {
            let c = CellCoord { x, y };
            if i >= m.player_limit
                || starts.insert(i, c).is_some()
                || !occupied.insert(c)
                || map.is_playable(c) != Some(true)
            {
                return Err(io::Error::other(format!(
                    "invalid or conflicting start {i} ({x},{y})"
                )));
            }
        }
        let mut cells = Vec::with_capacity(m.tiles.len());
        let mut seen = BTreeSet::new();
        for (x, y, tile_index, subtile, ramp) in m.tiles {
            let coord = CellCoord { x, y };
            if map.is_playable(coord) != Some(true)
                || !seen.insert(coord)
                || theater.material(tile_index as usize).is_none()
            {
                return Err(bad("invalid, duplicate or unresolved material cell"));
            }
            cells.push(TerrainVisualCell {
                coord,
                tile_index,
                subtile,
                ramp,
            });
        }
        if cells.len()
            != map
                .cells()
                .filter(|(c, _)| map.is_playable(*c) == Some(true))
                .count()
        {
            return Err(bad("incomplete terrain visuals"));
        }
        cells.sort_unstable_by_key(|t| t.coord);
        let mut objects = RetailObjects::default();
        for (x, y, name, entity_selected) in m.terrain {
            let cell = CellCoord { x, y };
            if !seen.contains(&cell) || name.is_empty() {
                return Err(bad("invalid terrain placement"));
            }
            objects.terrain.push(TerrainRecord {
                cell,
                name,
                entity_selected,
            });
        }
        for (x, y, id, name, data, wall, tiberium, crate_type, kind) in m.overlays {
            let cell = CellCoord { x, y };
            if !seen.contains(&cell) {
                return Err(bad("invalid overlay placement"));
            }
            let entity_selected = match kind {
                0 => None,
                1 if wall => Some(OverlayEntityKind::Wall),
                2 if crate_type => Some(OverlayEntityKind::Crate),
                3 if crate_type => Some(OverlayEntityKind::AuthoredPickup),
                _ => return Err(bad("invalid overlay authority")),
            };
            objects.overlays.push(OverlayRecord {
                cell,
                id,
                name,
                data,
                wall,
                tiberium,
                crate_type,
                entity_selected,
            });
        }
        objects.structures = m
            .structures
            .into_iter()
            .map(
                |(key, owner, type_id, health, x, y, facing)| StructureRecord {
                    key,
                    owner,
                    type_id,
                    health,
                    cell: CellCoord { x, y },
                    facing,
                },
            )
            .collect();
        let loaded = LoadedMap {
            map,
            visuals: TerrainVisuals { theater, cells },
            header: MapHeader {
                theater: m.theater,
                size: m.size,
                local_size: m.local,
            },
            objects,
            lighting: m
                .lighting
                .map(|[ambient, r, g, b, ground, level]| MapLighting {
                    ambient,
                    rgb: [r, g, b],
                    ground,
                    level,
                }),
        };
        Ok(Self {
            loaded,
            parts: MapParts {
                starts,
                player_limit: m.player_limit,
                supports_standard: m.supports_standard,
                typed_layer: m.typed_layer,
            },
            receipt: m.receipt,
        })
    }
}

/// A one-player probe for offline reports only. Real matches always bind
/// again from the actual room, never from this validation session.
pub struct LaunchCheck {
    dir: std::path::PathBuf,
    standard: super::cncnet::pack::Pack,
}
impl LaunchCheck {
    pub fn open(dir: &Path) -> io::Result<Self> {
        Ok(Self {
            dir: dir.to_owned(),
            standard: super::cncnet::pack::Pack::read(dir, "", 1)?,
        })
    }
    pub fn base_rules(&self) -> &engine_schema::Compilation {
        &self.standard.compiled
    }

    pub fn check(&self, scene: Scene) -> Result<(), Box<dyn std::error::Error>> {
        let mut config = super::cncnet::parse("[Settings]\nUnitCount=0\n", "")?;
        let pack = if scene.parts.typed_layer.trim().is_empty() {
            self.standard.clone()
        } else {
            super::cncnet::pack::Pack::read(&self.dir, &scene.parts.typed_layer, 1)?
        };
        pack.assign_sides(&mut config);
        super::session::ScenarioSession::from_spawn_pack(
            scene.loaded,
            &config,
            &scene.parts,
            pack,
        )?;
        Ok(())
    }
}
