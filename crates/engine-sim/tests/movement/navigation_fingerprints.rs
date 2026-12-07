// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, Position, Sim};

#[test]
fn simulation_hash_uses_conservative_logical_rule_fingerprint() {
    let base = compile_ini("base", "[Entity:Tower]\n").unwrap().rules;
    let source = compile_ini(
        "source",
        "[Entity:Tower]\nThreat.Strength=7\nThreat.Range=3\n",
    )
    .unwrap()
    .rules;
    let explicit_zero = compile_ini(
        "zero",
        "[Entity:Tower]\nThreat.Strength=0\nThreat.Range=0\nThreatAvoidanceCoefficient=0\n",
    )
    .unwrap()
    .rules;
    assert_eq!(
        Sim::new(base.clone(), 1).state_hash(),
        Sim::new(explicit_zero, 1).state_hash()
    );
    assert_ne!(base.fingerprint(), source.fingerprint());
    assert_eq!(
        Sim::new(base, 1).state_hash(),
        Sim::new(source, 1).state_hash()
    );
}

#[test]
fn same_sources_with_default_and_explicit_zero_coefficients_match_each_frame() {
    let common = "[Entity:Tower]\nThreat.Strength=7\nThreat.Range=3\n[Entity:Unit]\n";
    let default = compile_ini("default", common).unwrap();
    let explicit = compile_ini(
        "explicit",
        &format!("{common}ThreatAvoidanceCoefficient=0\n"),
    )
    .unwrap();
    let commands: Vec<_> = ["Tower", "Unit"]
        .into_iter()
        .enumerate()
        .map(|(x, name)| Command::Spawn {
            template: default.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((x as i64) << 32),
                y: SimFixed::from_bits(0),
            },
        })
        .collect();
    let mut a = Sim::new(default.rules, 1);
    let mut b = Sim::new(explicit.rules, 1);
    a.step(&commands).unwrap();
    b.step(&commands).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    for _ in 0..20 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
}
