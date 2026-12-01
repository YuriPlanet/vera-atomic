use engine_math::SimFixed;
use engine_net::{Replay, ReplayError};
use engine_schema::{Compilation, IniLayer, compile_ini, compile_layers};
use engine_sim::{
    HouseId, LegacyCommand as Command, LegacyEntityRef, LegacyScopeTarget as ScopeTarget, Position,
    StepError,
};

const RULES: &str = "\
[Tag:Ready]
[Tag:Marked]
[Counter:Count]
Scope=Entity
Min=0
Max=10000
Initial=0
[Counter:Total]
Scope=House
Min=0
Max=10000
Initial=0
[Entity:Drone]
Tags=Ready
Events=Grow,Mark
[Event:Grow]
Event=OnSpawn
Condition=Cond_HasTag(Self,Ready)
Effect=Eff_AddCounter(Self,Count,1)
[Event:Mark]
Event=OnCounterChanged(Count)
Condition=Cond_CounterGTE(Self,Count,2)
Effect=Eff_SetTag(Self,Marked,true)
";

fn compile() -> Compilation {
    compile_ini("replay.ini", RULES).expect("valid synthetic rules")
}

fn scenario(compiled: &Compilation, changed: bool) -> Replay {
    let template = compiled.symbols.template("Drone").unwrap();
    let count = compiled.symbols.counter("Count").unwrap();
    let total = compiled.symbols.counter("Total").unwrap();
    let spawn = |house, x| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_int(x),
            y: SimFixed::from_int(-x),
        },
    };
    let setup = vec![spawn(0, 1), spawn(1, 2)];
    let mut frames = vec![Vec::new(); 1000];
    for frame in 1..=1000 {
        if frame % 10 == 0 {
            frames[frame - 1].push(Command::AddCounter {
                target: ScopeTarget::Entity(LegacyEntityRef {
                    slot: 0,
                    generation: 0,
                }),
                counter: count,
                delta: if changed && frame == 400 { 2 } else { 1 },
            });
        }
        if frame % 17 == 0 {
            frames[frame - 1].push(Command::AddCounter {
                target: ScopeTarget::House(HouseId(1)),
                counter: total,
                delta: 3,
            });
        }
    }
    frames[99].push(spawn(0, 9));
    frames[129].push(Command::Despawn {
        entity: LegacyEntityRef {
            slot: 2,
            generation: 0,
        },
    });
    frames[299].push(spawn(1, 13));
    frames[699].push(Command::Despawn {
        entity: LegacyEntityRef {
            slot: 2,
            generation: 1,
        },
    });
    Replay::new_legacy(&compiled.rules, 2, setup, frames)
}

#[test]
fn replay_baseline() {
    let compiled = compile();
    let hashes = scenario(&compiled, false).run(compiled.rules).unwrap();
    assert_eq!(hashes.len(), 1000);
    let actual = hashes
        .iter()
        .map(|hash| format!("{hash:016x}\n"))
        .collect::<String>();
    if std::env::var("UPDATE_REPLAY_FIXTURE").as_deref() == Ok("1") {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/replay-hashes.txt");
        std::fs::write(path, actual).expect("write replay fixture");
    } else {
        let expected: Vec<_> = include_str!("fixtures/replay-hashes.txt").lines().collect();
        let actual: Vec<_> = actual.lines().collect();
        assert_eq!(actual.len(), expected.len(), "fixture frame count");
        for (index, (actual, expected)) in actual.iter().zip(expected.iter()).enumerate() {
            assert_eq!(actual, expected, "fixture differs at frame {}", index + 1);
        }
    }
}

#[test]
fn changed_input_first_diverges_at_its_frame() {
    let compiled = compile();
    let original = scenario(&compiled, false)
        .run(compiled.rules.clone())
        .unwrap();
    let changed = scenario(&compiled, true).run(compiled.rules).unwrap();
    assert_eq!(
        original
            .iter()
            .zip(changed.iter())
            .position(|(a, b)| a != b),
        Some(399)
    );
}

#[test]
fn reports_rule_mismatch_and_step_location() {
    let compiled = compile();
    let other = compile_ini("other.ini", &RULES.replace("Max=10000", "Max=9999")).unwrap();
    let replay = scenario(&compiled, false);
    assert!(matches!(
        replay.run(other.rules),
        Err(ReplayError::RulesMismatch { .. })
    ));
    let invalid = Command::Despawn {
        entity: LegacyEntityRef {
            slot: 42,
            generation: 0,
        },
    };
    let replay = Replay::new_legacy(&compiled.rules, 2, vec![invalid.clone()], vec![]);
    assert!(matches!(
        replay.run(compiled.rules.clone()),
        Err(ReplayError::Setup(StepError::InvalidLegacyEntity(_)))
    ));
    let replay = Replay::new_legacy(&compiled.rules, 2, vec![], vec![vec![], vec![invalid]]);
    assert!(matches!(
        replay.run(compiled.rules),
        Err(ReplayError::Frame {
            frame: 2,
            source: StepError::InvalidLegacyEntity(_)
        })
    ));
}

#[test]
fn reports_an_unsupported_attached_event_at_initialization() {
    let compiled = compile_layers(&[IniLayer {
        name: "future-event.ini",
        text: "[Entity:Drone]\nEvents=OnHit\n[Event:OnHit]\nEvent=OnPreTakeDamage\n",
    }])
    .expect("future events are valid static rules");
    let replay = Replay::new_legacy(&compiled.rules, 1, vec![], vec![]);
    assert!(matches!(
        replay.run(compiled.rules),
        Err(ReplayError::Initialization(_))
    ));
}
