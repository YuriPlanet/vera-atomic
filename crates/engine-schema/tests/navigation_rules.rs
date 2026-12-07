// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::compile_ini;

fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, byte| {
        (h ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

#[test]
fn all_default_navigation_keeps_the_prior_a_canonical_bytes_and_hash() {
    // This is the same A-version empty rules encoding fixture used by
    // rule_compiler::numeric_binary_version_and_little_endian_layout_are_stable.
    let mut expected = vec![0x56, 0x41, 0, 33];
    expected.extend_from_slice(&[0; 30 * 4]);
    expected.extend_from_slice(&1000_u32.to_le_bytes());
    expected.extend_from_slice(&1004_u32.to_le_bytes());
    expected.extend_from_slice(&[1, 0, 0, 0]);
    expected.extend_from_slice(&8_u16.to_le_bytes());
    expected.extend_from_slice(&20_u32.to_le_bytes());
    for value in [1_u32, 4, 1000, 60, 8, 4] {
        expected.extend_from_slice(&value.to_le_bytes());
    }
    expected.extend_from_slice(&10_u16.to_le_bytes());
    expected.extend_from_slice(&[0, 1, 2]);
    for text in ["", "[Pathfinding]\nPassageRules=\n"] {
        let rules = compile_ini("base", text).unwrap().rules;
        assert_eq!(rules.to_bytes(), expected);
        assert_eq!(rules.fingerprint(), hash(&expected));
        assert_eq!(rules.simulation_fingerprint(), hash(&expected));
    }
}

#[test]
fn passage_domain_has_explicit_codes_and_preserves_rule_precedence() {
    let base = "[Tag:M]\n[Tag:O]\n";
    let list = "Rule(M,O,Self,Visible,Prospective(7)),Rule(Any,Any,Enemy,Hidden,Block)";
    let rules = compile_ini(
        "configured",
        &format!("{base}[Pathfinding]\nPassageRules={list}\n"),
    )
    .unwrap()
    .rules;
    let baseline = compile_ini("base", base).unwrap().rules.to_bytes();
    let mut suffix = b"NAVIGATION\0".to_vec();
    suffix.extend_from_slice(&0_u32.to_le_bytes()); // threats
    suffix.extend_from_slice(&2_u32.to_le_bytes()); // passage rules
    suffix.push(1);
    suffix.extend_from_slice(&0_u32.to_le_bytes()); // mover tag M
    suffix.push(1);
    suffix.extend_from_slice(&1_u32.to_le_bytes()); // occupant tag O
    suffix.extend_from_slice(&[1, 1, 2]); // same House, visible, prospective
    suffix.extend_from_slice(&7_u32.to_le_bytes());
    suffix.extend_from_slice(&[0, 0, 3, 2, 0]); // any tags, enemy, hidden, block
    suffix.extend_from_slice(&0_u32.to_le_bytes()); // disabled trail
    assert_eq!(rules.to_bytes(), [baseline.clone(), suffix].concat());
    assert_ne!(rules.fingerprint(), hash(&baseline));
    assert_eq!(rules.simulation_fingerprint(), rules.fingerprint());
    let reversed = "Rule(Any,Any,Enemy,Hidden,Block),Rule(M,O,Self,Visible,Prospective(7))";
    let reverse = compile_ini(
        "reverse",
        &format!("{base}[Pathfinding]\nPassageRules={reversed}\n"),
    )
    .unwrap()
    .rules;
    assert_ne!(rules.to_bytes(), reverse.to_bytes());
    for rule in [
        "Rule(M,O,Self,Visible,Cost(7))",
        "Rule(M,O,Ally,Visible,Prospective(7))",
        "Rule(M,O,Self,Hidden,Prospective(7))",
        "Rule(Any,O,Self,Visible,Prospective(7))",
        "Rule(M,Any,Self,Visible,Prospective(7))",
        "Rule(M,O,Self,Visible,Prospective(8))",
    ] {
        let changed = compile_ini(
            "changed",
            &format!("{base}[Pathfinding]\nPassageRules={rule}\n"),
        )
        .unwrap()
        .rules;
        let single = compile_ini(
            "single",
            &format!("{base}[Pathfinding]\nPassageRules=Rule(M,O,Self,Visible,Prospective(7))\n"),
        )
        .unwrap()
        .rules;
        assert_ne!(changed.fingerprint(), single.fingerprint(), "{rule}");
    }
}

#[test]
fn threats_are_entity_id_ordered_and_sources_without_consumers_still_count() {
    let base = "[Entity:A]\n[Entity:B]\n";
    let baseline = compile_ini("base", base).unwrap().rules;
    let configured = compile_ini(
        "configured",
        "[Entity:B]\nThreat.Strength=7\nThreat.Range=2\n[Entity:A]\nThreatAvoidanceCoefficient=4\n",
    )
    .unwrap()
    .rules;
    let mut suffix = b"NAVIGATION\0".to_vec();
    suffix.extend_from_slice(&2_u32.to_le_bytes());
    for (id, strength, range, coeff) in [(0_u32, 0_u32, 0_u16, 4_u32), (1, 7, 2, 0)] {
        suffix.extend_from_slice(&id.to_le_bytes());
        suffix.extend_from_slice(&strength.to_le_bytes());
        suffix.extend_from_slice(&range.to_le_bytes());
        suffix.extend_from_slice(&coeff.to_le_bytes());
    }
    suffix.extend_from_slice(&0_u32.to_le_bytes());
    suffix.extend_from_slice(&0_u32.to_le_bytes()); // disabled trail
    assert_eq!(
        configured.to_bytes(),
        [baseline.to_bytes(), suffix].concat()
    );
    let source_only = compile_ini(
        "source",
        "[Entity:A]\n[Entity:B]\nThreat.Strength=7\nThreat.Range=2\n",
    )
    .unwrap()
    .rules;
    assert_ne!(source_only.fingerprint(), baseline.fingerprint());
    assert_ne!(
        source_only.simulation_fingerprint(),
        baseline.simulation_fingerprint()
    );
    assert_eq!(
        source_only.fingerprint(),
        source_only.simulation_fingerprint()
    );
    let reordered = compile_ini(
        "reordered",
        "[Entity:A]\nThreatAvoidanceCoefficient=4\n[Entity:B]\nThreat.Range=2\nThreat.Strength=7\n",
    )
    .unwrap()
    .rules;
    assert_eq!(configured.to_bytes(), reordered.to_bytes());
}

#[test]
fn threat_and_passage_share_one_domain_and_never_disappear_individually() {
    let base = "[Entity:A]\n";
    let combined = compile_ini(
        "both",
        &format!(
            "{base}Threat.Strength=7\n[Pathfinding]\nPassageRules=Rule(Any,Any,Any,Any,Cost(9))\n"
        ),
    )
    .unwrap()
    .rules;
    let original = compile_ini("base", base).unwrap().rules;
    let mut suffix = b"NAVIGATION\0".to_vec();
    suffix.extend_from_slice(&1_u32.to_le_bytes()); // one threat
    suffix.extend_from_slice(&0_u32.to_le_bytes()); // entity ID
    suffix.extend_from_slice(&7_u32.to_le_bytes()); // strength
    suffix.extend_from_slice(&0_u16.to_le_bytes()); // range
    suffix.extend_from_slice(&0_u32.to_le_bytes()); // coefficient
    suffix.extend_from_slice(&1_u32.to_le_bytes()); // one passage rule
    suffix.extend_from_slice(&[0, 0, 0, 0, 1]); // any tags, any relation, any visibility, Cost
    suffix.extend_from_slice(&9_u32.to_le_bytes());
    suffix.extend_from_slice(&0_u32.to_le_bytes()); // disabled trail
    assert_eq!(combined.to_bytes(), [original.to_bytes(), suffix].concat());
    for field in [
        "Threat.Strength=7",
        "Threat.Range=7",
        "ThreatAvoidanceCoefficient=7",
    ] {
        let rules = compile_ini("field", &format!("{base}{field}\n"))
            .unwrap()
            .rules;
        assert_ne!(rules.fingerprint(), original.fingerprint(), "{field}");
        assert_ne!(
            rules.simulation_fingerprint(),
            original.simulation_fingerprint(),
            "{field}"
        );
    }
}

#[test]
fn following_trail_multiplier_is_checked_and_fingerprinted() {
    let base = compile_ini("base", "").unwrap().rules;
    let zero = compile_ini("zero", "[Pathfinding]\nFollowingTrailMultiplier=0\n")
        .unwrap()
        .rules;
    assert_eq!(base.to_bytes(), zero.to_bytes());
    assert_eq!(base.simulation_fingerprint(), zero.simulation_fingerprint());
    for value in [1_u32, 4, u32::MAX] {
        let rules = compile_ini(
            "value",
            &format!("[Pathfinding]\nFollowingTrailMultiplier={value}\n"),
        )
        .unwrap()
        .rules;
        assert_eq!(rules.pathfinding.following_trail_multiplier, value);
        let mut suffix = b"NAVIGATION\0".to_vec();
        suffix.extend_from_slice(&0_u32.to_le_bytes()); // threats
        suffix.extend_from_slice(&0_u32.to_le_bytes()); // passage rules
        suffix.extend_from_slice(&value.to_le_bytes());
        assert_eq!(rules.to_bytes(), [base.to_bytes(), suffix].concat());
        assert_ne!(rules.fingerprint(), base.fingerprint());
        assert_ne!(
            rules.simulation_fingerprint(),
            base.simulation_fingerprint()
        );
    }
    for value in ["-1", "4294967296", "true"] {
        let errors = compile_ini(
            "bad",
            &format!("[Pathfinding]\nFollowingTrailMultiplier={value}\n"),
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error.line == 2));
    }
}
