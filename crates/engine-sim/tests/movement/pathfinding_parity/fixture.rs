// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Neutral fixture input and observed reference trajectory, not reference code.
use std::collections::BTreeMap;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_sim::HouseId;

type Fields<'a> = BTreeMap<&'a str, &'a str>;

#[derive(Clone)]
pub struct Actor {
    pub kind: String,
    pub house: HouseId,
    pub cell: CellCoord,
    pub health: Option<i64>,
    pub reference: Reference,
}

#[derive(Clone)]
pub struct Reference {
    pub end_cell: CellCoord,
    pub last_health: i64,
    pub last_alive: bool,
    pub missing_after: Option<u64>,
    pub first_target: Option<u64>,
    pub cells: Vec<CellCoord>,
    pub transitions: usize,
    pub turns: usize,
    pub batch_steps_all: usize,
}

#[derive(Clone, Copy)]
pub struct Move {
    pub actor: usize,
    pub frame: u64,
    pub target: CellCoord,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ObstacleKind {
    Building,
    Wall,
}

#[derive(Clone, Copy)]
pub struct Retire {
    pub frame: u64,
    pub cell: CellCoord,
    pub kind: ObstacleKind,
}

pub struct Fixture {
    pub name: String,
    pub map: StaticMap,
    pub frames: u64,
    pub reference_urgency_steps: Option<(usize, usize)>,
    pub actors: Vec<Actor>,
    pub obstacles: Vec<(ObstacleKind, CellCoord)>,
    pub moves: Vec<Move>,
    pub retire: Vec<Retire>,
    pub resend: Option<Resend>,
    pub static_astar: Option<StaticAstar>,
    pub reference_overlap: Option<ReferenceOverlap>,
}

pub struct ReferenceOverlap {
    pub actors: (usize, usize),
    pub cell: CellCoord,
    pub frames: (u64, u64),
    pub world_leptons_at_start: Vec<CellCoord>,
}

pub struct StaticAstar {
    pub cells: Vec<CellCoord>,
    pub steps: usize,
    pub turns: usize,
}

pub struct Resend {
    pub command: Move,
    pub before_gate: CellCoord,
    pub final_cell: CellCoord,
}

pub(super) fn sections(text: &str) -> BTreeMap<&str, Fields<'_>> {
    let mut sections = BTreeMap::<&str, Fields<'_>>::new();
    let mut current = None;
    for line in engine_schema::ini_text::lines(text) {
        if line.content.is_empty() {
            continue;
        }
        if let Some(name) = line.section() {
            assert!(sections.insert(name, Fields::new()).is_none());
            current = Some(name);
        } else {
            let (key, value) = line.pair().expect("fixture key=value");
            assert!(
                sections
                    .get_mut(current.expect("fixture section"))
                    .unwrap()
                    .insert(key.trim(), value.trim())
                    .is_none()
            );
        }
    }
    sections
}

fn value<'a>(fields: &Fields<'a>, key: &str) -> &'a str {
    fields
        .get(key)
        .copied()
        .unwrap_or_else(|| panic!("missing {key}"))
}
fn integer<T: std::str::FromStr>(text: &str) -> T {
    text.parse()
        .unwrap_or_else(|_| panic!("invalid integer {text}"))
}
pub(super) fn coord(text: &str) -> CellCoord {
    let (x, y) = text.split_once(',').expect("fixture x,y");
    CellCoord {
        x: integer(x),
        y: integer(y),
    }
}
fn cells(text: &str) -> Vec<CellCoord> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.split('|').map(coord).collect()
    }
}
fn optional_number<T: std::str::FromStr>(text: &str) -> Option<T> {
    (!text.is_empty()).then(|| integer(text))
}

impl Fixture {
    pub fn parse(text: &str) -> Self {
        let sections = sections(text);
        let case = &sections["Case"];
        assert_eq!(value(case, "Input"), "WireMove");
        assert_eq!(value(case, "Seed"), "5062274");
        assert_eq!(value(case, "ReferenceTickMs"), "66");
        let width: i32 = integer(value(case, "Width"));
        let height: i32 = integer(value(case, "Height"));
        let mut terrain = BTreeMap::new();
        for run in value(case, "Terrain").split('|').filter(|s| !s.is_empty()) {
            let fields = run.split(',').collect::<Vec<_>>();
            assert_eq!(fields.len(), 6);
            let land_type = match fields[0] {
                "Clear" => 0,
                "Water" => 3,
                x => panic!("unknown land {x}"),
            };
            let level: i16 = integer(fields[1]);
            let _reference_slope: u8 = integer(fields[2]);
            let y: i32 = integer(fields[3]);
            let start: i32 = integer(fields[4]);
            let end: i32 = integer(fields[5]);
            assert!((0..height).contains(&y) && 0 <= start && start <= end && end < width);
            for x in start..=end {
                assert!(
                    terrain
                        .insert(
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type,
                                height: level,
                                blocked: false,
                                edges: 15,
                            }
                        )
                        .is_none()
                );
            }
        }
        let map = StaticMap::from_cells(
            (0..height)
                .flat_map(|y| (0..width).map(move |x| CellCoord { x, y }))
                .map(|cell| {
                    (
                        cell,
                        terrain.get(&cell).copied().unwrap_or(TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        }),
                    )
                })
                .collect(),
        )
        .unwrap();
        let obstacles = cells(value(case, "Buildings"))
            .into_iter()
            .map(|c| (ObstacleKind::Building, c))
            .chain(
                cells(value(case, "Walls"))
                    .into_iter()
                    .map(|c| (ObstacleKind::Wall, c)),
            )
            .collect();
        let mut actors = BTreeMap::new();
        let mut moves = Vec::new();
        let mut retire = Vec::new();
        for (section, fields) in &sections {
            if let Some(index) = section.strip_prefix("Actor:") {
                let index: usize = integer(index);
                let data = sections
                    .get(format!("Reference:{index}").as_str())
                    .expect("reference observation");
                let reference_cells = cells(value(data, "SampledCells"));
                let transitions = integer(value(data, "SampledCellTransitions"));
                assert_eq!(reference_cells.len().saturating_sub(1), transitions);
                let house = match value(fields, "Owner") {
                    "Americans" => HouseId(0),
                    "Russians" => HouseId(1),
                    other => panic!("unknown owner {other}"),
                };
                actors.insert(
                    index,
                    Actor {
                        kind: value(fields, "Type").to_owned(),
                        house,
                        cell: coord(value(fields, "Cell")),
                        health: fields.get("Health").map(|v| integer(v)),
                        reference: Reference {
                            end_cell: coord(value(data, "EndCell")),
                            last_health: integer(value(data, "LastHealth")),
                            last_alive: integer::<bool>(value(data, "LastAlive")),
                            first_target: optional_number(value(data, "FirstTargetFrame")),
                            missing_after: optional_number(value(data, "MissingAfterFrame")),
                            transitions,
                            turns: integer(value(data, "SampledDirectionChanges")),
                            batch_steps_all: integer(value(data, "BatchStepsAllActors")),
                            cells: reference_cells,
                        },
                    },
                );
            } else if section.starts_with("Move:") {
                moves.push(Move {
                    actor: integer(value(fields, "Actor")),
                    frame: integer::<u64>(value(fields, "ReferenceFrame")).max(1),
                    target: coord(value(fields, "Target")),
                });
            } else if section.starts_with("Event:") {
                let kind = match value(fields, "Action") {
                    "uninit_building" => ObstacleKind::Building,
                    "clear_wall" => ObstacleKind::Wall,
                    other => panic!("unknown fixture event {other}"),
                };
                retire.push(Retire {
                    frame: integer(value(fields, "ReferenceFrame")),
                    cell: coord(value(fields, "Cell")),
                    kind,
                });
            }
        }
        assert!(actors.keys().copied().eq(0..actors.len()));
        let resend = sections.get("ResendCalibration").map(|fields| Resend {
            command: Move {
                actor: integer(value(fields, "Actor")),
                frame: integer(value(fields, "ReferenceFrame")),
                target: coord(value(fields, "Target")),
            },
            before_gate: coord(value(fields, "BeforeGateCell")),
            final_cell: coord(value(fields, "FinalCell")),
        });
        let static_astar = sections
            .get("StaticAstarReference")
            .map(|fields| StaticAstar {
                cells: cells(value(fields, "Cells")),
                steps: integer(value(fields, "Steps")),
                turns: integer(value(fields, "Turns")),
            });
        let reference_overlap = sections.get("ReferenceOverlap").map(|fields| {
            let actors = coord(value(fields, "Actors"));
            let frames = coord(value(fields, "Frames"));
            ReferenceOverlap {
                actors: (actors.x.try_into().unwrap(), actors.y.try_into().unwrap()),
                cell: coord(value(fields, "Cell")),
                frames: (frames.x.try_into().unwrap(), frames.y.try_into().unwrap()),
                world_leptons_at_start: cells(value(fields, "WorldLeptonsAt104")),
            }
        });
        Fixture {
            name: value(case, "Name").into(),
            frames: integer(value(case, "Frames")),
            reference_urgency_steps: case.get("ReferenceUrgency1BatchSteps").map(|first| {
                (
                    integer(first),
                    integer(value(case, "ReferenceUrgency2BatchSteps")),
                )
            }),
            map,
            actors: actors.into_values().collect(),
            obstacles,
            moves,
            retire,
            resend,
            static_astar,
            reference_overlap,
        }
    }
}
