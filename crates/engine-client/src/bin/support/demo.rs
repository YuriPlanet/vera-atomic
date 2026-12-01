// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared scenario assembly and frame driver for the graphical and headless clients.

use std::collections::{BTreeSet, VecDeque};
use std::error::Error;
use std::io;
use std::path::Path;
use std::sync::Arc;

use engine_map::{CellCoord, StaticMap};
use engine_math::SimFixed;
use engine_render_proto::{Cell, Entity, Handle, Layer, RenderFramePacket, TerrainPacket};
use engine_schema::{IniLayer, Rules, compile_ini, compile_layers};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, MAX_ENTITIES, Position, Sim};

use super::retail;
use engine_net::{MAX_RECORDING_FRAMES, Recorder, Replay, ReplayError};

const DEMO_RULES: &str = include_str!("demo.ini");
const NEIGHBORS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

fn render_layer(layer: engine_sim::Layer) -> Layer {
    match layer {
        engine_sim::Layer::Ground => Layer::Ground,
        engine_sim::Layer::Air => Layer::Air,
        engine_sim::Layer::Subterranean => Layer::Subterranean,
    }
}

fn render_entity(
    handle: EntityId,
    pose: engine_sim::SpatialPose,
    facing: u16,
    house: HouseId,
) -> Entity {
    Entity {
        handle: Handle(handle.to_wire()),
        x: pose.position.x.to_bits(),
        y: pose.position.y.to_bits(),
        z: pose.z.to_bits(),
        layer: render_layer(pose.layer),
        surface_id: pose.surface_id,
        facing,
        house: house.0,
        appearance: None,
    }
}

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
    fn command(self) -> io::Result<Command> {
        let house = HouseId(0);
        let handles = |values: Vec<Handle>| -> io::Result<Vec<EntityId>> {
            values
                .into_iter()
                .map(|handle| {
                    EntityId::from_wire(handle.0)
                        .ok_or_else(|| io::Error::other("invalid entity ID"))
                })
                .collect()
        };
        Ok(match self {
            Self::Move {
                entities,
                target: (x, y),
                append,
            } => Command::Move {
                house,
                entities: handles(entities)?,
                target: CellCoord { x, y },
                append,
            },
            Self::Patrol {
                entities,
                points,
                append,
            } => Command::Patrol {
                house,
                entities: handles(entities)?,
                points: points
                    .into_iter()
                    .map(|(x, y)| CellCoord { x, y })
                    .collect(),
                append,
            },
        })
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
    capture: Option<Recorder>,
}

impl DemoSession {
    pub fn load(
        root: &Path,
        archive: &str,
        entry: &str,
        count: usize,
    ) -> Result<Self, Box<dyn Error>> {
        let imported = retail::load_retail_map(root, archive, entry)?;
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

    /// Assemble a deliberately minimal, multi-house scene from a launch config.
    pub fn from_match(
        map: StaticMap,
        config: &super::cncnet::MatchConfig,
        bytes: &[u8],
    ) -> Result<Self, Box<dyn Error>> {
        let parts = super::cncnet_map::extract(bytes)?;
        if config.players.len() > parts.player_limit {
            return Err(io::Error::other(format!(
                "map allows {} players, launch has {}",
                parts.player_limit,
                config.players.len()
            ))
            .into());
        }
        let compiled = compile_layers(&[
            IniLayer {
                name: "demo.ini",
                text: DEMO_RULES,
            },
            IniLayer {
                name: "spawnmap.ini",
                text: &parts.typed_layer,
            },
        ])
        .map_err(|errors| io::Error::other(format!("spawnmap rules: {errors:?}")))?;
        let template = compiled
            .symbols
            .template("Scout")
            .ok_or_else(|| io::Error::other("missing Scout template"))?;
        let mut used = BTreeSet::new();
        let mut occupied = BTreeSet::new();
        for player in &config.players {
            if let Some(start) = player.start {
                if start >= parts.player_limit {
                    return Err(io::Error::other(format!(
                        "starting waypoint {start} exceeds map player range 0..{}",
                        parts.player_limit
                    ))
                    .into());
                }
                let cell = *parts.starts.get(&start).ok_or_else(|| {
                    io::Error::other(format!("missing starting waypoint {start}"))
                })?;
                if map.cell(cell).is_none_or(|terrain| terrain.blocked)
                    || !used.insert(start)
                    || !occupied.insert(cell)
                {
                    return Err(io::Error::other(format!(
                        "starting waypoint {start} is blocked, outside the map, or duplicated"
                    ))
                    .into());
                }
            }
        }
        let mut setup = Vec::new();
        let mut houses = Vec::new();
        for player in &config.players {
            let start = if let Some(start) = player.start {
                start
            } else {
                let start = parts
                    .starts
                    .iter()
                    .find(|(key, cell)| {
                        !used.contains(key)
                            && !occupied.contains(cell)
                            && map.cell(**cell).is_some_and(|terrain| !terrain.blocked)
                    })
                    .map(|(&key, _)| key)
                    .ok_or_else(|| io::Error::other("not enough playable starting waypoints"))?;
                used.insert(start);
                occupied.insert(parts.starts[&start]);
                start
            };
            let cell = *parts
                .starts
                .get(&start)
                .ok_or_else(|| io::Error::other(format!("missing starting waypoint {start}")))?;
            houses.push(HouseSetup {
                side: player.side,
                alliance: player.team.map_or(32 + player.slot as u32, |v| v as u32),
            });
            setup.push(Command::Spawn {
                template,
                house: HouseId((houses.len() - 1) as u32),
                position: Position {
                    x: center_coordinate(cell.x),
                    y: center_coordinate(cell.y),
                },
            });
        }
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
        let map = Arc::new(map);
        let mut sim = Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map))
            .map_err(|e| io::Error::other(format!("initialization: {e:?}")))?;
        sim.step(&setup)
            .map_err(|e| io::Error::other(format!("setup: {e:?}")))?;
        Ok(Self {
            sim,
            rules: compiled.rules,
            map,
            setup,
            houses,
            terrain,
            waypoints: [(0, 0); 3],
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
                let pose = self.sim.spatial_pose(handle)?;
                Some(render_entity(
                    handle,
                    pose,
                    self.sim.facing(handle).unwrap_or(0),
                    self.sim.owner(handle)?,
                ))
            })
            .collect();
        RenderFramePacket {
            frame: self.sim.frame(),
            entities,
        }
    }

    pub fn step(&mut self, order: Option<Order>) -> Result<(), Box<dyn Error>> {
        self.step_command(order.map(Order::command).transpose()?)
    }

    pub(crate) fn step_command(&mut self, command: Option<Command>) -> Result<(), Box<dyn Error>> {
        let commands = command.as_slice();
        if let Some(capture) = &mut self.capture {
            capture.step(&mut self.sim, commands)?;
        } else {
            self.sim.step(commands).map_err(|error| {
                io::Error::other(format!("frame {}: {error:?}", self.sim.frame()))
            })?;
        }
        Ok(())
    }

    pub fn start_recording(&mut self) -> io::Result<()> {
        if self.sim.frame() != 1 || self.capture.is_some() {
            return Err(io::Error::other(
                "recording must start immediately after scenario setup",
            ));
        }
        self.capture = Some(Recorder::new(
            &self.rules,
            Arc::clone(&self.map),
            self.houses.clone(),
            self.setup.clone(),
        )?);
        Ok(())
    }

    pub fn finish_recording(&mut self) -> io::Result<Replay> {
        self.capture
            .take()
            .ok_or_else(|| io::Error::other("no active recording"))?
            .finish()
    }

    pub fn record_scripted(&mut self, frames: usize) -> Result<Replay, Box<dyn Error>> {
        if frames == 0 || frames > MAX_RECORDING_FRAMES {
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
        let imported = retail::load_retail_map(root, archive, entry)?;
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
            .any(|item| item.kind.is_order_rejection())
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
        let entities = self.sim.entities().map(|e| Handle(e.to_wire())).collect();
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

#[cfg(test)]
mod spawn_tests {
    use super::*;
    use engine_map::TerrainCell;

    #[test]
    fn snapshot_propagates_absolute_pose_and_layer_mapping() {
        assert_eq!(render_layer(engine_sim::Layer::Ground), Layer::Ground);
        assert_eq!(render_layer(engine_sim::Layer::Air), Layer::Air);
        assert_eq!(
            render_layer(engine_sim::Layer::Subterranean),
            Layer::Subterranean
        );
        let map = StaticMap::from_cells(
            (0..12)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 3,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let session = DemoSession::from_map(map, 1).unwrap();
        let entity = session.snapshot().entities[0];
        let id = EntityId::from_wire(entity.handle.0).unwrap();
        let pose = session.sim.spatial_pose(id).unwrap();
        assert_eq!(
            (entity.x, entity.y, entity.z),
            (
                pose.position.x.to_bits(),
                pose.position.y.to_bits(),
                engine_math::terrain_level_z(3).to_bits()
            )
        );
        assert_eq!(entity.z, pose.z.to_bits());
        assert_eq!(entity.layer, render_layer(pose.layer));
        assert_eq!(entity.surface_id, pose.surface_id);

        let different_pose = engine_sim::SpatialPose {
            position: Position {
                x: SimFixed::from_bits(-123),
                y: SimFixed::from_bits(456),
            },
            z: SimFixed::from_bits(-789),
            layer: engine_sim::Layer::Air,
            surface_id: 42,
        };
        let converted = render_entity(id, different_pose, 17, HouseId(2));
        assert_eq!((converted.x, converted.y, converted.z), (-123, 456, -789));
        assert_eq!((converted.layer, converted.surface_id), (Layer::Air, 42));
        assert_eq!((converted.facing, converted.house), (17, 2));
    }
    #[test]
    fn scene_uses_houses_starts_and_typed_overlay() {
        let map = StaticMap::from_cells(vec![
            (
                CellCoord { x: 1, y: 2 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 3, y: 4 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
        ])
        .unwrap();
        let config=super::super::cncnet::parse("[Settings]\nScenario=map.ini\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n[SpawnLocations]\nMulti1=0\nMulti2=1\n[HouseTeams]\nMulti1=2\nMulti2=2\n", "").unwrap();
        let bytes = b"[Waypoints]\n0=2001\n1=4003\n[Locomotor:Ground]\nSpeed=0.25\n";
        let session = DemoSession::from_match(map.clone(), &config, bytes).unwrap();
        assert_eq!(session.setup_sizes(), (2, 2));
        assert_eq!(session.houses[0].alliance, session.houses[1].alliance);
        assert_ne!(
            session.rules.fingerprint(),
            compile_ini("demo.ini", DEMO_RULES)
                .unwrap()
                .rules
                .fingerprint()
        );
        let invalid = b"[Waypoints]\n0=2001\n1=4003\n[Locomotor:Ground]\nSpeed=bad\n";
        assert!(DemoSession::from_match(map.clone(), &config, invalid).is_err());
        assert!(DemoSession::from_match(map, &config, b"[Waypoints]\n0=2001\n").is_err());
    }

    #[test]
    fn declared_capacity_limits_explicit_and_automatic_starts() {
        let map = StaticMap::from_cells(vec![
            (
                CellCoord { x: 1, y: 2 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 3, y: 4 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 5, y: 6 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
        ])
        .unwrap();
        let base = "[Settings]\nScenario=map.ini\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n";
        let two = super::super::cncnet::parse(base, "").unwrap();
        let bytes = b"[Basic]\nMaxPlayer=2\n[Waypoints]\n0=2001\n1=4003\n20=6005\n21=99999999\n";
        let session = DemoSession::from_match(map.clone(), &two, bytes).unwrap();
        assert_eq!(session.setup_sizes(), (2, 2));
        let explicit =
            super::super::cncnet::parse(&(base.to_owned() + "[SpawnLocations]\nMulti1=20\n"), "")
                .unwrap();
        let error = DemoSession::from_match(map.clone(), &explicit, bytes)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("exceeds map player range"), "{error}");
        let missing = b"[Basic]\nMaxPlayer=2\n[Waypoints]\n0=2001\n20=4003\n21=6005\n";
        let error = DemoSession::from_match(map.clone(), &two, missing)
            .err()
            .unwrap()
            .to_string();
        assert!(
            error.contains("not enough playable starting waypoints"),
            "{error}"
        );
        let too_many = super::super::cncnet::parse(
            "[Settings]\nScenario=map.ini\nAIPlayers=2\n[HouseHandicaps]\nMulti2=1\nMulti3=1\n",
            "",
        )
        .unwrap();
        let error = DemoSession::from_match(map, &too_many, bytes)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("map allows 2 players"), "{error}");
    }
    #[test]
    fn automatic_assignment_reserves_later_explicit_starts_and_skips_blocked() {
        let map = StaticMap::from_cells(vec![
            (
                CellCoord { x: 1, y: 2 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 3, y: 4 },
                TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            ),
            (
                CellCoord { x: 5, y: 6 },
                TerrainCell {
                    height: 0,
                    blocked: true,
                    edges: 15,
                },
            ),
        ])
        .unwrap();
        let config=super::super::cncnet::parse("[Settings]\nScenario=map.ini\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n[SpawnLocations]\nMulti2=0\n","").unwrap();
        let bytes = b"[Basic]\nMaxPlayer=3\n[Waypoints]\n0=2001\n1=6005\n2=4003\n";
        let session = DemoSession::from_match(map.clone(), &config, bytes).unwrap();
        assert!(
            matches!(session.setup[0],Command::Spawn{house:HouseId(0),position,..} if position.cell_floor()==CellCoord{x:3,y:4})
        );
        assert!(
            matches!(session.setup[1],Command::Spawn{house:HouseId(1),position,..} if position.cell_floor()==CellCoord{x:1,y:2})
        );
        let bad = super::super::cncnet::parse(
            "[Settings]\nScenario=map.ini\n[SpawnLocations]\nMulti1=1\n",
            "",
        )
        .unwrap();
        let error = DemoSession::from_match(map, &bad, bytes)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("blocked"), "{error}");
    }

    #[test]
    fn declared_capacity_can_expose_the_last_of_32_start_slots() {
        let map = StaticMap::from_cells(vec![(
            CellCoord { x: 1, y: 2 },
            TerrainCell {
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap();
        let config = super::super::cncnet::parse(
            "[Settings]\nScenario=map.ini\n[SpawnLocations]\nMulti1=31\n",
            "",
        )
        .unwrap();
        let extended = b"[Basic]\nMaxPlayer=32\n[Waypoints]\n31=2001\n";
        assert_eq!(
            DemoSession::from_match(map.clone(), &config, extended)
                .unwrap()
                .setup_sizes(),
            (1, 1)
        );
        let undeclared = b"[Waypoints]\n31=2001\n";
        assert!(DemoSession::from_match(map, &config, undeclared).is_err());
    }
}
