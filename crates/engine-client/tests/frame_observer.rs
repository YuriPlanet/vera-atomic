// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use engine_client::session::SessionHost;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, FrameObserver, FramePhase, FrameStats, HouseId, HouseSetup, Position};

#[derive(Default)]
struct Observer {
    phases: Vec<FramePhase>,
    stats: Vec<FrameStats>,
}

impl FrameObserver for Observer {
    fn transition(&mut self, phase: FramePhase, stats: FrameStats) {
        self.phases.push(phase);
        self.stats.push(stats);
    }
}

fn position(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((y << 32) + (1_i64 << 31)),
    }
}

#[test]
fn recording_snapshot_does_not_interrupt_simulation() {
    let mut host = scene();
    host.start_persistent_recording().unwrap();
    host.step(&[]).unwrap();
    let first_hash = host.sim().state_hash();
    let first = host.snapshot_recording().unwrap();
    assert_eq!(first.frame_count(), 1);
    assert_eq!(host.verify(&first).unwrap().last(), Some(&first_hash));
    host.step(&[]).unwrap();
    let second = host.snapshot_recording().unwrap();
    assert_eq!(second.frame_count(), 2);
    assert_eq!(
        host.verify(&second).unwrap().last(),
        Some(&host.sim().state_hash())
    );
    assert_eq!(first.frame_count(), 1);
}

fn scene() -> SessionHost {
    let ini = "\
[Locomotor:T]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Shooter]\nLocomotor=T\nAbilities=Shot\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=5\n\
\
[Ability:Shot]\nSearchArea=Aim\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,1)\n";
    let compiled = compile_ini("frame-observer.ini", ini).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let map = StaticMap::from_cells(
        (0..8)
            .flat_map(|y| {
                (0..12).map(move |x| {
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
    SessionHost::new(
        map,
        compiled,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        vec![
            Command::Spawn {
                template: shooter,
                house: HouseId(0),
                position: position(1, 1),
            },
            Command::Spawn {
                template: victim,
                house: HouseId(1),
                position: position(8, 1),
            },
        ],
    )
    .unwrap()
}

#[test]
fn observed_frames_match_normal_frames_with_commands_and_combat() {
    let mut observed = scene();
    let mut normal = scene();
    let actor = observed.sim().entities().next().unwrap();
    let victim = observed.sim().entities().nth(1).unwrap();
    assert_eq!(observed.sim().state_hash(), normal.sim().state_hash());
    let mut observer = Observer::default();
    let expected = [
        FramePhase::Commands,
        FramePhase::RootEvents,
        FramePhase::Ground,
        FramePhase::VectorBody,
        FramePhase::CellEvents,
        FramePhase::VectorProjectile,
        FramePhase::Economy,
        FramePhase::WeaponValidation,
        FramePhase::Production,
        FramePhase::Abilities,
        FramePhase::Weapons,
        FramePhase::EcaStatus,
        FramePhase::AutoProduction,
        FramePhase::End,
    ];
    let mut saw_candidate = false;
    for frame in 0..40 {
        let commands = if frame == 0 {
            vec![Command::Move {
                house: HouseId(0),
                entities: vec![actor],
                target: CellCoord { x: 4, y: 1 },
                append: false,
            }]
        } else {
            Vec::new()
        };
        observer.phases.clear();
        observer.stats.clear();
        observed.step_observed(&commands, &mut observer).unwrap();
        normal.step(&commands).unwrap();
        assert_eq!(
            observed.sim().state_hash(),
            normal.sim().state_hash(),
            "frame {frame}"
        );
        assert_eq!(observer.phases, expected, "frame {frame}");
        assert_eq!(observer.stats.len(), expected.len());
        assert_eq!(observer.stats[0], FrameStats::default());
        for pair in observer.stats.windows(2) {
            assert!(pair[0].weapon_candidates <= pair[1].weapon_candidates);
            assert!(pair[0].weapon_budget_units <= pair[1].weapon_budget_units);
            assert!(pair[0].production_due_processed <= pair[1].production_due_processed);
            assert!(
                pair[0].production_charge_due_processed <= pair[1].production_charge_due_processed
            );
            assert!(pair[0].ability_due_processed <= pair[1].ability_due_processed);
            assert!(pair[0].ability_charge_due_processed <= pair[1].ability_charge_due_processed);
        }
        saw_candidate |= observer.stats.last().unwrap().weapon_candidates > 0;
    }
    assert!(saw_candidate, "observed the real target search");
    assert!(
        observed.sim().health(victim).unwrap().0 < 100,
        "the scene exercised combat"
    );
}

#[test]
fn recording_rejects_observation_before_advancing_and_remains_usable() {
    let mut host = scene();
    host.start_recording().unwrap();
    let frame = host.sim().frame();
    let hash = host.sim().state_hash();
    let mut observer = Observer::default();
    assert!(host.step_observed(&[], &mut observer).is_err());
    assert_eq!(host.sim().frame(), frame);
    assert_eq!(host.sim().state_hash(), hash);
    assert!(observer.phases.is_empty());
    host.step(&[]).unwrap();
    let replay = host.finish_recording().unwrap();
    assert_eq!(replay.frame_count(), 1);
    assert_eq!(
        host.verify(&replay).unwrap().last().copied(),
        Some(host.sim().state_hash())
    );
}

#[test]
fn observation_and_rule_trace_coexist_without_changing_records_or_hashes() {
    let mut observed = scene();
    let mut normal = scene();
    observed.set_inspection_enabled(true);
    normal.set_inspection_enabled(true);
    let actor = observed.sim().entities().next().unwrap();
    let mut observer = Observer::default();
    let mut saw_trace = false;
    for frame in 0..20 {
        let commands = if frame == 0 {
            vec![Command::Move {
                house: HouseId(0),
                entities: vec![actor],
                target: CellCoord { x: 4, y: 1 },
                append: false,
            }]
        } else {
            Vec::new()
        };
        observed.step_observed(&commands, &mut observer).unwrap();
        normal.step(&commands).unwrap();
        assert_eq!(observed.sim().state_hash(), normal.sim().state_hash());
        assert_eq!(observed.sim().rule_trace(), normal.sim().rule_trace());
        assert_eq!(
            observed.sim().rule_trace_dropped(),
            normal.sim().rule_trace_dropped()
        );
        saw_trace |= !observed.sim().rule_trace().is_empty();
    }
    assert!(saw_trace);
}

#[test]
fn failed_started_frame_still_closes_its_observation() {
    let mut host = scene();
    let template = host.symbols().template("Victim").unwrap();
    let mut observer = Observer::default();
    let invalid = Command::Spawn {
        template,
        house: HouseId(99),
        position: position(2, 2),
    };
    assert!(host.step_observed(&[invalid], &mut observer).is_err());
    assert_eq!(observer.phases.first(), Some(&FramePhase::Commands));
    assert_eq!(observer.phases.last(), Some(&FramePhase::End));
    observer.phases.clear();
    observer.stats.clear();
    assert!(host.step_observed(&[], &mut observer).is_err());
    assert!(
        observer.phases.is_empty(),
        "halted simulation did not begin a frame"
    );
}

#[test]
fn due_ability_backlog_reports_oldest_wait_and_processed_lateness() {
    let ini = "\
[Counter:Done]\nScope=House\nMin=0\nMax=1000\nInitial=0\n\
[Entity:Caster]\nAbilities=Cast\n\
[Ability:Cast]\nTriggerMode=Active\nChargeTime=1\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n";
    let compiled = compile_ini("observer-backlog.ini", ini).unwrap();
    let caster_type = compiled.symbols.template("Caster").unwrap();
    let ability = compiled.symbols.ability("Cast").unwrap();
    let done = compiled.symbols.counter("Done").unwrap();
    let map = StaticMap::from_cells(
        (0..15)
            .flat_map(|y| {
                (0..20).map(move |x| {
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
    let setup = (0..15)
        .flat_map(|y| {
            (0..20).map(move |x| Command::Spawn {
                template: caster_type,
                house: HouseId(0),
                position: position(x, y),
            })
        })
        .collect();
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        setup,
    )
    .unwrap();
    let requests: Vec<_> = host
        .sim()
        .entities()
        .map(|caster| Command::RequestAbility {
            house: HouseId(0),
            caster: caster.into(),
            ability,
        })
        .collect();
    assert_eq!(requests.len(), 300);
    let mut observer = Observer::default();
    host.step_observed(&requests, &mut observer).unwrap();
    observer.phases.clear();
    observer.stats.clear();
    host.step_observed(&[], &mut observer).unwrap();
    let first = observer.stats.last().unwrap();
    assert_eq!(first.ability_due_processed, 256);
    assert_eq!(first.ability_due_max_lateness, 0);
    assert_eq!(first.ability_oldest_due_lateness, Some(0));
    assert_eq!(host.sim().ability_work().ready_pending, 44);
    observer.phases.clear();
    observer.stats.clear();
    host.step_observed(&[], &mut observer).unwrap();
    let second = observer.stats.last().unwrap();
    assert_eq!(second.ability_due_processed, 44);
    assert_eq!(second.ability_due_max_lateness, 1);
    assert_eq!(second.ability_oldest_due_lateness, None);
    assert_eq!(host.sim().ability_work().ready_pending, 0);
    assert_eq!(
        host.sim()
            .counter(engine_sim::ScopeTarget::House(HouseId(0)), done),
        Some(300)
    );
}
