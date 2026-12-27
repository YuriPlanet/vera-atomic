// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve selected native map records against the authored rules and scene.
use super::*;
use crate::damage_stages::health_from_stage;
use engine_map::retail::{LoadedMap, OverlayEntityKind};
use engine_schema::{Compilation, RuleKind, TileResourceId};
use engine_sim::{InitialEntitySpawn, InitialScene, InitialTileResource};
use std::collections::BTreeMap;

#[derive(Clone)]
enum RetailSpawnKind {
    Terrain,
    Crate,
    Wall { stage: u32, levels: u32 },
    Structure(i32),
}
#[derive(Clone)]
struct Object {
    cell: CellCoord,
    template: String,
    house: u32,
    facing: u16,
    kind: RetailSpawnKind,
}

pub(crate) struct RetailPlan {
    ore: Vec<(CellCoord, i64)>,
    gems: Vec<(CellCoord, i64)>,
    objects: Vec<Object>,
    outside_structure_sources: Vec<(String, CellCoord)>,
    wall_stages: Vec<(String, u32)>,
}

impl RetailPlan {
    pub(crate) fn new(
        imported: &LoadedMap,
        scene: &crate::app::scenario::scene::SceneFile,
    ) -> Result<Self, Box<dyn Error>> {
        let config = scene
            .retail()
            .ok_or_else(|| io::Error::other("scene has no [Retail] mapping"))?;
        Self::from_config(imported, config, false)
    }

    pub(crate) fn from_config(
        imported: &LoadedMap,
        config: &crate::app::scenario::scene::retail::RetailConfig,
        standard_match: bool,
    ) -> Result<Self, Box<dyn Error>> {
        if config.ore_resource == config.gem_resource {
            return Err(io::Error::other("retail ore and gem resources must be distinct").into());
        }
        let mut ore = Vec::new();
        let mut gems = Vec::new();
        let mut objects = Vec::new();
        let mut outside_structure_sources = Vec::new();
        for overlay in &imported.objects.overlays {
            // Match supply replaces imported crates. Explicit native pickups are independent.
            if standard_match && overlay.entity_selected == Some(OverlayEntityKind::Crate) {
                continue;
            }
            let Some(name) = &overlay.name else {
                if overlay.entity_selected.is_some() {
                    return Err(io::Error::other("selected overlay has no native name").into());
                }
                continue;
            };
            let key = name.to_ascii_lowercase();
            let ore_selected = overlay.tiberium && config.ore_overlays.contains(&key);
            let gem_selected = overlay.tiberium && config.gem_overlays.contains(&key);
            if (ore_selected && gem_selected)
                || (overlay.entity_selected.is_some() && (ore_selected || gem_selected))
            {
                return Err(io::Error::other(format!(
                    "retail overlay {name} at ({},{}) maps to multiple authorities",
                    overlay.cell.x, overlay.cell.y
                ))
                .into());
            }
            let density = |fallback| {
                config
                    .density_levels
                    .zip(overlay.data)
                    .map_or(fallback, |(levels, data)| (i64::from(data) + 1).min(levels))
            };
            if ore_selected {
                ore.push((overlay.cell, density(config.ore_amount)));
            } else if gem_selected {
                gems.push((overlay.cell, density(config.gem_amount)));
            }
            if overlay.entity_selected == Some(OverlayEntityKind::Wall) {
                if !overlay.wall {
                    return Err(
                        io::Error::other(format!("selected overlay {name} is not a wall")).into(),
                    );
                }
                let mapping = config.walls.get(&key).ok_or_else(|| {
                    io::Error::other(format!("selected wall {name} has no mapping"))
                })?;
                let stage = overlay.wall_damage_stage().map_or(0, |stage| stage.0);
                objects.push(Object {
                    cell: overlay.cell,
                    template: mapping.template.clone(),
                    house: config.neutral_house,
                    facing: 0,
                    kind: RetailSpawnKind::Wall {
                        stage: u32::from(stage),
                        levels: mapping.damage_levels,
                    },
                });
            }
            if matches!(
                overlay.entity_selected,
                Some(OverlayEntityKind::Crate | OverlayEntityKind::AuthoredPickup)
            ) {
                if !overlay.crate_type {
                    return Err(io::Error::other(format!(
                        "selected overlay {name} is not a crate"
                    ))
                    .into());
                }
                let mapping = config.crates.get(&key).ok_or_else(|| {
                    io::Error::other(format!("selected crate {name} has no mapping"))
                })?;
                let terrain = imported
                    .map
                    .cell(overlay.cell)
                    .ok_or_else(|| io::Error::other("selected crate lies outside the map"))?;
                use crate::app::scenario::scene::retail::CrateSurface;
                let is_water = terrain.land_type == 3;
                if mapping.surface != CrateSurface::Tile
                    && is_water != (mapping.surface == CrateSurface::Water)
                {
                    return Err(io::Error::other(format!(
                        "crate {name} surface does not match its cell"
                    ))
                    .into());
                }
                objects.push(Object {
                    cell: overlay.cell,
                    template: mapping.template.clone(),
                    house: config.neutral_house,
                    facing: 0,
                    kind: RetailSpawnKind::Crate,
                });
            }
        }
        for terrain in &imported.objects.terrain {
            if terrain.entity_selected {
                let template = config
                    .trees
                    .get(&terrain.name.to_ascii_lowercase())
                    .ok_or_else(|| {
                        io::Error::other(format!(
                            "selected terrain {} has no mapping",
                            terrain.name
                        ))
                    })?;
                objects.push(Object {
                    cell: terrain.cell,
                    template: template.clone(),
                    house: config.neutral_house,
                    facing: 0,
                    kind: RetailSpawnKind::Terrain,
                });
            }
        }
        for structure in &imported.objects.structures {
            // Authored ruins at zero health have no living entity or lease.
            if structure.health == 0 {
                continue;
            }
            if let Some(template) = config
                .structures
                .get(&structure.type_id.to_ascii_lowercase())
            {
                let outside = imported.map.is_playable(structure.cell).map_or_else(
                    || !imported.playable_area_contains(structure.cell),
                    |inside| !inside,
                );
                if outside {
                    outside_structure_sources.push((template.clone(), structure.cell));
                    if imported.map.retains_outside_playable() {
                        continue;
                    }
                }
                let house = match config.owners.get(&structure.owner.to_ascii_lowercase()) {
                    Some(house) => *house,
                    None if standard_match => config.neutral_house,
                    None => {
                        return Err(io::Error::other(format!(
                            "unmapped structure owner {}",
                            structure.owner
                        ))
                        .into());
                    }
                };
                objects.push(Object {
                    cell: structure.cell,
                    template: template.clone(),
                    house,
                    facing: u16::from(structure.facing)
                        .wrapping_mul(256)
                        .wrapping_add(40960),
                    kind: RetailSpawnKind::Structure(structure.health.min(256)),
                });
            }
        }
        ore.sort_unstable_by_key(|(c, _)| (c.y, c.x));
        gems.sort_unstable_by_key(|(c, _)| (c.y, c.x));
        objects.sort_by_key(|o| (o.cell.y, o.cell.x));
        Ok(Self {
            ore,
            gems,
            objects,
            outside_structure_sources,
            wall_stages: config
                .walls
                .values()
                .map(|wall| (wall.template.clone(), wall.damage_levels))
                .collect(),
        })
    }

    /// Resolve mapped structure footprints using the same compiled entity templates as simulation.
    /// If a map is supplied, keep existing cells whose effective blockage can change.
    pub(crate) fn outside_structure_cells(
        &self,
        rules: &engine_schema::Rules,
        symbols: &engine_schema::Symbols,
        map: Option<&StaticMap>,
    ) -> io::Result<Vec<CellCoord>> {
        let mut cells = BTreeSet::new();
        for (name, anchor) in &self.outside_structure_sources {
            let template = symbols
                .template(name)
                .ok_or_else(|| io::Error::other(format!("unknown retail template {name}")))?;
            let definition = &rules.templates()[template.0 as usize];
            if definition.occupancy == engine_schema::CellOccupancy::NonExclusive {
                continue;
            }
            let footprint: &[(i32, i32)] = if definition.footprint.is_empty() {
                &[(0, 0)]
            } else {
                &definition.footprint
            };
            for &(dx, dy) in footprint {
                if let (Some(x), Some(y)) = (anchor.x.checked_add(dx), anchor.y.checked_add(dy)) {
                    let cell = CellCoord { x, y };
                    if map.is_none_or(|map| {
                        map.cell(cell).is_some_and(|terrain| !terrain.blocked)
                            || map.clipped_structure_only(cell)
                    }) {
                        cells.insert(cell);
                    }
                }
            }
        }
        Ok(cells.into_iter().collect())
    }

    /// Initial map objects, independent of the local player's discovered cells.
    #[cfg(feature = "window")]
    pub(crate) fn object_templates(&self) -> impl Iterator<Item = (&str, CellCoord)> {
        self.objects.iter().map(|o| (o.template.as_str(), o.cell))
    }

    pub(crate) fn damage_stages(
        &self,
        symbols: &engine_schema::Symbols,
    ) -> io::Result<Vec<(u32, u32)>> {
        let mut stages = BTreeMap::new();
        for (template, levels) in &self.wall_stages {
            let id = symbols
                .template(template)
                .ok_or_else(|| io::Error::other(format!("unknown retail template {template}")))?;
            if stages
                .insert(id.0, *levels)
                .is_some_and(|previous| previous != *levels)
            {
                return Err(io::Error::other(format!(
                    "conflicting damage levels for {}",
                    template
                )));
            }
        }
        Ok(stages.into_iter().collect())
    }

    pub(crate) fn resolve(
        &self,
        config: &crate::app::scenario::scene::retail::RetailConfig,
        compiled: &Compilation,
    ) -> io::Result<InitialScene> {
        let resource = |name: &str| {
            compiled
                .symbols
                .iter()
                .find(|s| s.kind == RuleKind::TileResource && s.name == name)
                .map(|s| TileResourceId(s.id))
                .ok_or_else(|| io::Error::other(format!("unknown tile resource {name}")))
        };
        let ore = resource(&config.ore_resource)?;
        let gems = resource(&config.gem_resource)?;
        let mut initial = InitialScene {
            fog_mode: None,
            replace_resource_cells: vec![ore, gems],
            resources: Vec::new(),
            spawns: Vec::new(),
        };
        initial
            .resources
            .extend(self.ore.iter().map(|&(cell, amount)| InitialTileResource {
                cell,
                resource: ore,
                amount,
            }));
        initial
            .resources
            .extend(self.gems.iter().map(|&(cell, amount)| InitialTileResource {
                cell,
                resource: gems,
                amount,
            }));
        // Retail maps can place props underneath foundations. Reserve all structure
        // cells first so source order cannot change which entity gets the lease.
        let mut foundations = BTreeSet::new();
        for object in &self.objects {
            if !matches!(object.kind, RetailSpawnKind::Structure(_)) {
                continue;
            }
            let Some(id) = compiled.symbols.template(&object.template) else {
                continue;
            };
            let def = &compiled.rules.templates()[id.0 as usize];
            if def.occupancy == engine_schema::CellOccupancy::NonExclusive {
                continue;
            }
            if def.footprint.is_empty() {
                foundations.insert(object.cell);
            }
            for &(dx, dy) in &def.footprint {
                if let (Some(x), Some(y)) =
                    (object.cell.x.checked_add(dx), object.cell.y.checked_add(dy))
                {
                    foundations.insert(CellCoord { x, y });
                }
            }
        }
        for object in &self.objects {
            if matches!(object.kind, RetailSpawnKind::Terrain) && foundations.contains(&object.cell)
            {
                continue;
            }
            let template = compiled.symbols.template(&object.template).ok_or_else(|| {
                io::Error::other(format!("unknown retail template {}", object.template))
            })?;
            let definition = &compiled.rules.templates()[template.0 as usize];
            if matches!(object.kind, RetailSpawnKind::Crate)
                != (definition.occupancy == engine_schema::CellOccupancy::NonExclusive)
                && !matches!(object.kind, RetailSpawnKind::Structure(_))
            {
                return Err(io::Error::other(format!(
                    "retail template {} has incompatible cell occupancy",
                    object.template
                )));
            }
            if matches!(
                object.kind,
                RetailSpawnKind::Terrain | RetailSpawnKind::Wall { .. } | RetailSpawnKind::Crate
            ) && definition.locomotor.is_some_and(|id| {
                compiled
                    .rules
                    .locomotors
                    .get(id.0 as usize)
                    .is_some_and(|locomotor| {
                        matches!(
                            locomotor.mode,
                            Some(
                                engine_schema::LocomotorMode::Flight
                                    | engine_schema::LocomotorMode::Ballistic
                            )
                        )
                    })
            }) {
                return Err(io::Error::other(format!(
                    "retail wall, terrain or crate template {} must occupy ground",
                    object.template
                )));
            }
            let max = definition.max_hp;
            let health_override = match object.kind {
                RetailSpawnKind::Terrain | RetailSpawnKind::Crate => None,
                RetailSpawnKind::Wall { stage, levels } => Some(
                    health_from_stage(
                        max.ok_or_else(|| io::Error::other("wall template requires vitality"))?,
                        levels,
                        stage,
                    )
                    .ok_or_else(|| {
                        io::Error::other(format!(
                            "unrepresentable wall damage stage {stage}/{levels}"
                        ))
                    })?,
                ),
                RetailSpawnKind::Structure(256) if max.is_none() => None,
                RetailSpawnKind::Structure(fraction) => {
                    if !(1..=256).contains(&fraction) {
                        return Err(io::Error::other(format!(
                            "structure {} invalid health {}",
                            object.template, fraction
                        )));
                    }
                    let max = max
                        .ok_or_else(|| io::Error::other("structure template requires vitality"))?;
                    let hp = (i128::from(max) * i128::from(fraction) / 256).max(1);
                    Some(
                        i64::try_from(hp)
                            .map_err(|_| io::Error::other("structure health overflow"))?,
                    )
                }
            };
            initial.spawns.push(InitialEntitySpawn {
                surface_id: 0,
                cell: object.cell,
                template,
                house: HouseId(object.house),
                facing: object.facing,
                health_override,
            });
        }
        Ok(initial)
    }
}

pub(crate) fn neutral_marker(
    config: &crate::app::scenario::scene::retail::RetailConfig,
    compiled: &Compilation,
    position: Position,
) -> io::Result<Command> {
    let template = compiled
        .symbols
        .template(&config.neutral_template)
        .ok_or_else(|| io::Error::other("unknown retail neutral marker template"))?;
    let marker = &compiled.rules.templates()[template.0 as usize];
    if !marker.blueprint || marker.footprint.as_slice() != [(0, 0)] {
        return Err(io::Error::other(
            "retail neutral marker must be a single-cell blueprint",
        ));
    }
    Ok(Command::Spawn {
        template,
        house: HouseId(config.neutral_house),
        position,
    })
}

impl ScenarioSession {
    pub fn from_retail_scene(
        imported: LoadedMap,
        layer: Option<&RuleLayerFile>,
        scene: &crate::app::scenario::scene::SceneFile,
    ) -> Result<Self, Box<dyn Error>> {
        let plan = Arc::new(RetailPlan::new(&imported, scene)?);
        let compiled = compile_scenario_rules(layer)?;
        Self::from_retail_plan(Arc::new(imported.map), plan, compiled, scene)
    }
    pub(crate) fn from_retail_plan(
        map: Arc<StaticMap>,
        plan: Arc<RetailPlan>,
        compiled: Compilation,
        scene: &crate::app::scenario::scene::SceneFile,
    ) -> Result<Self, Box<dyn Error>> {
        let map = scene.apply_terrain(map)?;
        let config = scene
            .retail()
            .ok_or_else(|| io::Error::other("scene has no [Retail] mapping"))?;
        let (houses, mut setup) = scene.assemble(&map, &compiled.symbols, &compiled.rules)?;
        let position = setup
            .iter()
            .find_map(|command| match command {
                Command::Spawn { position, .. } | Command::SpawnOnSurface { position, .. } => {
                    Some(*position)
                }
                _ => None,
            })
            .ok_or_else(|| io::Error::other("retail scene requires a player spawn anchor"))?;
        if setup.iter().any(|command| matches!(command, Command::Spawn { house, .. } | Command::SpawnOnSurface { house, .. } if house.0 == config.neutral_house)) { return Err(io::Error::other("retail neutral house must not own player spawns").into()); }
        setup.push(neutral_marker(config, &compiled, position)?);
        plan.damage_stages(&compiled.symbols)?;
        let initial = plan.resolve(config, &compiled)?;
        Ok(Self {
            host: SessionHost::new_shared_with_scene(map, compiled, houses, initial, setup)?,
            #[cfg(feature = "window")]
            retail_plan: Some(plan),
            waypoints: [(0, 0); 3],
        })
    }
}

#[cfg(test)]
mod oil_tests;
#[cfg(test)]
pub(super) mod tests;
