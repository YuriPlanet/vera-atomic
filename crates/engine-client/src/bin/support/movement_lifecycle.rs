// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Fixed, asset-independent movement and allocator replay scenario.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Recorder, Replay, ReplayError};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, MovementDiagnosticKind, Position, Sim};
use std::{io, sync::Arc};

const RULES: &str =
    "[Locomotor:T]\nMode=GroundTrack\nSpeed=1\n[Entity:Tank]\nLocomotor=T\n[Entity:Wall]\n";
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (-4..=8)
                .flat_map(|y| {
                    (-4..=8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                blocked: false,
                                height: 0,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}
fn position(x: i32, y: i32) -> Position {
    let center = |v| SimFixed::from_bits((i64::from(v) << 32) + (1 << 31));
    Position {
        x: center(x),
        y: center(y),
    }
}
fn house() -> Vec<HouseSetup> {
    vec![HouseSetup {
        side: 0,
        alliance: 0,
    }]
}

pub struct Observations {
    pub congested: bool,
    pub replaced: bool,
}
pub fn record() -> io::Result<(Replay, Observations)> {
    let compiled = compile_ini("movement-lifecycle.ini", RULES)
        .map_err(|e| io::Error::other(format!("{e:?}")))?;
    let wall = compiled.symbols.template("Wall").unwrap();
    let tank_template = compiled.symbols.template("Tank").unwrap();
    let spawn_wall = || Command::Spawn {
        template: wall,
        house: HouseId(0),
        position: position(1, 1),
    };
    let setup = vec![
        Command::Spawn {
            template: tank_template,
            house: HouseId(0),
            position: position(0, 1),
        },
        spawn_wall(),
    ];
    let map = map();
    let mut sim = Sim::try_new_on_map(compiled.rules.clone(), house(), Arc::clone(&map))
        .map_err(|e| io::Error::other(format!("{e:?}")))?;
    sim.step(&setup)
        .map_err(|e| io::Error::other(format!("{e:?}")))?;
    let tank = sim
        .entities()
        .find(|&id| sim.template(id) == Some(tank_template))
        .unwrap();
    let wall_handle = sim
        .entities()
        .find(|&id| sim.template(id) == Some(wall))
        .unwrap();
    let mut recorder = Recorder::new(&compiled.rules, Arc::clone(&map), house(), setup)?;
    let mut observations = Observations {
        congested: false,
        replaced: false,
    };
    for frame in 1..=500 {
        let commands = match frame {
            1 => vec![Command::Move {
                house: HouseId(0),
                entities: vec![tank],
                target: CellCoord { x: 2, y: 1 },
                append: false,
            }],
            2 => vec![Command::Patrol {
                house: HouseId(0),
                entities: vec![tank],
                points: vec![CellCoord { x: 3, y: 2 }, CellCoord { x: 2, y: 1 }],
                append: true,
            }],
            100 => vec![
                Command::Despawn {
                    entity: wall_handle,
                },
                spawn_wall(),
            ],
            200 => vec![Command::Move {
                house: HouseId(0),
                entities: vec![tank],
                target: CellCoord { x: 4, y: 4 },
                append: false,
            }],
            _ => vec![],
        };
        recorder.step(&mut sim, &commands)?;
        observations.congested |= sim
            .movement_diagnostics()
            .iter()
            .any(|d| d.kind == MovementDiagnosticKind::Congested);
        if frame == 100 {
            observations.replaced = !sim.is_alive(wall_handle)
                && sim.entities().any(|id| {
                    sim.template(id) == Some(wall) && sim.position(id) == Some(position(1, 1))
                });
        }
    }
    Ok((recorder.finish()?, observations))
}
pub fn verify(replay: &Replay) -> Result<Vec<u64>, ReplayError> {
    let rules = compile_ini("movement-lifecycle.ini", RULES)
        .expect("valid scenario rules")
        .rules;
    replay.verify_on_map(rules, map())
}

pub fn matches_golden(hashes: &[u64]) -> bool {
    matches_fixture(
        hashes,
        include_str!("../../../tests/fixtures/movement-lifecycle-hashes.txt"),
    )
}

fn matches_fixture(hashes: &[u64], fixture: &str) -> bool {
    let actual: String = hashes.iter().map(|h| format!("{h:016x}\n")).collect();
    actual.lines().eq(fixture.lines())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn movement_lifecycle_replay_has_golden_and_first_changed_frame_200() {
        let (replay, observed) = record().unwrap();
        assert!(observed.congested, "expected congestion");
        assert!(
            observed.replaced,
            "expected a replacement and a stale old ID"
        );
        let hashes = verify(&replay).unwrap();
        assert_eq!(hashes.len(), 500);
        let crlf = hashes
            .iter()
            .map(|h| format!("{h:016x}\r\n"))
            .collect::<String>();
        assert!(matches_fixture(&hashes, &crlf));
        let actual: String = hashes.iter().map(|h| format!("{h:016x}\n")).collect();
        if std::env::var_os("UPDATE_MOVEMENT_REPLAY_FIXTURE").is_some() {
            std::fs::write(
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/movement-lifecycle-hashes.txt"
                ),
                actual,
            )
            .unwrap();
        } else {
            assert!(matches_golden(&hashes));
        }
        let mut edited = replay.clone();
        let Command::Move { target, .. } = &mut edited.frame_commands_mut(199).unwrap()[0] else {
            panic!("expected move")
        };
        target.x = 5;
        assert!(matches!(
            verify(&edited),
            Err(ReplayError::Diverged { frame: 200, .. })
        ));
    }
}
