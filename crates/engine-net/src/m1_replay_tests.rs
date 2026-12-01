use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};

use super::{Replay, ReplayError, ReplayWorld};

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

static NEXT_RECORDING: AtomicUsize = AtomicUsize::new(0);

fn recording_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "vera-atomic-replay-{}-{}",
        std::process::id(),
        NEXT_RECORDING.fetch_add(1, Ordering::Relaxed)
    ))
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
