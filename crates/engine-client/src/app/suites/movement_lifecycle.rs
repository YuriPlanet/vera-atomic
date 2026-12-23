// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Fixed, asset-independent movement, production and allocator replay scenario.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Recorder, Replay, ReplayError};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::{io, sync::Arc};

const RULES: &str = "\
[Locomotor:T]
Mode=Ground
SpeedPerTick=1.5625
[Entity:Tank]
Locomotor=T
[Entity:Wall]
[Entity:Factory]
Abilities=Build
[Entity:Output]
Events=CountProduction
[Entity:ExitBlocker]
[Tag:Radar]
[Tag:FactoryLinked]
[Entity:RadarState]
Tags=Radar
[Entity:RewardFactory]
Abilities=Reward
[Entity:RewardOutput]
[Counter:Funds]
Scope=House
Min=0
Max=100
Initial=100
[Counter:Produced]
Scope=House
Min=0
Max=4
Initial=0
[Counter:Progress]
Scope=House
Min=0
Max=4
Initial=0
[Ability:Build]
TriggerMode=Active
QueueManager=Single
ChargeModifier=BuildSpeed
ChargeTime=3
CostMode=Prepay
Cost=Funds(50)
ProduceEntity=Output
DataLink=FactoryLink
[DataLink:FactoryLink]
OnSourceLost=Keep
Condition=Cond_HasTag(Source,Factory)
ApplyToChild=Eff_SetTag(Child,FactoryLinked,true)
[QueueManager:Single]
Capacity=1
ExitOffsets=Offset(1,0)
[Ability:Reward]
TriggerMode=Auto
StartCondition=Cond_OwnerHasEntityWithTag(Radar)
QueueManager=Single
ChargeModifier=BuildSpeed
ChargeTime=2
CostMode=Prepay
Cost=Progress(1)
ProduceEntity=RewardOutput
[Event:CountProduction]
Event=OnProducedFromFactory
Effect=Eff_AddCounter(CasterHouse,Produced,1),Eff_AddCounter(CasterHouse,Progress,1)
";
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (-4..=8)
                .flat_map(|y| {
                    (-4..=8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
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
    pub detoured: bool,
    pub wall_avoided: bool,
    pub initial_arrived: bool,
    pub patrolled: bool,
    pub replaced: bool,
    pub paid_while_exit_blocked: bool,
    pub produced: bool,
    pub reward_produced: bool,
    pub cancelled_refunded: bool,
    pub removed_factory_refunded: bool,
    pub factory_link_kept: bool,
}
pub fn record() -> io::Result<(Replay, Observations)> {
    record_with_workers(None)
}

pub fn record_with_workers(workers: Option<usize>) -> io::Result<(Replay, Observations)> {
    let compiled = compile_ini("movement-lifecycle.ini", RULES)
        .map_err(|e| io::Error::other(format!("{e:?}")))?;
    let wall = compiled.symbols.template("Wall").unwrap();
    let tank_template = compiled.symbols.template("Tank").unwrap();
    let factory_template = compiled.symbols.template("Factory").unwrap();
    let exit_blocker = compiled.symbols.template("ExitBlocker").unwrap();
    let output = compiled.symbols.template("Output").unwrap();
    let reward_output = compiled.symbols.template("RewardOutput").unwrap();
    let reward_factory = compiled.symbols.template("RewardFactory").unwrap();
    let radar = compiled.symbols.template("RadarState").unwrap();
    let build = compiled.symbols.ability("Build").unwrap();
    let funds = compiled.symbols.counter("Funds").unwrap();
    let produced = compiled.symbols.counter("Produced").unwrap();
    let progress = compiled.symbols.counter("Progress").unwrap();
    let link_tag = compiled.symbols.tag("FactoryLinked").unwrap();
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
        Command::Spawn {
            template: factory_template,
            house: HouseId(0),
            position: position(6, -2),
        },
        Command::Spawn {
            template: exit_blocker,
            house: HouseId(0),
            position: position(7, -2),
        },
        Command::Spawn {
            template: reward_factory,
            house: HouseId(0),
            position: position(6, -4),
        },
        Command::Spawn {
            template: radar,
            house: HouseId(0),
            position: position(4, -4),
        },
    ];
    let map = map();
    let mut sim = Sim::try_new_on_map(compiled.rules.clone(), house(), Arc::clone(&map))
        .map_err(|e| io::Error::other(format!("{e:?}")))?;
    super::set_workers(&mut sim, workers);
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
    let factory = sim
        .entities()
        .find(|&id| sim.template(id) == Some(factory_template))
        .unwrap();
    let blocked_exit = sim
        .entities()
        .find(|&id| sim.template(id) == Some(exit_blocker))
        .unwrap();
    let mut recorder = Recorder::new(&compiled.rules, Arc::clone(&map), house(), setup)?;
    let mut observations = Observations {
        detoured: false,
        wall_avoided: true,
        initial_arrived: false,
        patrolled: false,
        replaced: false,
        paid_while_exit_blocked: false,
        produced: false,
        reward_produced: false,
        cancelled_refunded: false,
        removed_factory_refunded: false,
        factory_link_kept: false,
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
            10 | 55 | 90 => vec![Command::RequestAbility {
                house: HouseId(0),
                caster: factory.into(),
                ability: build,
            }],
            18 => vec![Command::Despawn {
                entity: blocked_exit,
            }],
            56 => vec![Command::CancelOperation {
                house: HouseId(0),
                operation: engine_sim::OperationId::EntityProduction {
                    entity: factory,
                    order: sim.production_queue(factory)[0].id,
                },
            }],
            95 => vec![Command::Despawn { entity: factory }],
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
        if let (Some(position), Some(status)) = (sim.position(tank), sim.movement_status(tank)) {
            let cell = position.cell_floor();
            if sim.is_alive(wall_handle) {
                observations.wall_avoided &= cell != (CellCoord { x: 1, y: 1 });
                observations.detoured |= status.arrivals == 0 && cell.y != 1;
            }
            observations.initial_arrived |= sim.is_alive(wall_handle)
                && status.arrivals == 1
                && cell == (CellCoord { x: 2, y: 1 });
            observations.patrolled |= status.cycles > 0;
        }
        let scope = ScopeTarget::House(HouseId(0));
        match frame {
            17 => {
                observations.paid_while_exit_blocked = sim.counter(scope, funds) == Some(50)
                    && sim.counter(scope, produced) == Some(0);
            }
            30 => {
                observations.produced = sim.counter(scope, produced) == Some(1)
                    && sim.entities().any(|entity| {
                        sim.template(entity) == Some(output)
                            && sim.position(entity) == Some(position(7, -2))
                    });
                observations.reward_produced = sim.counter(scope, progress) == Some(0)
                    && sim
                        .entities()
                        .filter(|&id| sim.template(id) == Some(reward_output))
                        .count()
                        == 1;
            }
            56 => {
                observations.cancelled_refunded = sim.counter(scope, funds) == Some(50)
                    && sim.production_queue(factory).is_empty();
            }
            95 => {
                observations.removed_factory_refunded = sim.counter(scope, funds) == Some(50)
                    && sim.counter(scope, produced) == Some(1);
                observations.factory_link_kept = !sim.is_alive(factory)
                    && sim.entities().any(|entity| {
                        sim.template(entity) == Some(output)
                            && sim.has_tag(ScopeTarget::Entity(entity), link_tag)
                    });
            }
            _ => {}
        }
        if frame == 100 {
            observations.replaced = !sim.is_alive(wall_handle)
                && sim.entities().any(|id| {
                    sim.template(id) == Some(wall) && sim.position(id) == Some(position(1, 1))
                });
        }
    }
    if !(observations.paid_while_exit_blocked
        && observations.produced
        && observations.reward_produced
        && observations.cancelled_refunded
        && observations.removed_factory_refunded
        && observations.factory_link_kept)
    {
        return Err(io::Error::other(
            "production observations do not match the movement replay scenario",
        ));
    }
    Ok((recorder.finish()?, observations))
}
pub fn verify(replay: &Replay) -> Result<Vec<u64>, ReplayError> {
    verify_with_workers(replay, None)
}

pub fn verify_with_workers(
    replay: &Replay,
    workers: Option<usize>,
) -> Result<Vec<u64>, ReplayError> {
    let rules = compile_ini("movement-lifecycle.ini", RULES)
        .expect("valid scenario rules")
        .rules;
    match workers {
        Some(workers) => replay.verify_on_map_with_workers(rules, map(), workers),
        None => replay.verify_on_map(rules, map()),
    }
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
        assert!(
            observed.detoured,
            "expected a detour before the first arrival"
        );
        assert!(
            observed.wall_avoided,
            "the living wall must remain occupied"
        );
        assert!(
            observed.initial_arrived,
            "expected the first Move to arrive"
        );
        assert!(observed.patrolled, "expected the queued Patrol to cycle");
        assert!(
            observed.replaced,
            "expected a replacement and a stale old ID"
        );
        assert!(observed.paid_while_exit_blocked);
        assert!(observed.produced);
        assert!(observed.reward_produced);
        assert!(observed.cancelled_refunded);
        assert!(observed.removed_factory_refunded);
        let hashes = verify(&replay).unwrap();
        assert_eq!(hashes.len(), 500);
        let rules = compile_ini("movement-lifecycle.ini", RULES).unwrap().rules;
        assert!(matches!(
            replay.verify_on_map_with_workers(rules, map(), 0),
            Err(ReplayError::InvalidWorkers(0))
        ));
        let crlf = hashes
            .iter()
            .map(|h| format!("{h:016x}\r\n"))
            .collect::<String>();
        assert!(matches_fixture(&hashes, &crlf));
        let actual: String = hashes.iter().map(|h| format!("{h:016x}\n")).collect();
        if std::env::var("VERA_UPDATE_GOLDEN").as_deref() == Ok("1") {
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
