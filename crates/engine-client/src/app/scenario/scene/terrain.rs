// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Atomic scene terrain overrides, independent of retail map INI parsing.

use super::{invalid, required};
use crate::ini::Fields;
use engine_map::CellCoord;
use std::io;

#[derive(Clone, Debug)]
pub(super) struct TerrainOverride {
    pub section: String,
    pub line: usize,
    pub cell: CellCoord,
    pub ramp: u8,
    pub height: Option<i16>,
}

impl TerrainOverride {
    pub fn parse(
        source: &str,
        section: &str,
        name: &str,
        line: usize,
        fields: &mut Fields,
    ) -> io::Result<Self> {
        if name.is_empty() {
            return Err(invalid(source, section, line, "empty TerrainCell name"));
        }
        let coords = required(fields, source, section, line, "Cell")?;
        let (x, y) = coords
            .split_once(',')
            .ok_or_else(|| invalid(source, section, line, "Cell must be x,y"))?;
        let cell = CellCoord {
            x: x.trim()
                .parse()
                .map_err(|_| invalid(source, section, line, "invalid Cell x"))?,
            y: y.trim()
                .parse()
                .map_err(|_| invalid(source, section, line, "invalid Cell y"))?,
        };
        let ramp = match fields.remove("Ramp") {
            Some((at, value)) => value
                .parse::<u8>()
                .ok()
                .filter(|n| *n <= 20)
                .ok_or_else(|| invalid(source, section, at, "Ramp must be 0..20"))?,
            None => 0,
        };
        let height = fields
            .remove("Height")
            .map(|(at, value)| {
                value
                    .parse::<i16>()
                    .map_err(|_| invalid(source, section, at, "invalid Height"))
            })
            .transpose()?;
        Ok(Self {
            section: section.to_owned(),
            line,
            cell,
            ramp,
            height,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::SceneFile;
    use crate::app::session::ScenarioSession;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_sim::{Command, HouseId};
    use std::sync::Arc;

    const HOUSE: &str = "[House:0]\nSide=0\nAlliance=0\n";

    #[test]
    fn scene_terrain_defaults_and_rejects_invalid_definitions() {
        let scene = SceneFile::parse(
            "scene.ini",
            &format!("{HOUSE}[TerrainCell:A]\nCell=-1,2\nHeight=3\n"),
        )
        .unwrap();
        assert_eq!(scene.terrain[0].ramp, 0);
        assert_eq!(scene.terrain[0].height, Some(3));
        for entry in [
            "[TerrainCell:A]\nCell=0,0\nRamp=21\n",
            "[TerrainCell:A]\nCell=0,0\nRamp=-1\n",
            "[TerrainCell:A]\nCell=0,0\n[TerrainCell:B]\nCell=0,0\n",
            "[TerrainCell:]\nCell=0,0\n",
        ] {
            assert!(
                SceneFile::parse("scene.ini", &format!("{HOUSE}{entry}")).is_err(),
                "{entry}"
            );
        }
    }

    #[test]
    fn ini_scene_climbs_continuously_and_replays_on_effective_map() {
        let scene = SceneFile::parse(
            "scene.ini",
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/terrain-ramp/scene.ini"
            )),
        )
        .unwrap();
        let rules = engine_schema::compile_ini(
            "rules.ini",
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/terrain-ramp/rules.ini"
            )),
        )
        .unwrap();
        let map = StaticMap::from_cells(
            (0..3)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            height: 0,
                            ramp: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
                .collect(),
        )
        .unwrap();
        let mut session =
            ScenarioSession::from_compiled(Arc::new(map), rules, 0, Some(&scene)).unwrap();
        assert_eq!(
            session
                .host
                .map()
                .cell(CellCoord { x: 1, y: 0 })
                .unwrap()
                .ramp,
            1
        );
        assert_eq!(
            session
                .host
                .map()
                .cell(CellCoord { x: 2, y: 0 })
                .unwrap()
                .height,
            1
        );
        let unit = session.host.sim().entities().next().unwrap();
        session.host.start_recording().unwrap();
        session
            .host
            .step(&[Command::Move {
                house: HouseId(0),
                entities: vec![unit],
                target: CellCoord { x: 2, y: 0 },
                append: false,
            }])
            .unwrap();
        let mut previous = session.host.sim().spatial_pose(unit).unwrap().z.to_bits();
        let mut intermediate = 0;
        for _ in 0..60 {
            session.host.step(&[]).unwrap();
            let pose = session.host.sim().spatial_pose(unit).unwrap();
            let height = pose.z.to_bits();
            assert!(height >= previous);
            if height > 0 && height < engine_math::TERRAIN_LEVEL_Q32 {
                intermediate += 1;
            }
            previous = height;
            if pose.position.cell_floor() == (CellCoord { x: 2, y: 0 })
                && height == engine_math::TERRAIN_LEVEL_Q32
            {
                break;
            }
        }
        assert!(
            intermediate >= 2,
            "movement must sample multiple positions on the slope"
        );
        assert_eq!(previous, engine_math::TERRAIN_LEVEL_Q32);
        let recording = session.host.snapshot_recording().unwrap();
        assert_eq!(
            session.host.verify(&recording).unwrap().last().copied(),
            Some(session.host.sim().state_hash())
        );
    }
}
