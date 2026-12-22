// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Recorder, ReplayError};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

#[test]
fn charged_weapon_cancel_and_reused_target_replay_each_frame() {
    let ini = "\
[Tag:Enabled]\n\
[Counter:Wallet]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Shooter]\nLocomotor=Track\nAbilities=Shot\nCounters=Wallet,Switch\nTags=Enabled\nEvents=Disable\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[Entity:Replacement]\n\
[Event:Disable]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_SetTag(Self,Enabled,false)\n\
[SearchArea:Aim]\nRadius=5\n\
\
[Ability:Shot]\nTriggerMode=Auto\nSearchArea=Aim\nChargeTime=8\nCooldown=30\nStartCondition=Cond_HasTag(Self,Enabled)\nCostMode=Prepay\nCost=Wallet(30)\nEffects=Eff_DealDamage(Target,10)\n";
    let compiled = compile_ini("charged-weapon-replay.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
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
            side: 1,
            alliance: 1,
        },
    ];
    let pos = |x: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits(1_i64 << 31),
    };
    let setup = vec![
        Command::Spawn {
            template: compiled.symbols.template("Shooter").unwrap(),
            house: HouseId(0),
            position: pos(0),
        },
        Command::Spawn {
            template: compiled.symbols.template("Target").unwrap(),
            house: HouseId(1),
            position: pos(2),
        },
    ];
    let wallet = compiled.symbols.counter("Wallet").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let replacement = compiled.symbols.template("Replacement").unwrap();
    let mut sim =
        Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    sim.step(&setup).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(70));
    let mut recorder = Recorder::new(&compiled.rules, Arc::clone(&map), houses, setup).unwrap();
    recorder
        .step(
            &mut sim,
            &[
                Command::AddCounter {
                    target: ScopeTarget::Entity(ids[0]),
                    counter: switch,
                    delta: 1,
                },
                Command::Stop {
                    house: HouseId(0),
                    entities: vec![ids[0]],
                },
            ],
        )
        .unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(100));
    recorder
        .step(
            &mut sim,
            &[
                Command::Despawn { entity: ids[1] },
                Command::Spawn {
                    template: replacement,
                    house: HouseId(1),
                    position: pos(2),
                },
            ],
        )
        .unwrap();
    let new = sim
        .entities()
        .find(|&id| sim.template(id) == Some(replacement))
        .unwrap();
    assert_ne!(ids[1], new);
    for _ in 0..12 {
        recorder.step(&mut sim, &[]).unwrap();
    }
    let mut replay = recorder.finish().unwrap();
    assert_eq!(
        replay
            .verify_on_map(compiled.rules.clone(), Arc::clone(&map))
            .unwrap()
            .len(),
        14
    );
    replay.frame_commands_mut(0).unwrap().pop();
    assert!(matches!(
        replay.verify_on_map(compiled.rules, map),
        Err(ReplayError::Diverged { frame: 1, .. })
    ));
}
