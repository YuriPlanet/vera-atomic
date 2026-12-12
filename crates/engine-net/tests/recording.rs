// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_net::Replay;
use std::fs;
use std::io::ErrorKind;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_PATH: AtomicUsize = AtomicUsize::new(0);

#[test]
fn unsupported_versions_are_rejected_using_only_the_header() {
    for version in (0..=58).chain([60, u8::MAX]) {
        let path = std::env::temp_dir().join(format!(
            "vera-format-rejected-{}-{}",
            std::process::id(),
            NEXT_PATH.fetch_add(1, Ordering::Relaxed)
        ));
        let mut bytes = *b"VAREPL\0\0";
        bytes[7] = version;
        fs::write(&path, bytes).unwrap();
        let error = Replay::read_file(&path).unwrap_err();
        fs::remove_file(path).unwrap();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert!(error.to_string().contains(&format!("V{version}")));
        assert!(error.to_string().contains("current format is V59"));
    }
}

#[test]
fn same_frame_slot_reuse_targets_replacement_and_detects_mutation() {
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_net::{Recorder, ReplayError};
    use engine_schema::compile_ini;
    use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
    use std::sync::Arc;

    let compiled = compile_ini(
        "same-frame.ini",
        "[Tag:Ready]\n[Counter:C]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Entity:Drone]\nVitality.MaxHP=10\nEvents=Arm,Pulse\n\
         [Event:Arm]\nEvent=OnCounterChanged(C)\nEffect=Eff_SignalAfter(Self,Pulse,1)\n\
         [Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nEffect=Eff_SetTag(Self,Ready,true),Eff_DealDamage(Self,2)\n",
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
    let spawn = Command::Spawn {
        template: compiled.symbols.template("Drone").unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    let setup = vec![spawn.clone()];
    let mut probe =
        Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    probe.step(&setup).unwrap();
    let first = probe.entities().next().unwrap();
    probe
        .step(&[Command::Despawn { entity: first }, spawn.clone()])
        .unwrap();
    let replacement = probe.entities().next().unwrap();
    assert_ne!(first, replacement);
    let counter = compiled.symbols.counter("C").unwrap();
    let frame = vec![
        Command::Despawn { entity: first },
        spawn,
        Command::AddCounter {
            target: ScopeTarget::Entity(replacement),
            counter,
            delta: 2,
        },
    ];
    let mut sim =
        Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    sim.step(&setup).unwrap();
    let mut recorder = Recorder::new(&compiled.rules, Arc::clone(&map), houses, setup).unwrap();
    recorder.step(&mut sim, &frame).unwrap();
    assert!(!sim.is_alive(first));
    assert_eq!(
        sim.counter(ScopeTarget::Entity(replacement), counter),
        Some(2)
    );
    let ready = compiled.symbols.tag("Ready").unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(replacement), ready));
    recorder.step(&mut sim, &[]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(replacement), ready));
    assert_eq!(sim.health(replacement), Some((8, 10)));
    recorder.step(&mut sim, &[]).unwrap();
    assert_eq!(sim.health(replacement), Some((8, 10)));
    let replay = recorder.finish().unwrap();
    let path = std::env::temp_dir().join(format!(
        "vera-reuse-{}-{}",
        std::process::id(),
        NEXT_PATH.fetch_add(1, Ordering::Relaxed)
    ));
    replay.write_file(&path).unwrap();
    assert_eq!(fs::read(&path).unwrap()[7], 59);
    let mut loaded = Replay::read_file(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(
        loaded
            .verify_on_map(compiled.rules.clone(), Arc::clone(&map))
            .unwrap()
            .len(),
        3
    );
    let Command::AddCounter { delta, .. } = &mut loaded.frame_commands_mut(0).unwrap()[2] else {
        panic!("expected counter command")
    };
    *delta = 3;
    assert!(matches!(
        loaded.verify_on_map(compiled.rules, map),
        Err(ReplayError::Diverged { frame: 1, .. })
    ));
}
