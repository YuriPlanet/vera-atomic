// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded application-owned scenario setup, separate from gameplay rules.
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read},
    path::Path,
};

use engine_map::{CellCoord, StaticMap};
use engine_math::SimFixed;
use engine_schema::{Symbols, ini_text};
use engine_sim::{Command, HouseId, HouseSetup, MAX_ENTITIES, MAX_PLAYERS, Position};

const MAX_SCENE_BYTES: usize = 4 * 1024 * 1024;

type Fields = BTreeMap<String, (usize, String)>;

#[derive(Clone, Debug)]
struct Spawn {
    line: usize,
    name: String,
    template: String,
    house: u32,
    cell: CellCoord,
}

/// A parsed scene preserves spawn declaration order; rules and map are resolved at assembly.
#[derive(Clone, Debug)]
pub struct SceneFile {
    source: String,
    houses: Vec<HouseSetup>,
    spawns: Vec<Spawn>,
}

fn invalid(source: &str, section: &str, line: usize, message: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{source}:{line} [{section}]: {message}"),
    )
}

fn field(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    key: &str,
) -> io::Result<String> {
    let (at, value) = fields
        .remove(key)
        .ok_or_else(|| invalid(source, section, line, &format!("missing {key}")))?;
    if value.is_empty() {
        return Err(invalid(source, section, at, &format!("empty {key}")));
    }
    Ok(value)
}

fn number(value: &str, source: &str, section: &str, line: usize, key: &str) -> io::Result<u32> {
    value
        .parse()
        .map_err(|_| invalid(source, section, line, &format!("invalid {key}")))
}

impl SceneFile {
    pub fn read(path: &Path) -> io::Result<Self> {
        let source = path.to_string_lossy().into_owned();
        let mut text = String::new();
        std::fs::File::open(path)?
            .take(MAX_SCENE_BYTES as u64 + 1)
            .read_to_string(&mut text)?;
        Self::parse(&source, &text)
    }

    pub fn parse(source: &str, text: &str) -> io::Result<Self> {
        if text.len() > MAX_SCENE_BYTES {
            return Err(invalid(source, "", 0, "scene exceeds byte limit"));
        }
        let mut sections: Vec<(String, usize, Fields)> = Vec::new();
        let mut names = BTreeSet::new();
        for line in ini_text::lines(text.trim_start_matches('\u{feff}')) {
            if line.content.is_empty() {
                continue;
            }
            if line.content.starts_with('[') {
                let name = line
                    .section()
                    .ok_or_else(|| invalid(source, "", line.number, "invalid section"))?
                    .trim()
                    .to_owned();
                if !names.insert(name.clone()) {
                    return Err(invalid(source, &name, line.number, "duplicate section"));
                }
                if sections.len() >= MAX_ENTITIES + MAX_PLAYERS as usize {
                    return Err(invalid(
                        source,
                        &name,
                        line.number,
                        "scene section limit exceeded",
                    ));
                }
                sections.push((name, line.number, Fields::new()));
            } else {
                let (section, _, fields) = sections
                    .last_mut()
                    .ok_or_else(|| invalid(source, "", line.number, "field outside section"))?;
                let (key, value) = line
                    .pair()
                    .ok_or_else(|| invalid(source, section, line.number, "expected key=value"))?;
                let key = key.trim();
                if key.is_empty()
                    || fields
                        .insert(key.to_owned(), (line.number, value.trim().to_owned()))
                        .is_some()
                {
                    return Err(invalid(
                        source,
                        section,
                        line.number,
                        "empty or duplicate field",
                    ));
                }
            }
        }
        let mut houses = BTreeMap::new();
        let mut spawns = Vec::new();
        let mut occupied = BTreeSet::new();
        for (section, line, mut fields) in sections {
            if let Some(name) = section.strip_prefix("House:") {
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
                    &field(&mut fields, source, &section, line, "Side")?,
                    source,
                    &section,
                    line,
                    "Side",
                )?;
                let alliance = number(
                    &field(&mut fields, source, &section, line, "Alliance")?,
                    source,
                    &section,
                    line,
                    "Alliance",
                )?;
                houses.insert(id, HouseSetup { side, alliance });
            } else if let Some(name) = section.strip_prefix("Spawn:") {
                if name.is_empty() {
                    return Err(invalid(source, &section, line, "empty Spawn name"));
                }
                if spawns.len() >= MAX_ENTITIES {
                    return Err(invalid(source, &section, line, "spawn count exceeds limit"));
                }
                let template = field(&mut fields, source, &section, line, "Template")?;
                let house = number(
                    &field(&mut fields, source, &section, line, "House")?,
                    source,
                    &section,
                    line,
                    "House",
                )?;
                let coords = field(&mut fields, source, &section, line, "Cell")?;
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
                if !occupied.insert(cell) {
                    return Err(invalid(source, &section, line, "duplicate spawn cell"));
                }
                spawns.push(Spawn {
                    line,
                    name: name.to_owned(),
                    template,
                    house,
                    cell,
                });
            } else {
                return Err(invalid(
                    source,
                    &section,
                    line,
                    "expected House or Spawn section",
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
        Ok(Self {
            source: source.to_owned(),
            houses: houses.into_values().collect(),
            spawns,
        })
    }

    pub fn assemble(
        &self,
        map: &StaticMap,
        symbols: &Symbols,
    ) -> io::Result<(Vec<HouseSetup>, Vec<Command>)> {
        let mut setup = Vec::with_capacity(self.spawns.len());
        for spawn in &self.spawns {
            let section = format!("Spawn:{}", spawn.name);
            let template = symbols
                .template(&spawn.template)
                .ok_or_else(|| invalid(&self.source, &section, spawn.line, "unknown Template"))?;
            if map.cell(spawn.cell).is_none_or(|cell| cell.blocked) {
                return Err(invalid(
                    &self.source,
                    &section,
                    spawn.line,
                    "spawn cell is blocked or outside map",
                ));
            }
            let center = |n: i32| SimFixed::from_bits((i64::from(n) << 32) + (1_i64 << 31));
            setup.push(Command::Spawn {
                template,
                house: HouseId(spawn.house),
                position: Position {
                    x: center(spawn.cell.x),
                    y: center(spawn.cell.y),
                },
            });
        }
        Ok((self.houses.clone(), setup))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::demo::DemoSession;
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
    fn scene_assembles_declared_houses_spawns_and_records_without_demo_orders() {
        let scene = SceneFile::parse("fixture", SCENE).unwrap();
        let mut session = DemoSession::from_map_with_scene(map(), None, &scene).unwrap();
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
    fn malformed_houses_fields_spawns_and_map_positions_fail_closed() {
        for bad in [
            SCENE.replace("[House:0]", "[House:2]"),
            SCENE.replace("[House:0]", "[House:00]"),
            SCENE.replace("House=1", "House=2"),
            SCENE.replace("Cell=0,0", "Cell=2,0"),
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
        let compiled = compile_ini("demo", include_str!("demo.ini")).unwrap();
        for bad in [
            SCENE.replace("Template=Scout", "Template=Missing"),
            SCENE.replace("Cell=0,0", "Cell=3,0"),
            SCENE.replace("Cell=0,0", "Cell=9,0"),
        ] {
            assert!(
                SceneFile::parse("bad", &bad)
                    .unwrap()
                    .assemble(&map(), &compiled.symbols)
                    .is_err()
            );
        }
    }
}
