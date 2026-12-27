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
    assert!(
        recorder
            .step_with_ability_receipts(&mut wrong_setup, &[])
            .is_err()
    );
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

#[test]
fn recorded_receipt_matches_plain_step_and_replay() {
    use engine_map::{CellCoord, TerrainCell};
    use engine_math::SimFixed;
    use engine_sim::Position;

    let compiled = compile_ini(
        "receipt.ini",
        "[Entity:Caster]\nAbilities=Pulse\n[Ability:Pulse]\nTriggerMode=Active\nChargeTime=3\n",
    )
    .unwrap();
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap(),
    );
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let setup = vec![Command::Spawn {
        template: compiled.symbols.template("Caster").unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }];
    let mut captured = start(&compiled.rules, &map, &houses, &setup);
    let mut plain = start(&compiled.rules, &map, &houses, &setup);
    let caster = captured.entities().next().unwrap();
    let commands = [Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: compiled.symbols.ability("Pulse").unwrap(),
    }];
    let mut recorder = Recorder::new(&compiled.rules, Arc::clone(&map), houses, setup).unwrap();
    let recorded = recorder
        .step_with_ability_receipts(&mut captured, &commands)
        .unwrap();
    let direct = plain.step_with_ability_receipts(&commands).unwrap().1;
    assert_eq!(recorded, direct);
    assert!(recorded.single(0).is_some());
    assert_eq!(captured.state_hash(), plain.state_hash());
    let replay = recorder.finish().unwrap();
    assert_eq!(
        replay.verify_on_map(compiled.rules, map).unwrap(),
        vec![plain.state_hash()]
    );
}
