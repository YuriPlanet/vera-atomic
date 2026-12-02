// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{io, sync::Arc};

use engine_map::StaticMap;
use engine_net::Recorder;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Rules, Sim};

fn scene() -> (Rules, Arc<StaticMap>, Vec<HouseSetup>) {
    let rules = compile_ini("recorder.ini", "[Entity:Drone]\n")
        .unwrap()
        .rules;
    let map = Arc::new(StaticMap::default());
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    (rules, map, houses)
}

fn start(rules: &Rules, map: &Arc<StaticMap>, houses: &[HouseSetup], setup: &[Command]) -> Sim {
    let mut sim = Sim::try_new_on_map(rules.clone(), houses.to_vec(), Arc::clone(map)).unwrap();
    sim.step(setup).unwrap();
    sim
}

#[test]
fn refuses_zero_houses_and_invalid_setup() {
    let (rules, map, houses) = scene();
    assert_eq!(
        Recorder::new(&rules, Arc::clone(&map), vec![], vec![])
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::InvalidInput
    );
    let invalid = Command::SetAlliance {
        house: HouseId(1),
        alliance: 4,
    };
    assert!(Recorder::new(&rules, map, houses, vec![invalid]).is_err());
}

#[test]
fn rejects_dropped_frames_and_replaced_simulations_without_advancing() {
    let (rules, map, houses) = scene();
    let mut recorder = Recorder::new(&rules, Arc::clone(&map), houses.clone(), vec![]).unwrap();
    let mut wrong_setup = start(
        &rules,
        &map,
        &houses,
        &[Command::SetAlliance {
            house: HouseId(0),
            alliance: 1,
        }],
    );
    let before = wrong_setup.state_hash();
    assert!(recorder.step(&mut wrong_setup, &[]).is_err());
    assert_eq!(wrong_setup.state_hash(), before);
    let mut sim = start(&rules, &map, &houses, &[]);
    recorder.step(&mut sim, &[]).unwrap();
    let mut replaced = start(&rules, &map, &houses, &[]);
    replaced
        .step(&[Command::SetAlliance {
            house: HouseId(0),
            alliance: 1,
        }])
        .unwrap();
    let before = replaced.state_hash();
    assert_eq!(replaced.frame(), sim.frame());
    assert!(recorder.step(&mut replaced, &[]).is_err());
    assert_eq!(replaced.state_hash(), before);
    sim.step(&[]).unwrap();
    let before = sim.state_hash();
    assert!(recorder.step(&mut sim, &[]).is_err());
    assert_eq!(sim.state_hash(), before);
    assert_eq!(recorder.finish().unwrap().frame_count(), 1);
}
