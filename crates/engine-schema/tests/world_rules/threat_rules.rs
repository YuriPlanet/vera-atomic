// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::compile_ini;

#[test]
fn threat_fields_compile_and_default_to_zero() {
    let default = compile_ini("test", "[Entity:Unit]\n").unwrap();
    let zero = compile_ini(
        "test",
        "[Entity:Unit]\nThreat.Strength=0\nThreat.Range=0\nThreatAvoidanceCoefficient=0\n",
    )
    .unwrap();
    assert_eq!(default.rules.to_bytes(), zero.rules.to_bytes());
    let configured = compile_ini(
        "test",
        "[Entity:Unit]\nThreat.Strength=12\nThreat.Range=9\nThreatAvoidanceCoefficient=3\n",
    )
    .unwrap();
    let entity = &configured.rules.templates()[0];
    assert_eq!(
        (
            entity.threat_strength,
            entity.threat_range,
            entity.threat_avoidance_coefficient
        ),
        (12, 9, 3)
    );
    assert_ne!(default.rules.fingerprint(), configured.rules.fingerprint());
}

#[test]
fn invalid_unsigned_fields_are_rejected() {
    for field in [
        "Threat.Strength=-1",
        "Threat.Range=65536",
        "ThreatAvoidanceCoefficient=-1",
    ] {
        assert!(
            compile_ini("test", &format!("[Entity:Unit]\n{field}\n")).is_err(),
            "{field}"
        );
    }
}
