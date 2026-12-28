// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Replay, ReplayError};
use engine_schema::compile_ini;
use engine_sim::{EntityId, HouseId, HouseSetup, Position};

// Runtime INI: two ordinary, independently targeted player Move commands.
const RULES: &str = r#"[Locomotor:Walk]
Mode=Ground
SpeedPerTick=0.78125
[Entity:Unit]
Locomotor=Walk
"#;

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1_i64 << 31)),
    }
}

fn session() -> (SessionHost, [EntityId; 2]) {
    let compiled = compile_ini("formation-batch.ini", RULES).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let map = StaticMap::from_cells(
        (0..5)
            .flat_map(|y| {
                (0..6).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let setup = [1, 3]
        .map(|y| Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: position(1, y),
        })
        .to_vec();
    let host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        setup,
    )
    .unwrap();
    let ids: Vec<_> = host.sim().entities().collect();
    assert_eq!(ids.len(), 2);
    (host, [ids[0], ids[1]])
}

#[test]
fn moves_batch_steps_once_and_recording_replays_each_frame() {
    let (mut host, units) = session();
    host.start_recording().unwrap();
    let initial_frame = host.sim().frame();
    assert!(
        PendingInput::Moves(Vec::new())
            .resolve(&host)
            .unwrap()
            .is_none()
    );
    assert_eq!(host.sim().frame(), initial_frame);

    let moves: Vec<_> = units
        .into_iter()
        .zip([1, 3])
        .map(|(unit, y)| Command::Move {
            house: HouseId(0),
            entities: vec![unit],
            target: CellCoord { x: 4, y },
            append: false,
        })
        .collect();
    let (resolved, submission) = PendingInput::Moves(moves.clone())
        .resolve(&host)
        .unwrap()
        .unwrap();
    assert!(submission.is_none());
    assert_eq!(resolved, moves);
    host.step(&resolved).unwrap();
    assert_eq!(host.sim().frame(), initial_frame + 1);
    assert_eq!(host.sim().movement_work().orders_accepted, 2);
    for (unit, y) in units.into_iter().zip([1, 3]) {
        let moved = host.sim().position(unit).unwrap();
        assert!(moved.x > position(1, y).x);
        assert_eq!(moved.y, position(1, y).y);
    }
    let mut hashes = vec![host.sim().state_hash()];
    for _ in 0..12 {
        host.step(&[]).unwrap();
        hashes.push(host.sim().state_hash());
    }
    for (unit, y) in units.into_iter().zip([1, 3]) {
        assert_eq!(host.sim().position(unit), Some(position(4, y)));
        assert_eq!(host.sim().movement_status(unit).unwrap().arrivals, 1);
    }
    let replay = host.finish_recording().unwrap();
    let path = std::env::temp_dir().join(format!(
        "vera-formation-batch-{}.vareplay",
        std::process::id()
    ));
    replay.write_file(&path).unwrap();
    let restored = Replay::read_file(&path);
    std::fs::remove_file(&path).unwrap();
    let mut restored = restored.unwrap();
    assert_eq!(restored.frame_count(), hashes.len());
    assert_eq!(
        restored.frame_commands_mut(0).unwrap().as_slice(),
        moves.as_slice()
    );
    assert_eq!(host.verify(&restored).unwrap(), hashes);

    let Command::Move { target, .. } = &mut restored.frame_commands_mut(0).unwrap()[0] else {
        panic!("first recorded command must be a move");
    };
    *target = CellCoord { x: 1, y: 0 };
    assert!(matches!(
        host.verify(&restored),
        Err(ReplayError::Diverged { frame: 1, .. })
    ));
}

#[test]
fn split_movement_feedback_retains_both_outcomes_independently_of_order() {
    for reject_first in [true, false] {
        let (mut host, [a, b]) = session();
        let mut commands = [
            Command::Move {
                house: HouseId(0),
                entities: vec![a],
                target: CellCoord { x: 4, y: 1 },
                append: false,
            },
            Command::Move {
                house: HouseId(0),
                entities: vec![b],
                target: CellCoord { x: -4, y: 3 },
                append: false,
            },
        ];
        if reject_first {
            commands.reverse();
        }
        let receipts = host.step_with_ability_receipts(&commands).unwrap();
        let outcomes = submission_feedback(&commands, &receipts)
            .map(|(_, reason)| reason.is_some())
            .collect::<Vec<_>>();
        assert_eq!(outcomes, [reject_first, !reject_first]);
        assert_eq!(host.sim().movement_work().orders_accepted, 1);
    }
}
