use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};

use super::{DemoSession, Replay, ReplayError, ReplayWorld};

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
    let hashes = fresh.verify(&replay).unwrap();
    assert_eq!(hashes.len(), 1_000);
    let actual: String = hashes.iter().map(|hash| format!("{hash:016x}\n")).collect();
    if std::env::var_os("UPDATE_M1_REPLAY_FIXTURE").is_some() {
        fs::write(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/m1-replay-hashes.txt"
            ),
            actual,
        )
        .unwrap();
    } else {
        assert!(
            actual
                .lines()
                .eq(include_str!("../tests/fixtures/m1-replay-hashes.txt").lines())
        );
    }

    let mut edited = replay.clone();
    let commands = &mut edited.frames[1];
    let super::Command::Patrol { points, .. } = &mut commands[0] else {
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
fn batched_events_round_trip_through_recording_and_report_first_changed_frame() {
    let ini = "\
[Tag:Gate]
[Tag:Ready]
[Counter:Progress]
Scope=Entity
Min=0
Max=10
Initial=0
[Entity:Drone]
Events=Grow,Rebate,Mark
[Event:Grow]
Event=OnSpawn
Condition=Cond_HasTag(Self,Gate,false)
Effect=Eff_SetTag(Self,Gate,true),Eff_AddCounter(Self,Progress,3)
[Event:Rebate]
Event=OnSpawn
Condition=Cond_HasTag(Self,Gate,false)
Effect=Eff_AddCounter(Self,Progress,-1)
[Event:Mark]
Event=OnCounterChanged(Progress)
Condition=Cond_CounterGTE(Self,Progress,3)
Effect=Eff_SetTag(Self,Ready,true)
";
    let compiled = compile_ini("event-replay.ini", ini).unwrap();
    let rules = compiled.rules;
    let map = Arc::new(synthetic_map(false));
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let center = SimFixed::from_bits((1 << 32) + (1 << 31));
    let spawn = Command::Spawn {
        template: compiled.symbols.template("Drone").unwrap(),
        house: HouseId(0),
        position: Position {
            x: center,
            y: center,
        },
    };
    let counter = compiled.symbols.counter("Progress").unwrap();
    let ready = compiled.symbols.tag("Ready").unwrap();
    let setup = vec![spawn.clone()];
    let mut sim = Sim::try_new_on_map(rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    sim.step(&setup).unwrap();
    let first = sim.entities().next().unwrap();
    let mut frames = vec![vec![], vec![Command::Despawn { entity: first }, spawn]];
    let mut expected = Vec::new();
    for frame in &frames {
        sim.step(frame).unwrap();
        expected.push(sim.state_hash());
    }
    let replacement = sim.entities().next().unwrap();
    let target = ScopeTarget::Entity(replacement);
    assert_eq!(replacement.slot, first.slot);
    assert_ne!(replacement.generation, first.generation);
    assert!(!sim.is_alive(first));
    assert_eq!(sim.counter(target, counter), Some(2));
    assert!(!sim.has_tag(target, ready));

    frames.push(vec![Command::AddCounter {
        target,
        counter,
        delta: 1,
    }]);
    sim.step(&frames[2]).unwrap();
    assert!(sim.has_tag(target, ready));
    expected.push(sim.state_hash());

    let mut replay = Replay::new(&rules, 1, setup, frames);
    replay.world = Some(ReplayWorld {
        map_fingerprint: map.fingerprint(),
        houses,
        expected: expected.clone(),
    });
    let path = recording_path();
    replay.write_file(&path).unwrap();
    let mut saved = Replay::read_file(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(
        saved
            .verify_on_map(rules.clone(), Arc::clone(&map))
            .unwrap(),
        expected
    );

    let Command::AddCounter { delta, .. } = &mut saved.frames[2][0] else {
        panic!("expected a counter command");
    };
    *delta = -1;
    assert!(matches!(
        saved.verify_on_map(rules, map),
        Err(ReplayError::Diverged { frame: 3, .. })
    ));
}

#[test]
fn empty_or_out_of_range_recording_does_not_advance_simulation() {
    use engine_render_proto::Handle;
    let mut scene = DemoSession::from_map(synthetic_map(false), 8).unwrap();
    scene.start_recording().unwrap();
    let before = scene.state_hash();
    let target = scene.waypoints()[0];
    let result = scene.step(Some(super::Order::Move {
        entities: vec![Handle {
            slot: engine_sim::MAX_ENTITIES as u32,
            generation: 0,
        }],
        target,
        append: false,
    }));
    assert!(result.is_err());
    assert_eq!(scene.state_hash(), before);
    assert!(scene.finish_recording().is_err());
}
