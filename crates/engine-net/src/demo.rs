//! Shared scenario assembly and frame driver for the graphical and headless clients.

use std::collections::{BTreeSet, VecDeque};
use std::error::Error;
use std::io;
use std::path::Path;
use std::sync::Arc;

use engine_map::{CellCoord, StaticMap};
use engine_math::SimFixed;
use engine_render_proto::{Cell, Entity, Handle, RenderFramePacket, TerrainPacket};
use engine_schema::{Rules, compile_ini};
use engine_sim::{Command, EntityHandle, HouseId, HouseSetup, MAX_ENTITIES, Position, Sim};

use crate::{Replay, ReplayError, ReplayWorld, recording};

const DEMO_RULES: &str = include_str!("demo.ini");
const NEIGHBORS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

#[derive(Clone, Debug)]
pub enum Order {
    Move {
        entities: Vec<Handle>,
        target: (i32, i32),
        append: bool,
    },
    Patrol {
        entities: Vec<Handle>,
        points: Vec<(i32, i32)>,
        append: bool,
    },
}

impl Order {
    fn command(self) -> Command {
        let house = HouseId(0);
        let handles = |values: Vec<Handle>| {
            values
                .into_iter()
                .map(|handle| EntityHandle {
                    slot: handle.slot,
                    generation: handle.generation,
                })
                .collect()
        };
        match self {
            Self::Move {
                entities,
                target: (x, y),
                append,
            } => Command::Move {
                house,
                entities: handles(entities),
                target: CellCoord { x, y },
                append,
            },
            Self::Patrol {
                entities,
                points,
                append,
            } => Command::Patrol {
                house,
                entities: handles(entities),
                points: points
                    .into_iter()
                    .map(|(x, y)| CellCoord { x, y })
                    .collect(),
                append,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DemoProgress {
    pub live: usize,
    pub arrived: usize,
    pub cycled: usize,
}

pub struct DemoSession {
    pub(crate) sim: Sim,
    pub(crate) rules: Rules,
    pub(crate) map: Arc<StaticMap>,
    pub(crate) setup: Vec<Command>,
    pub(crate) houses: Vec<HouseSetup>,
    terrain: TerrainPacket,
    waypoints: [(i32, i32); 3],
    capture: Option<Capture>,
}

#[derive(Default)]
struct Capture {
    frames: Vec<Vec<Command>>,
    hashes: Vec<u64>,
    bytes: u64,
}

impl DemoSession {
    pub fn load(
        root: &Path,
        archive: &str,
        entry: &str,
        count: usize,
    ) -> Result<Self, Box<dyn Error>> {
        let imported = engine_map::retail::load_retail_map(root, archive, entry)?;
        Self::from_map(imported.map, count)
    }

    pub fn from_map(map: StaticMap, count: usize) -> Result<Self, Box<dyn Error>> {
        if count == 0 || count > MAX_ENTITIES {
            return Err(io::Error::other(format!("expected 1–{MAX_ENTITIES} entities")).into());
        }
        let compiled = compile_ini("demo.ini", DEMO_RULES)
            .map_err(|errors| io::Error::other(format!("{errors:?}")))?;
        let template = compiled
            .symbols
            .template("Scout")
            .ok_or_else(|| io::Error::other("missing demo template"))?;
        let (cells, waypoints) = layout(&map, count)?;
        let setup: Vec<_> = cells
            .into_iter()
            .map(|cell| Command::Spawn {
                template,
                house: HouseId(0),
                position: Position {
                    x: center_coordinate(cell.x),
                    y: center_coordinate(cell.y),
                },
            })
            .collect();
        let terrain = TerrainPacket {
            cells: map
                .cells()
                .map(|(coord, terrain)| Cell {
                    x: coord.x,
                    y: coord.y,
                    height: terrain.height,
                    blocked: terrain.blocked,
                })
                .collect(),
        };
        let houses = vec![HouseSetup {
            side: 0,
            alliance: 0,
        }];
        let map = Arc::new(map);
        let mut sim = Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map))
            .map_err(|error| io::Error::other(format!("initialization: {error:?}")))?;
        sim.step(&setup)
            .map_err(|error| io::Error::other(format!("setup: {error:?}")))?;
        Ok(Self {
            sim,
            rules: compiled.rules,
            map,
            setup,
            houses,
            terrain,
            waypoints,
            capture: None,
        })
    }

    pub fn terrain(&self) -> &TerrainPacket {
        &self.terrain
    }

    pub fn snapshot(&self) -> RenderFramePacket {
        let entities = self
            .sim
            .entities()
            .filter_map(|handle| {
                let position = self.sim.position(handle)?;
                Some(Entity {
                    handle: Handle {
                        slot: handle.slot,
                        generation: handle.generation,
                    },
                    x: position.x.to_bits(),
                    y: position.y.to_bits(),
                    facing: self.sim.facing(handle).unwrap_or(0),
                    house: self.sim.owner(handle)?.0,
                    appearance: None,
                })
            })
            .collect();
        RenderFramePacket {
            frame: self.sim.frame(),
            entities,
        }
    }

    pub fn step(&mut self, order: Option<Order>) -> Result<(), Box<dyn Error>> {
        self.step_command(order.map(Order::command))
    }

    pub(crate) fn step_command(&mut self, command: Option<Command>) -> Result<(), Box<dyn Error>> {
        let commands = command.as_slice();
        let new_recording_size = if let Some(capture) = &self.capture {
            if capture.frames.len() == recording::MAX_FRAMES {
                return Err(io::Error::other("recording has reached its frame limit").into());
            }
            let bytes = capture.bytes + recording::frame_bytes(commands)?;
            if bytes > recording::MAX_BYTES {
                return Err(io::Error::other("recording has reached its byte limit").into());
            }
            bytes
        } else {
            0
        };
        self.sim
            .step(commands)
            .map_err(|error| io::Error::other(format!("frame {}: {error:?}", self.sim.frame())))?;
        if let Some(capture) = &mut self.capture {
            capture.bytes = new_recording_size;
            capture.frames.push(command.into_iter().collect());
            capture.hashes.push(self.sim.state_hash());
        }
        Ok(())
    }

    pub fn start_recording(&mut self) -> io::Result<()> {
        if self.sim.frame() != 1 || self.capture.is_some() {
            return Err(io::Error::other(
                "recording must start immediately after scenario setup",
            ));
        }
        self.capture = Some(Capture {
            bytes: recording::setup_bytes(self.houses.len(), &self.setup)?,
            ..Capture::default()
        });
        Ok(())
    }

    pub fn finish_recording(&mut self) -> io::Result<Replay> {
        let capture = self
            .capture
            .take()
            .ok_or_else(|| io::Error::other("no active recording"))?;
        if capture.frames.is_empty() {
            return Err(io::Error::other("no frames in recording"));
        }
        Ok(Replay {
            rules_fingerprint: self.rules.fingerprint(),
            house_count: self.houses.len() as u32,
            setup: self.setup.clone(),
            frames: capture.frames,
            world: Some(ReplayWorld {
                map_fingerprint: self.map.fingerprint(),
                houses: self.houses.clone(),
                expected: capture.hashes,
            }),
        })
    }

    pub fn record_scripted(&mut self, frames: usize) -> Result<Replay, Box<dyn Error>> {
        if frames == 0 || frames > recording::MAX_FRAMES {
            return Err(io::Error::other("invalid frame count").into());
        }
        self.start_recording()?;
        for frame in 1..=frames {
            self.step(self.scripted_order(frame))?;
        }
        Ok(self.finish_recording()?)
    }

    pub fn verify(&self, replay: &Replay) -> Result<Vec<u64>, ReplayError> {
        replay.verify_on_map(self.rules.clone(), Arc::clone(&self.map))
    }

    pub fn verify_retail(
        root: &Path,
        archive: &str,
        entry: &str,
        replay: &Replay,
    ) -> Result<Vec<u64>, Box<dyn Error>> {
        let imported = engine_map::retail::load_retail_map(root, archive, entry)?;
        let rules = compile_ini("demo.ini", DEMO_RULES)
            .map_err(|errors| io::Error::other(format!("{errors:?}")))?
            .rules;
        replay
            .verify_on_map(rules, Arc::new(imported.map))
            .map_err(|error| io::Error::other(format!("{error:?}")).into())
    }

    pub fn state_hash(&self) -> u64 {
        self.sim.state_hash()
    }

    pub fn order_rejected(&self) -> bool {
        self.sim
            .movement_diagnostics()
            .iter()
            .any(|item| item.kind == engine_sim::MovementDiagnosticKind::Rejected)
    }

    pub fn scenario_fingerprints(&self) -> (u64, u64) {
        (self.rules.fingerprint(), self.map.fingerprint())
    }

    pub fn setup_sizes(&self) -> (usize, usize) {
        (self.houses.len(), self.setup.len())
    }

    pub fn waypoints(&self) -> [(i32, i32); 3] {
        self.waypoints
    }

    pub fn progress(&self) -> DemoProgress {
        let mut progress = DemoProgress {
            live: 0,
            arrived: 0,
            cycled: 0,
        };
        for handle in self.sim.entities() {
            progress.live += 1;
            if let Some(movement) = self.sim.movement_status(handle) {
                progress.arrived += usize::from(movement.arrivals > 0);
                progress.cycled += usize::from(movement.cycles > 0);
            }
        }
        progress
    }

    pub fn scripted_order(&self, frame: usize) -> Option<Order> {
        if frame != 1 && frame != 2 {
            return None;
        }
        let entities = self
            .sim
            .entities()
            .map(|e| Handle {
                slot: e.slot,
                generation: e.generation,
            })
            .collect();
        let [a, b, c] = self.waypoints;
        if frame == 1 {
            Some(Order::Move {
                entities,
                target: a,
                append: false,
            })
        } else {
            Some(Order::Patrol {
                entities,
                points: vec![b, c, a],
                append: true,
            })
        }
    }
}

fn center_coordinate(value: i32) -> SimFixed {
    SimFixed::from_bits((i64::from(value) << 32) + (1 << 31))
}

fn largest_component(map: &StaticMap) -> Vec<CellCoord> {
    let mut unvisited: BTreeSet<_> = map
        .cells()
        .filter(|(_, cell)| !cell.blocked)
        .map(|(coord, _)| coord)
        .collect();
    let mut largest = Vec::new();
    while let Some(first) = unvisited.pop_first() {
        let mut component = vec![first];
        let mut queue = VecDeque::from([first]);
        while let Some(current) = queue.pop_front() {
            for (dx, dy) in NEIGHBORS {
                let (Some(x), Some(y)) = (current.x.checked_add(dx), current.y.checked_add(dy))
                else {
                    continue;
                };
                let next = CellCoord { x, y };
                if map.can_cross(current, next) && unvisited.remove(&next) {
                    component.push(next);
                    queue.push_back(next);
                }
            }
        }
        if component.len() > largest.len() {
            largest = component;
        }
    }
    largest
}

type DemoLayout = (Vec<CellCoord>, [(i32, i32); 3]);

fn layout(map: &StaticMap, count: usize) -> Result<DemoLayout, io::Error> {
    let mut cells = largest_component(map);
    if cells.len() < count {
        return Err(io::Error::other(format!(
            "largest walkable component has {} cells, need {count}",
            cells.len()
        )));
    }
    let (sum_x, sum_y) = cells.iter().fold((0i64, 0i64), |(x, y), cell| {
        (x + i64::from(cell.x), y + i64::from(cell.y))
    });
    let cx = sum_x / cells.len() as i64;
    let cy = sum_y / cells.len() as i64;
    let nearest = |x: i64, y: i64| {
        cells
            .iter()
            .min_by_key(|c| {
                (
                    i64::from(c.x).abs_diff(x) + i64::from(c.y).abs_diff(y),
                    c.y,
                    c.x,
                )
            })
            .map(|c| (c.x, c.y))
            .expect("non-empty walkable component")
    };
    let [a, b, c] = [
        nearest(cx + 6, cy),
        nearest(cx + 6, cy + 6),
        nearest(cx, cy + 6),
    ];
    if a == b || b == c || a == c {
        return Err(io::Error::other(
            "walkable region cannot fit three distinct demo waypoints",
        ));
    }
    let mut parities = [0; 4];
    let parity = |c: &CellCoord| (c.x.rem_euclid(2) + 2 * c.y.rem_euclid(2)) as usize;
    for cell in &cells {
        parities[parity(cell)] += 1;
    }
    if let Some(index) = parities.iter().position(|&available| available >= count) {
        cells.retain(|cell| parity(cell) == index);
    }
    cells.sort_by_key(|c| {
        (
            i64::from(c.x).abs_diff(cx) + i64::from(c.y).abs_diff(cy),
            c.y,
            c.x,
        )
    });
    cells.truncate(count);
    // Allocation order gives the input layer a stable handle order.
    cells.sort_by_key(|c| (c.y, c.x));
    Ok((cells, [a, b, c]))
}
