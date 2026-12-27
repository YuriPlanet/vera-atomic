// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{CostMode, CostScope, EffectOp, FlightGuidance, RuleSources, compile_layers};
use std::path::{Path, PathBuf};

fn pack() -> (PathBuf, engine_schema::Compilation) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    (root, compiled)
}

#[test]
fn d1_hornet_and_asw_strafe_once_per_operation_with_range_derived_cooldowns() {
    let (_, compiled) = pack();
    for (entity, ability, round, cooldown) in [
        ("HORNET", "HornetBomb", "HornetBomb_Projectile", 76),
        ("ASW", "ASWBomb", "ASWBomb_Projectile", 59),
    ] {
        let template = compiled.symbols.template(entity).unwrap();
        let def = &compiled.rules.templates()[template.0 as usize];
        let ability_id = compiled.symbols.ability(ability).unwrap();
        let weapon = &compiled.rules.abilities[ability_id.0 as usize];
        assert!(def.abilities.contains(&ability_id), "{entity}");
        assert_eq!(weapon.burst, 5, "{entity}");
        assert_eq!(weapon.burst_delay, 3, "{entity}");
        assert_eq!(weapon.cooldown.frames(), cooldown, "{entity}");
        assert_eq!(weapon.cost_scope, CostScope::Operation, "{entity}");
        let payment = weapon.payment.first().expect("strafe payment");
        assert_eq!(payment.mode, CostMode::PayOnCast, "{entity}");
        assert_eq!(payment.cost.amount, 1, "{entity}");
        let round_id = compiled.symbols.template(round).unwrap();
        assert_eq!(
            weapon.effects,
            vec![EffectOp::SpawnEntity(round_id)],
            "{entity}"
        );
        let locomotor = def.locomotor.expect("flight locomotor");
        let motion = compiled.rules.locomotors[locomotor.0 as usize]
            .vector_motion
            .as_ref()
            .expect("fixed wing");
        assert_eq!(motion.flight.guidance, FlightGuidance::Course, "{entity}");
    }
}
#[test]
fn orca_and_beag_keep_per_shot_weapons_and_course_entry_landing_policy() {
    let (_, compiled) = pack();
    for (entity, ability, round) in [
        ("ORCA", "Maverick", "Maverick_Projectile"),
        ("BEAG", "Maverick2", "Maverick2_Projectile"),
    ] {
        let template = compiled.symbols.template(entity).unwrap();
        let def = &compiled.rules.templates()[template.0 as usize];
        let ability_id = compiled.symbols.ability(ability).unwrap();
        let weapon = &compiled.rules.abilities[ability_id.0 as usize];
        assert!(def.abilities.contains(&ability_id), "{entity}");
        assert_eq!(weapon.burst, 1, "{entity}");
        assert_eq!(weapon.burst_delay, 0, "{entity}");
        assert_eq!(weapon.cooldown.frames(), 10, "{entity}");
        assert_eq!(weapon.cost_scope, CostScope::Shot, "{entity}");
        let payment = weapon.payment.first().expect("per-shot payment");
        assert_eq!(payment.mode, CostMode::PayOnCast, "{entity}");
        assert_eq!(payment.cost.amount, 1, "{entity}");
        let round_id = compiled.symbols.template(round).unwrap();
        assert_eq!(
            weapon.effects,
            vec![EffectOp::SpawnEntity(round_id)],
            "{entity}"
        );
        let locomotor = def.locomotor.expect("flight locomotor");
        let motion = compiled.rules.locomotors[locomotor.0 as usize]
            .vector_motion
            .as_ref()
            .expect("fixed wing");
        let one = 1_i64 << 32;
        assert_eq!(motion.flight.guidance, FlightGuidance::Course, "{entity}");
        assert_eq!(motion.flight.approach_tolerance, one / 2, "{entity}");
        assert_eq!(motion.flight.approach_alignment, one * 98 / 100, "{entity}");
        assert_eq!(motion.flight.reentry_distance, 3 * one, "{entity}");
        assert_eq!(motion.flight.reentry_alignment, one * 9 / 10, "{entity}");
    }
}
