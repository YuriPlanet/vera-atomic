// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded application-owned scenario setup, separate from gameplay rules.
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};

use crate::ini::{self, Section, required};
use engine_map::{CellCoord, StaticMap};
use engine_math::SimFixed;
use engine_schema::{CellOccupancy, Rules, Symbols};
use engine_sim::{Command, HouseId, HouseSetup, MAX_ENTITIES, MAX_PLAYERS, Position};

const MAX_SCENE_BYTES: usize = 4 * 1024 * 1024;

pub(crate) mod retail;
mod terrain;

#[derive(Clone, Debug)]
struct Spawn {
    line: usize,
    name: String,
    template: String,
    house: u32,
    cell: CellCoord,
    surface_id: u16,
}

/// A parsed scene preserves spawn declaration order; rules and map are resolved at assembly.
#[derive(Clone, Debug)]
pub struct SceneFile {
    source: String,
    houses: Vec<HouseSetup>,
    balances: BTreeMap<(u32, String), (usize, i64)>,
    spawns: Vec<Spawn>,
    terrain: Vec<terrain::TerrainOverride>,
    retail: Option<retail::RetailConfig>,
}

fn invalid(source: &str, section: &str, line: usize, message: &str) -> io::Error {
    ini::diagnostic(source, section, line, message).into()
}

fn number(value: &str, source: &str, section: &str, line: usize, key: &str) -> io::Result<u32> {
    value
        .parse()
        .map_err(|_| invalid(source, section, line, &format!("invalid {key}")))
}

pub(crate) fn initial_house_delta(
    def: &engine_schema::CounterDef,
    value: i64,
) -> Result<i64, &'static str> {
    if def.scope != engine_schema::Scope::House || !(def.min..=def.max).contains(&value) {
        return Err("requires a House counter and a value within its bounds");
    }
    value
        .checked_sub(def.initial)
        .ok_or("initial counter delta overflow")
}

impl SceneFile {
    pub fn read(path: &Path) -> io::Result<Self> {
        Self::parse(&path.to_string_lossy(), &ini::read(path, MAX_SCENE_BYTES)?)
    }

    pub fn parse(source: &str, text: &str) -> io::Result<Self> {
        if text.len() > MAX_SCENE_BYTES {
            return Err(invalid(source, "", 0, "scene exceeds byte limit"));
        }
        let sections = ini::sections(
            source,
            text,
            MAX_ENTITIES + MAX_PLAYERS as usize + 512 * 512 + 1,
        )?;
        let mut houses = BTreeMap::new();
        let mut balances = BTreeMap::new();
        let mut spawns = Vec::new();
        let mut terrain = Vec::new();
        let mut retail = None;
        let mut retail_mappings = Vec::new();
        for Section {
            name: section,
            line,
            mut fields,
        } in sections
        {
            if section == "Retail" {
                retail = Some(retail::RetailConfig::parse(source, line, &mut fields)?);
            } else if [
                "RetailWall:",
                "RetailCrate:",
                "RetailTerrain:",
                "RetailStructure:",
                "RetailOwner:",
                "RetailPortal:",
            ]
            .iter()
            .any(|prefix| section.starts_with(prefix))
            {
                retail_mappings.push((section, line, fields));
                continue;
            } else if let Some(name) = section.strip_prefix("TerrainCell:") {
                terrain.push(terrain::TerrainOverride::parse(
                    source,
                    &section,
                    name,
                    line,
                    &mut fields,
                )?);
            } else if let Some(name) = section.strip_prefix("House:") {
                let id = number(name, source, &section, line, "House ID")?;
                if id >= MAX_PLAYERS || name != id.to_string() {
                    return Err(invalid(
                        source,
                        &section,
                        line,
                        "House ID must be canonical 0..31",
                    ));
                }
                let side = number(
                    &required(&mut fields, source, &section, line, "Side")?,
                    source,
                    &section,
                    line,
                    "Side",
                )?;
                let alliance = number(
                    &required(&mut fields, source, &section, line, "Alliance")?,
                    source,
                    &section,
                    line,
                    "Alliance",
                )?;
                for (key, (at, value)) in std::mem::take(&mut fields) {
                    let counter = key
                        .strip_prefix("Counter.")
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| {
                            invalid(source, &section, at, &format!("unknown field {key}"))
                        })?;
                    let amount = value
                        .parse()
                        .map_err(|_| invalid(source, &section, at, &format!("invalid {key}")))?;
                    balances.insert((id, counter.to_owned()), (at, amount));
                }
                houses.insert(id, HouseSetup { side, alliance });
            } else if let Some(name) = section.strip_prefix("Spawn:") {
                if name.is_empty() {
                    return Err(invalid(source, &section, line, "empty Spawn name"));
                }
                if spawns.len() >= MAX_ENTITIES {
                    return Err(invalid(source, &section, line, "spawn count exceeds limit"));
                }
                let template = required(&mut fields, source, &section, line, "Template")?;
                let house = number(
                    &required(&mut fields, source, &section, line, "House")?,
                    source,
                    &section,
                    line,
                    "House",
                )?;
                let coords = required(&mut fields, source, &section, line, "Cell")?;
                let (x, y) = coords
                    .split_once(',')
                    .ok_or_else(|| invalid(source, &section, line, "Cell must be x,y"))?;
                let cell = CellCoord {
                    x: x.trim()
                        .parse()
                        .map_err(|_| invalid(source, &section, line, "invalid Cell x"))?,
                    y: y.trim()
                        .parse()
                        .map_err(|_| invalid(source, &section, line, "invalid Cell y"))?,
                };
                let surface_id = match fields.remove("SurfaceId") {
                    Some((at, value)) => value
                        .parse::<u16>()
                        .map_err(|_| invalid(source, &section, at, "invalid SurfaceId"))?,
                    None => 0,
                };
                spawns.push(Spawn {
                    line,
                    name: name.to_owned(),
                    template,
                    house,
                    cell,
                    surface_id,
                });
            } else {
                return Err(invalid(
                    source,
                    &section,
                    line,
                    "expected Retail, TerrainCell, House or Spawn section",
                ));
            }
            if let Some((key, (at, _))) = fields.into_iter().next() {
                return Err(invalid(
                    source,
                    &section,
                    at,
                    &format!("unknown field {key}"),
                ));
            }
        }
        if houses.is_empty() || houses.keys().copied().ne(0..houses.len() as u32) {
            return Err(invalid(
                source,
                "House",
                0,
                "House IDs must be contiguous from 0",
            ));
        }
        let mut terrain_cells = BTreeSet::new();
        for item in &terrain {
            if !terrain_cells.insert(item.cell) {
                return Err(invalid(
                    source,
                    &item.section,
                    item.line,
                    "duplicate terrain cell",
                ));
            }
        }
        if let Some(spawn) = spawns
            .iter()
            .find(|spawn| spawn.house as usize >= houses.len())
        {
            return Err(invalid(
                source,
                &format!("Spawn:{}", spawn.name),
                spawn.line,
                "unknown House",
            ));
        }
        if !retail_mappings.is_empty() {
            let config = retail
                .as_mut()
                .ok_or_else(|| invalid(source, "Retail", 0, "retail mappings require [Retail]"))?;
            for (section, line, mut fields) in retail_mappings {
                config.mapping(source, &section, line, &mut fields)?;
                if let Some((key, (at, _))) = fields.into_iter().next() {
                    return Err(invalid(
                        source,
                        &section,
                        at,
                        &format!("unknown field {key}"),
                    ));
                }
            }
        }
        if let Some(config) = &retail
            && config.neutral_house as usize >= houses.len()
        {
            return Err(invalid(
                source,
                "Retail",
                0,
                "retail requires an existing neutral House",
            ));
        }
        if let Some(config) = &retail
            && config
                .owners
                .values()
                .any(|house| *house as usize >= houses.len())
        {
            return Err(invalid(source, "RetailOwner", 0, "unknown House"));
        }
        Ok(Self {
            source: source.to_owned(),
            houses: houses.into_values().collect(),
            balances,
            spawns,
            terrain,
            retail,
        })
    }

    pub(crate) fn retail(&self) -> Option<&retail::RetailConfig> {
        self.retail.as_ref()
    }

    pub(crate) fn apply_terrain(
        &self,
        map: std::sync::Arc<StaticMap>,
    ) -> io::Result<std::sync::Arc<StaticMap>> {
        if self.terrain.is_empty() {
            return Ok(map);
        }
        for item in &self.terrain {
            if map.cell(item.cell).is_none() {
                return Err(invalid(
                    &self.source,
                    &item.section,
                    item.line,
                    "terrain override cell is absent",
                ));
            }
        }
        let overrides: Vec<_> = self
            .terrain
            .iter()
            .map(|item| (item.cell, item.height, item.ramp))
            .collect();
        Ok(std::sync::Arc::new(
            (*map)
                .clone()
                .with_terrain_overrides(&overrides)
                .map_err(io::Error::other)?,
        ))
    }

    pub fn assemble(
        &self,
        map: &StaticMap,
        symbols: &Symbols,
        rules: &Rules,
    ) -> io::Result<(Vec<HouseSetup>, Vec<Command>)> {
        let mut setup = Vec::with_capacity(self.spawns.len() + self.balances.len());
        for ((house, name), &(line, value)) in &self.balances {
            let error = |reason: &str| {
                invalid(
                    &self.source,
                    &format!("House:{house}"),
                    line,
                    &format!("Counter.{name}: {reason}"),
                )
            };
            let counter = symbols
                .counter(name)
                .ok_or_else(|| error("unknown counter"))?;
            let delta =
                initial_house_delta(&rules.counters()[counter.0 as usize], value).map_err(error)?;
            if delta != 0 {
                setup.push(Command::AddCounter {
                    target: engine_sim::ScopeTarget::House(HouseId(*house)),
                    counter,
                    delta,
                });
            }
        }
        let mut occupied = BTreeSet::new();
        for spawn in &self.spawns {
            let section = format!("Spawn:{}", spawn.name);
            let template = symbols
                .template(&spawn.template)
                .ok_or_else(|| {
                    let message = if symbols.iter().next().is_none() {
                        "Template requires binding symbols; rules have none (for example, RuntimeRules exported with --strip-all)"
                    } else {
                        "unknown Template"
                    };
                    invalid(&self.source, &section, spawn.line, message)
                })?;
            if rules.templates()[template.0 as usize].occupancy == CellOccupancy::Exclusive
                && !occupied.insert((spawn.surface_id, spawn.cell))
            {
                return Err(invalid(
                    &self.source,
                    &section,
                    spawn.line,
                    "duplicate exclusive spawn cell",
                ));
            }
            if map
                .cell(spawn.cell)
                .is_none_or(|cell| spawn.surface_id == 0 && cell.blocked)
            {
                return Err(invalid(
                    &self.source,
                    &section,
                    spawn.line,
                    "spawn cell is blocked or outside map",
                ));
            }
            let center = |n: i32| SimFixed::from_bits((i64::from(n) << 32) + (1_i64 << 31));
            let position = Position {
                x: center(spawn.cell.x),
                y: center(spawn.cell.y),
            };
            setup.push(if spawn.surface_id == 0 {
                Command::Spawn {
                    template,
                    house: HouseId(spawn.house),
                    position,
                }
            } else {
                Command::SpawnOnSurface {
                    template,
                    house: HouseId(spawn.house),
                    position,
                    surface_id: spawn.surface_id,
                }
            });
        }
        Ok((self.houses.clone(), setup))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::session::ScenarioSession;
    use engine_map::TerrainCell;
    use engine_schema::compile_ini;

    const SCENE: &str = "[House:1]\nSide=1\nAlliance=9\n[House:0]\nSide=0\nAlliance=4\n[Spawn:Second]\nTemplate=Scout\nHouse=1\nCell=2,0\n[Spawn:First]\nTemplate=Scout\nHouse=0\nCell=0,0\n";

    fn map() -> StaticMap {
        StaticMap::from_cells(
            (0..4)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: x == 3,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap()
    }

    #[test]
    fn house_overrides_are_absolute_before_spawn_and_do_not_leak_to_other_players() {
        let c=compile_ini("rules","[Counter:Funds]\nScope=House\nMin=0\nMax=200\nInitial=40\n[Entity:Scout]\nEvents=Welcome\n[Event:Welcome]\nEvent=OnSpawn\nEffect=Eff_AddCounter(OwnerHouse,Funds,1)\n").unwrap();
        let scene = SceneFile::parse(
            "scene",
            &SCENE.replace("Alliance=4", "Alliance=4\nCounter.Funds=25"),
        )
        .unwrap();
        let mut session =
            ScenarioSession::from_compiled(std::sync::Arc::new(map()), c, 0, Some(&scene)).unwrap();
        let host = &mut session.host;
        let funds = host.symbols().counter("Funds").unwrap();
        for (house, value) in [(0, 26), (1, 41)] {
            assert_eq!(
                host.sim()
                    .counter(engine_sim::ScopeTarget::House(HouseId(house)), funds),
                Some(value)
            );
        }
        host.start_recording().unwrap();
        host.step(&[]).unwrap();
        let replay = host.finish_recording().unwrap();
        assert_eq!(host.verify(&replay).unwrap(), [host.sim().state_hash()]);
    }

    #[test]
    fn house_counter_errors_identify_the_field() {
        let c=compile_ini("rules","[Counter:Funds]\nScope=House\nMin=0\nMax=200\nInitial=40\n[Counter:Cargo]\nScope=Entity\nMin=0\nMax=8\nInitial=0\n[Entity:Scout]\n").unwrap();
        for key in [
            "Counter.NoSuch=5",
            "Counter.Cargo=3",
            "Counter.Funds=201",
            "Counter.Funds=-1",
            "Counter.Funds=ten",
            "Counter.Funds=1\nCounter.Funds=2",
            "Counter.=1",
        ] {
            let ini = SCENE.replace("Alliance=4", &format!("Alliance=4\n{key}"));
            let err = SceneFile::parse("scene", &ini)
                .and_then(|scene| scene.assemble(&map(), &c.symbols, &c.rules))
                .unwrap_err();
            assert!(err.to_string().contains("Counter."), "{key}: {err}");
        }
    }

    #[test]
    fn scene_assembles_declared_houses_spawns_and_records_without_demo_orders() {
        let scene = SceneFile::parse("fixture", SCENE).unwrap();
        let mut session = ScenarioSession::from_map_with_scene(map(), None, &scene).unwrap();
        assert_eq!(session.host.houses().len(), 2);
        assert_eq!(
            (
                session.host.houses()[0].side,
                session.host.houses()[0].alliance
            ),
            (0, 4)
        );
        assert_eq!(
            (
                session.host.houses()[1].side,
                session.host.houses()[1].alliance
            ),
            (1, 9)
        );
        let setup = session.host.setup_commands();
        assert_eq!(setup.len(), 2);
        assert!(
            matches!(setup[0], Command::Spawn { house: HouseId(1), position, .. } if position.cell_floor() == CellCoord { x: 2, y: 0 })
        );
        assert!(
            matches!(setup[1], Command::Spawn { house: HouseId(0), position, .. } if position.cell_floor() == CellCoord { x: 0, y: 0 })
        );
        let entities: Vec<_> = session.host.sim().entities().collect();
        assert_eq!(entities.len(), 2);
        assert_eq!(session.host.sim().owner(entities[0]), Some(HouseId(1)));
        assert_eq!(session.host.sim().owner(entities[1]), Some(HouseId(0)));
        let replay = session.record_empty(3).unwrap();
        assert_eq!(
            session.host.verify(&replay).unwrap().last().copied(),
            Some(session.host.sim().state_hash())
        );
    }

    #[test]
    fn authored_nonexclusive_spawn_may_share_an_existing_unit_cell() {
        let scene = SceneFile::parse("scene.ini", "[House:0]\nSide=0\nAlliance=0\n[Spawn:Unit]\nTemplate=Scout\nHouse=0\nCell=0,0\n[Spawn:Box]\nTemplate=Box\nHouse=0\nCell=0,0\n").unwrap();
        let rules = crate::app::session::RuleLayerFile::new(
            "rules.ini".into(),
            "[Entity:Scout]\n[Entity:Box]\nOccupiesCell=no\n".into(),
        );
        let session = ScenarioSession::from_map_with_scene(map(), Some(&rules), &scene).unwrap();
        assert_eq!(session.host.sim().entities().count(), 2);
    }

    #[test]
    fn authored_surface_ids_preserve_spawn_order_and_default_to_ground() {
        let ini = "[House:0]\nSide=0\nAlliance=0\n[Spawn:Base]\nTemplate=Scout\nHouse=0\nCell=0,0\nSurfaceId=0\n[Spawn:Deck]\nTemplate=Scout\nHouse=0\nCell=0,0\nSurfaceId=7\n";
        let scene = SceneFile::parse("scene.ini", ini).unwrap();
        let compiled = compile_ini("rules.ini", "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=1,0\nHeight=2\nLandType=Clear\n[Entity:Scout]\n").unwrap();
        let mut session =
            ScenarioSession::from_compiled(std::sync::Arc::new(map()), compiled, 0, Some(&scene))
                .unwrap();
        let setup = session.host.setup_commands();
        assert!(matches!(setup[0], Command::Spawn { .. }));
        assert!(matches!(
            setup[1],
            Command::SpawnOnSurface { surface_id: 7, .. }
        ));
        let ids: Vec<_> = session.host.sim().entities().collect();
        assert_eq!(ids.len(), 2);
        assert_eq!(
            session.host.sim().spatial_pose(ids[0]).unwrap().surface_id,
            0
        );
        assert_eq!(
            session.host.sim().spatial_pose(ids[1]).unwrap().surface_id,
            7
        );
        let replay = session.record_empty(2).unwrap();
        assert_eq!(
            session.host.verify(&replay).unwrap().last().copied(),
            Some(session.host.sim().state_hash())
        );
        assert!(SceneFile::parse("bad", &ini.replace("SurfaceId=7", "SurfaceId=65536")).is_err());
    }

    #[test]
    fn malformed_houses_fields_spawns_and_map_positions_fail_closed() {
        for bad in [
            SCENE.replace("[House:0]", "[House:2]"),
            SCENE.replace("[House:0]", "[House:00]"),
            SCENE.replace("House=1", "House=2"),
            SCENE.replace("Cell=0,0", "Cell=0,0,1"),
            SCENE.replace("Alliance=9", "Alliance=9\nTypo=1"),
            format!("{SCENE}\n[Spawn:First]\nTemplate=Scout\nHouse=0\nCell=1,0\n"),
        ] {
            assert!(
                SceneFile::parse("bad", &bad).is_err(),
                "unexpected success: {bad}"
            );
        }
        assert!(SceneFile::parse("large", &" ".repeat(MAX_SCENE_BYTES + 1)).is_err());
        let compiled = compile_ini("demo", include_str!("../session/demo.ini")).unwrap();
        for bad in [
            SCENE.replace("Template=Scout", "Template=Missing"),
            SCENE.replace("Cell=0,0", "Cell=3,0"),
            SCENE.replace("Cell=0,0", "Cell=9,0"),
            SCENE.replace("Cell=0,0", "Cell=2,0"),
        ] {
            assert!(
                SceneFile::parse("bad", &bad)
                    .unwrap()
                    .assemble(&map(), &compiled.symbols, &compiled.rules)
                    .is_err()
            );
        }
    }

    #[test]
    fn text_grid_is_not_a_scene_section() {
        let scene = "[House:0]\nSide=0\nAlliance=0\n[Map]\nSize=3,1\n";
        assert!(SceneFile::parse("terrain", scene).is_err());
    }
}
