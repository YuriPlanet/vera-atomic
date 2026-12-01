use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_sim::Command;

use crate::support::demo::{DemoSession, Order};
use engine_net::{Replay, ReplayError};

fn synthetic_map(altered: bool) -> StaticMap {
    let cells = (-10..55)
        .flat_map(|y| {
            (-10..55).map(move |x| {
                let blocked = (x == 9 && y < 1) || (x == -10 && y == -10 && altered);
                (
                    CellCoord { x, y },
                    TerrainCell {
                        blocked,
                        height: 0,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    StaticMap::from_cells(cells).unwrap()
}

#[test]
fn movement_replay_checks_one_thousand_frames_and_first_changed_frame() {
    let mut original = DemoSession::from_map(synthetic_map(false), 1_000).unwrap();
    let replay = original.record_scripted(1_000).unwrap();
    let progress = original.progress();
    assert_eq!(progress.live, 1_000);
    assert!(progress.arrived > 0 && progress.cycled > 0, "{progress:?}");

    let fresh = DemoSession::from_map(synthetic_map(false), 1_000).unwrap();
    let hashes = replay
        .verify_legacy_hashes_on_map(fresh.rules.clone(), Arc::clone(&fresh.map))
        .unwrap();
    if let Some(path) = std::env::var_os("VERA_M1_LEGACY_REPLAY") {
        let historical = Replay::read_file(path).unwrap();
        assert_eq!(fresh.verify(&historical).unwrap(), hashes);
    }
    assert_eq!(hashes.len(), 1_000);
    let actual: String = hashes.iter().map(|hash| format!("{hash:016x}\n")).collect();
    if std::env::var_os("UPDATE_M1_REPLAY_FIXTURE").is_some() {
        fs::write(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../engine-net/tests/fixtures/m1-replay-hashes.txt"
            ),
            actual,
        )
        .unwrap();
    } else {
        assert!(actual.lines().eq(
            include_str!("../../../../engine-net/tests/fixtures/m1-replay-hashes.txt").lines()
        ));
    }

    let mut edited = replay.clone();
    let commands = edited.frame_commands_mut(1).unwrap();
    let Command::Patrol { points, .. } = &mut commands[0] else {
        panic!("expected patrol");
    };
    points[0].x += 1;
    assert!(matches!(
        fresh.verify(&edited),
        Err(ReplayError::Diverged { frame: 2, .. })
    ));
    let changed_map = DemoSession::from_map(synthetic_map(true), 1_000).unwrap();
    assert!(matches!(
        changed_map.verify(&replay),
        Err(ReplayError::MapMismatch { .. })
    ));
}

static NEXT_RECORDING: AtomicUsize = AtomicUsize::new(0);

fn recording_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "vera-atomic-replay-{}-{}",
        std::process::id(),
        NEXT_RECORDING.fetch_add(1, Ordering::Relaxed)
    ))
}

#[test]
fn on_disk_round_trip_and_truncated_recording() {
    let mut scene = DemoSession::from_map(synthetic_map(false), 8).unwrap();
    let replay = scene.record_scripted(80).unwrap();
    let path = recording_path();
    replay.write_file(&path).unwrap();
    let original = fs::read(&path).unwrap();
    assert_eq!(
        replay.write_file(&path).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&path).unwrap(), original);
    let saved = Replay::read_file(&path).unwrap();
    assert_eq!(scene.verify(&saved).unwrap().len(), 80);
    let mut bytes = fs::read(&path).unwrap();
    bytes.pop();
    fs::write(&path, bytes).unwrap();
    assert!(Replay::read_file(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn empty_or_out_of_range_recording_does_not_advance_simulation() {
    use engine_render_proto::Handle;
    let mut scene = DemoSession::from_map(synthetic_map(false), 8).unwrap();
    scene.start_recording().unwrap();
    let before = scene.state_hash();
    let target = scene.waypoints()[0];
    let result = scene.step(Some(Order::Move {
        entities: vec![Handle(engine_sim::MAX_ENTITIES as u64)],
        target,
        append: false,
    }));
    assert!(result.is_err());
    assert_eq!(scene.state_hash(), before);
    assert!(scene.finish_recording().is_err());
}
