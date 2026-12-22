// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, FogOperation, FrameObserver, FramePhase, FrameStats, HouseId, HouseSetup, Position,
    Sim,
};
use std::sync::Arc;

#[derive(Default)]
struct Observer {
    detailed: bool,
    phases: Vec<FramePhase>,
    stats: FrameStats,
}
impl FrameObserver for Observer {
    fn detailed_phases(&self) -> bool {
        self.detailed
    }
    fn transition(&mut self, phase: FramePhase, stats: FrameStats) {
        self.phases.push(phase);
        self.stats = stats;
    }
}

fn setup() -> (Sim, engine_schema::Symbols) {
    let ini = "[FogOfWar]\nEnabled=yes\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.5\n\
[Entity:Tank]\nLocomotor=Track\nVision.Radius=2\nAbilities=Fire\nVitality.MaxHP=100\n\
[SearchArea:Range]\nRadius=4\n\
[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,1)\n";
    let compiled = compile_ini("profile.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|x| {
                    (0..3).map(move |y| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    (
        Sim::try_new_on_map(compiled.rules, houses, map).unwrap(),
        compiled.symbols,
    )
}

#[test]
fn detailed_observation_partitions_the_same_simulation_and_preserves_coarse_api() {
    let (mut normal, symbols) = setup();
    let (mut coarse, _) = setup();
    let (mut detailed, _) = setup();
    let mut a = Observer::default();
    let mut b = Observer {
        detailed: true,
        ..Default::default()
    };
    let template = symbols.template("Tank").unwrap();
    let spawn = |house, x| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    let initial = [spawn(0, 1), spawn(1, 3)];
    let mut first_tank = None;
    let mut saw_candidates = false;
    let mut saw_paths = false;
    for tick in 0..8 {
        let follow = (tick == 1).then(|| Command::Move {
            house: HouseId(0),
            entities: vec![first_tank.unwrap()],
            target: CellCoord { x: 5, y: 2 },
            append: false,
        });
        let commands = if tick == 0 {
            &initial[..]
        } else {
            follow.as_slice()
        };
        a.phases.clear();
        b.phases.clear();
        normal.step(commands).unwrap();
        coarse.step_observed(commands, &mut a).unwrap();
        detailed.step_observed(commands, &mut b).unwrap();
        assert_eq!(normal.state_hash(), coarse.state_hash());
        assert_eq!(normal.state_hash(), detailed.state_hash());
        assert_eq!(a.stats, b.stats);
        first_tank = first_tank.or_else(|| normal.entities().next());
        saw_candidates |= b.stats.weapon_candidates > 0;
        saw_paths |= normal.movement_work().requests > 0;
        assert_eq!(
            a.phases,
            [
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
                FramePhase::End
            ]
        );
        assert_eq!(
            b.phases,
            [
                FramePhase::Commands,
                FramePhase::FogExpiry,
                FramePhase::CommandDispatch,
                FramePhase::RootEvents,
                FramePhase::Ground,
                FramePhase::GroundPaths,
                FramePhase::GroundMotion,
                FramePhase::GroundMotionCommit,
                FramePhase::GroundContacts,
                FramePhase::VectorBody,
                FramePhase::CellEvents,
                FramePhase::VectorProjectile,
                FramePhase::Economy,
                FramePhase::WeaponValidation,
                FramePhase::Production,
                FramePhase::Abilities,
                FramePhase::Weapons,
                FramePhase::WeaponCommit,
                FramePhase::EcaStatus,
                FramePhase::StatusPeriodic,
                FramePhase::AutoProduction,
                FramePhase::End
            ]
        );
    }
    assert!(
        saw_candidates,
        "the observed run exercised weapon candidate collection"
    );
    assert!(saw_paths, "the observed run exercised path requests");
}

#[test]
fn detailed_observation_closes_a_failed_frame_and_handles_no_map() {
    let compiled = compile_ini("empty.ini", "").unwrap();
    let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
    let mut observer = Observer {
        detailed: true,
        ..Default::default()
    };
    sim.step_observed(&[], &mut observer).unwrap();
    assert!(observer.phases.windows(3).any(|phases| phases
        == [
            FramePhase::Ground,
            FramePhase::GroundPaths,
            FramePhase::GroundMotion
        ]));
    assert!(observer.phases.contains(&FramePhase::WeaponCommit));
    observer.phases.clear();
    let bad = Command::Despawn {
        entity: engine_sim::EntityId::from_wire(99).unwrap(),
    };
    assert!(sim.step_observed(&[bad], &mut observer).is_err());
    assert_eq!(observer.phases.last(), Some(&FramePhase::End));
}

thread_local! {
    static FOG_CALLS: std::cell::RefCell<Vec<(FogOperation, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn probe(operation: FogOperation, begin: bool) {
    FOG_CALLS.with_borrow_mut(|calls| calls.push((operation, begin)));
}

struct FogObserver;
impl FrameObserver for FogObserver {
    fn fog_probe(&self) -> Option<fn(FogOperation, bool)> {
        Some(probe)
    }
    fn transition(&mut self, _: FramePhase, _: FrameStats) {}
}

#[test]
fn fog_probes_are_paired_and_removed_after_the_observed_step() {
    let ini = "[FogOfWar]\nEnabled=yes\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.5\n\
[Entity:Scout]\nLocomotor=Track\nVision.Radius=2\nEvents=Reveal\n\
[Event:Reveal]\nEvent=OnSpawn\nEffect=Eff_RevealArea(Self,1,2)\n";
    let compiled = compile_ini("probe.ini", ini).unwrap();
    let template = compiled.symbols.template("Scout").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let mut control =
        Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map).unwrap();
    let mut observer = FogObserver;
    FOG_CALLS.with_borrow_mut(Vec::clear);
    let spawn = Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    sim.step_observed(std::slice::from_ref(&spawn), &mut observer)
        .unwrap();
    control.step(&[spawn]).unwrap();
    assert_eq!(sim.state_hash(), control.state_hash());
    let scout = sim.entities().next().unwrap();
    let movement = Command::Move {
        house: HouseId(0),
        entities: vec![scout],
        target: CellCoord { x: 6, y: 0 },
        append: false,
    };
    sim.step_observed(std::slice::from_ref(&movement), &mut observer)
        .unwrap();
    control.step(&[movement]).unwrap();
    assert_eq!(sim.state_hash(), control.state_hash());
    for _ in 0..6 {
        sim.step_observed(&[], &mut observer).unwrap();
        control.step(&[]).unwrap();
        assert_eq!(sim.state_hash(), control.state_hash());
    }
    let calls = FOG_CALLS.with_borrow(Clone::clone);
    assert!(calls.len().is_multiple_of(2));
    assert!(
        calls
            .as_chunks::<2>()
            .0
            .iter()
            .all(|pair| pair[0].1 && !pair[1].1 && pair[0].0 == pair[1].0)
    );
    for operation in [
        FogOperation::Sight,
        FogOperation::MoveSight,
        FogOperation::Commit,
    ] {
        assert!(
            calls
                .iter()
                .any(|&(kind, begin)| kind == operation && begin),
            "{operation:?}"
        );
    }
    sim.step(&[Command::Despawn { entity: scout }]).unwrap();
    assert_eq!(
        FOG_CALLS.with_borrow(Vec::len),
        calls.len(),
        "unobserved step cannot retain the callback"
    );
}
