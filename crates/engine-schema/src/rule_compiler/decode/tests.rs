// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Every explicit discriminant must decode and re-encode without drift.
use super::super::encode::Encode;
use super::*;

fn check_variants<T: Decode + Encode>(expected: usize, prepare: fn(u8, &mut [u8])) {
    let mut accepted = 0;
    for variant in 0..=u8::MAX {
        let mut input = vec![0; 256];
        input[0] = variant;
        prepare(variant, &mut input);
        let mut reader = Decoder::new(&input);
        if let Ok(value) = T::decode(&mut reader) {
            accepted += 1;
            let mut encoded = Vec::new();
            value.encode(&mut encoded);
            assert_eq!(encoded, input[..reader.offset], "discriminant {variant}");
            for n in 0..reader.offset {
                let mut truncated = Decoder::new(&input[..n]);
                assert!(
                    T::decode(&mut truncated).is_err(),
                    "variant {variant}, length {n}"
                );
            }
        }
    }
    assert_eq!(accepted, expected);
}

#[test]
fn explicit_variants_roundtrip_and_reject_truncation() {
    check_variants::<CostScope>(2, |_, _| {});
    check_variants::<InitialAim>(4, |_, _| {});
    check_variants::<CornerArc>(3, |tag, b| {
        if tag == 2 {
            b[1] = 1;
        }
    });
    check_variants::<super::super::Heuristic>(2, |_, _| {});
    check_variants::<super::super::PathSmoothing>(2, |_, _| {});
    check_variants::<super::super::GroupFormation>(2, |_, _| {});
    check_variants::<AreaShape>(5, |_, _| {});
    check_variants::<AreaSample>(4, |_, _| {});
    check_variants::<AreaSurfaceSource>(2, |_, _| {});
    check_variants::<RouteCycleSource>(2, |_, _| {});
    check_variants::<ActorSelector>(16, |_, _| {});
    check_variants::<EventOp>(27, |v, bytes| {
        if v == 5 {
            bytes[1] = 1;
        }
    });
    check_variants::<ProductPlacement>(4, |v, bytes| {
        if matches!(v, 2 | 3) {
            bytes[1] = 39;
        }
    });
    check_variants::<ConditionOp>(26, |tag, b| {
        if tag == 23 {
            b[2] = 1; // OnLand requires at least one terrain bit after the actor.
        }
    });
    check_variants::<super::super::GroundContactPolicy>(3, |_, _| {});
    check_variants::<EffectOp>(73, |v, bytes| {
        if v == 87 {
            bytes[3] = 1;
        }
        if [22, 23, 24, 26, 66, 76].contains(&v) {
            bytes[6] = 1;
        }
        if v == 6 {
            bytes[11] = 1;
        }
        if v == 61 {
            bytes[10] = 1;
        }
    });
    check_variants::<ValueInput>(3, |_, _| {});
    check_variants::<ValueOp>(30, |_, _| {});
    check_variants::<SourceOp>(2, |_, _| {});
    check_variants::<CellResourceFilter>(5, |_, _| {});
}

#[test]
fn capacity_less_muzzle_and_sling_records_roundtrip() {
    for def in [
        crate::EntityDef {
            muzzle_flh: Some((0, 0, 50 << 24)),
            ..Default::default()
        },
        crate::EntityDef {
            container_capacity: Some(10),
            nested_fire: true,
            sling: Some(crate::SlingDef {
                capacity: 1,
                size_limit: 6,
                range: 2,
                require_tags: Vec::new(),
                offset: (0, 0, 0),
            }),
            ..Default::default()
        },
    ] {
        let mut bytes = Vec::new();
        def.encode(&mut bytes);
        let mut reader = Decoder::new(&bytes);
        let decoded = crate::EntityDef::decode(&mut reader).unwrap();
        assert_eq!(decoded, def);
        assert_eq!(reader.offset, bytes.len());
    }
}

#[test]
fn transform_offset_outside_map_envelope_is_rejected() {
    let mut bytes = Vec::new();
    EffectOp::TransformEntity(
        ActorSelector::Self_,
        TemplateId(0),
        TransformInherit::NONE,
        (512, 0),
    )
    .encode(&mut bytes);
    assert!(EffectOp::decode(&mut Decoder::new(&bytes)).is_err());
}

#[test]
fn forged_ground_motion_fields_are_rejected() {
    let compiled = crate::compile_ini(
        "ground",
        "[Locomotor:G]\nMode=Ground\n[Entity:E]\nLocomotor=G\n",
    )
    .unwrap();
    let base = (*compiled.rules).clone();
    let mut forged = base.clone();
    forged.locomotors[0].corner_arc_radius = 1;
    assert!(decode_tables(&super::super::encode::encode(&forged)).is_err());
    forged.locomotors[0].corner_arc = CornerArc::CellArc;
    assert!(decode_tables(&super::super::encode::encode(&forged)).is_ok());
    for radius in [0, -1, (1_i64 << 31) + 1] {
        forged.locomotors[0].corner_arc_radius = radius;
        assert!(decode_tables(&super::super::encode::encode(&forged)).is_err());
    }
    forged = base.clone();
    forged.locomotors[0].accel_fraction = -1;
    assert!(decode_tables(&super::super::encode::encode(&forged)).is_err());
    forged = base.clone();
    forged.locomotors[0].corner_arc = CornerArc::CellArc;
    forged.entities[0].sub_cell_slots = SubCellSlots::Three;
    assert!(decode_tables(&super::super::encode::encode(&forged)).is_err());
    forged = base.clone();
    forged.locomotors[0].mode = Some(LocomotorMode::Teleport);
    assert!(decode_tables(&super::super::encode::encode(&forged)).is_ok());
    forged.locomotors[0].corner_arc_radius = 1;
    assert!(decode_tables(&super::super::encode::encode(&forged)).is_err());
    forged = base;
    forged.locomotors[0].mode = Some(LocomotorMode::Teleport);
    forged.locomotors[0].slowdown_distance = 1;
    assert!(decode_tables(&super::super::encode::encode(&forged)).is_err());
}

#[test]
fn locomotor_speed_bounds_are_the_same_for_all_modes() {
    let ground = crate::compile_ini(
        "ground",
        "[Locomotor:G]\nMode=Ground\nSpeedPerTick=1.5625\n",
    )
    .unwrap();
    let mut rules = (*ground.rules).clone();
    assert!(decode_tables(&super::super::encode::encode(&rules)).is_ok());
    rules.locomotors[0].speed_per_tick = Some((25_i64 << 28) + 1);
    assert!(decode_tables(&super::super::encode::encode(&rules)).is_err());
    let flight = crate::compile_ini(
        "flight",
        "[Locomotor:F]\nMode=Flight\nSpeedPerTick=1.5625\n",
    )
    .unwrap();
    let mut rules = (*flight.rules).clone();
    assert!(decode_tables(&super::super::encode::encode(&rules)).is_ok());
    rules.locomotors[0].speed_per_tick = Some((25_i64 << 28) + 1);
    assert!(decode_tables(&super::super::encode::encode(&rules)).is_err());
}

#[test]
fn forged_structural_values_are_rejected_after_reference_checks() {
    let compiled = crate::compile_ini(
        "test.ini",
        "[Entity:E]\nAbilities=A\n[Ability:A]\nTriggerMode=Active\n",
    )
    .unwrap();
    let base = (*compiled.rules).clone();
    let mut altered = base.clone();
    altered.abilities[0].burst = 0;
    assert!(decode_tables(&super::super::encode::encode(&altered)).is_err());
    altered = base.clone();
    altered.entities[0].abilities.push(AbilityId(0));
    assert!(decode_tables(&super::super::encode::encode(&altered)).is_err());
    altered = base.clone();
    altered.search_areas.push(SearchAreaDef {
        priority_profile: Some(u32::MAX),
        ..SearchAreaDef::default()
    });
    assert!(decode_tables(&super::super::encode::encode(&altered)).is_err());
    altered = base.clone();
    altered.search_areas.push(SearchAreaDef {
        surface_id: Some(0),
        surface_source: AreaSurfaceSource::Contact,
        ..SearchAreaDef::default()
    });
    assert!(decode_tables(&super::super::encode::encode(&altered)).is_err());
    altered = base.clone();
    altered.search_areas.push(SearchAreaDef {
        layer: Some(AreaLayer::Air),
        surface_source: AreaSurfaceSource::Contact,
        ..SearchAreaDef::default()
    });
    assert!(decode_tables(&super::super::encode::encode(&altered)).is_err());
    altered = base.clone();
    altered.search_areas.push(SearchAreaDef {
        layer: Some(AreaLayer::Subterranean),
        surface_source: AreaSurfaceSource::Contact,
        ..SearchAreaDef::default()
    });
    assert!(decode_tables(&super::super::encode::encode(&altered)).is_err());
    altered = base;
    altered.value_exprs.push(ValueExprDef {
        ops: vec![ValueOp::Add],
    });
    assert!(decode_tables(&super::super::encode::encode(&altered)).is_err());
}

#[test]
fn rejects_duplicate_warhead_entries_and_impossible_sequence_lengths() {
    let compiled =
        crate::compile_ini("armor.ini", "[Armor:A]\n[Warhead:W]\nVerses=A(1)\n").unwrap();
    let mut forged = (*compiled.rules).clone();
    let first = forged.warheads[0].verses[0];
    forged.warheads[0].verses.push(first);
    assert!(decode_tables(&super::super::encode::encode(&forged)).is_err());
    let bytes = 100_u32.to_le_bytes();
    assert!(Vec::<EntityDef>::decode(&mut Decoder::new(&bytes)).is_err());
    assert!(Vec::<CounterId>::decode(&mut Decoder::new(&bytes)).is_err());
}

#[test]
fn forged_controllers_and_negative_timing_are_rejected() {
    let input = "[Locomotor:L]\nMode=Ground\n[Entity:E]\nLocomotor=L\nSubCellSlots=3\n[Ability:A]\nChargeTime=1\n";
    let base = crate::compile_ini("forged", input).unwrap();
    for i in 0..5 {
        let mut t = (*base.rules).clone();
        match i {
            0 => t.locomotors[0].mode = None,
            1 => t.locomotors[0].corner_arc = CornerArc::CellArc,
            2 => t.entities[0].occupancy = CellOccupancy::NonExclusive,
            3 => t.abilities[0].charge_time = Some(-1),
            _ => t.abilities[0].cooldown = crate::Cooldown::Local(-1),
        }
        assert!(decode_tables(&super::super::encode::encode(&t)).is_err());
    }
}

#[test]
fn forged_clock_and_retained_launch_are_rejected() {
    let input = "[Ability:A]\nCooldown=1\n[QueueManager:R]\nCapacity=2\n\
        [DataLink:L]\nRetainQueue=R\nOnSourceLost=Detach\n\
        [Locomotor:M]\nMode=Ballistic\nSpeedPerTick=0.15625\nInitialAim=None\nThrust=0.02\n\
        ClimbHeight=3\nClimbPitch=0.5\nLaunchLink=L\nLaunchDelay=5\nLifetime=10\n";
    let base = crate::compile_ini("staged", input).unwrap();
    let bytes = base.rules.to_bytes();
    assert!(decode_tables(&bytes).is_ok());
    for i in 0..6 {
        let mut t = (*base.rules).clone();
        let policy = &mut t.locomotors[0].vector_motion.as_mut().unwrap().launch;
        match i {
            0 => t.abilities[0].cooldown = crate::Cooldown::Shared(1, AbilityId(1)),
            1 => policy.hold = Some((DataLinkId(1), 1)),
            2 => policy.hold = Some((DataLinkId(0), 10)),
            3 => policy.ascent.as_mut().unwrap().wait = 5,
            4 => policy.ascent.as_mut().unwrap().descent = 0,
            _ => t.data_links[0].retain_queue = None,
        }
        assert!(
            decode_tables(&super::super::encode::encode(&t)).is_err(),
            "{i}"
        );
    }
}

#[test]
fn ground_response_and_transfer_policy_are_checked_at_both_boundaries() {
    for (mode, fields) in [
        (
            "Ground",
            "RideHeight=1\nRideAcceleration=0.5\nRideDamping=0.25\nStraightFactor=1.5",
        ),
        (
            "Flight",
            "SpeedPerTick=1\nPreferredHeight=2\nLiftRate=1\nClearanceAhead=2\nDepartureFraction=0.5",
        ),
        (
            "Teleport",
            "RecoveryDistancePerTick=0.1875\nMinimumRecovery=16",
        ),
    ] {
        let text = format!("[Locomotor:L]\nMode={mode}\n{fields}\n[Entity:E]\nLocomotor=L\n");
        let c = crate::compile_ini("response", &text).unwrap();
        let mut invalid = (*c.rules).clone();
        let encode = super::super::encode::encode;
        let bytes = encode(&invalid);
        assert!(decode_tables(&bytes).is_ok());
        invalid.locomotors[0].response.straight_factor = Some(-1);
        assert!(decode_tables(&encode(&invalid)).is_err());
    }
    for fields in [
        "Mode=Ground\nRideHeight=1",
        "Mode=Ground\nStraightFactor=2",
        "Mode=Ground\nRideHeight=1\nRideAcceleration=0.5\nRideDamping=1",
        "Mode=Flight\nPreferredHeight=1\nSpeedPerTick=1\nClearanceAhead=1",
        "Mode=Flight\nPreferredHeight=1\nSpeedPerTick=1\nLiftRate=1\nClearanceAhead=17",
        "Mode=Flight\nPreferredHeight=1\nSpeedPerTick=1\nLiftRate=1\nDepartureFraction=2",
        "Mode=Teleport\nMinimumRecovery=8",
        "Mode=Ground\nRecoveryDistancePerTick=1",
        "Mode=Teleport\nRecoveryDistancePerTick=0",
    ] {
        assert!(
            crate::compile_ini("bad", &format!("[Locomotor:L]\n{fields}\n")).is_err(),
            "{fields}"
        );
    }
}

#[test]
fn landing_policy_and_cost_scope_have_the_same_domain_after_decoding() {
    use super::super::encode::encode;
    let ini = "[Locomotor:G]\nMode=Ground\n[Status:Land]\nOverrideLocomotor=G\nLandingFacing=7\nCancelOnMove=yes\n[Ability:Free]\nTriggerMode=Active\n";
    let compiled = crate::compile_ini("policies", ini).unwrap();
    let tables = &*compiled.rules;
    assert!(decode_tables(&encode(tables)).is_ok());
    for (from, to) in [
        ("OverrideLocomotor=G", ""),
        ("LandingFacing=7", "LandingFacing=8"),
        (
            "TriggerMode=Active",
            "TriggerMode=Active\nCostScope=Operation",
        ),
    ] {
        assert!(crate::compile_ini("bad", &ini.replace(from, to)).is_err());
    }
    let mut forged = tables.clone();
    forged.abilities[0].cost_scope = CostScope::Operation;
    assert!(decode_tables(&encode(&forged)).is_err());
    let mut forged = tables.clone();
    forged.statuses[0].landing_facing = Some(8);
    assert!(decode_tables(&encode(&forged)).is_err());
    forged.statuses[0].landing_facing = None;
    forged.statuses[0].override_locomotor = None;
    assert!(decode_tables(&encode(&forged)).is_err());
}

#[test]
fn host_only_exclusivity_survives_the_rule_package() {
    let host = crate::EntityDef {
        attachment_exclusive: true,
        ..Default::default()
    };
    let mut bytes = Vec::new();
    host.encode(&mut bytes);
    let mut reader = Decoder::new(&bytes);
    let decoded = crate::EntityDef::decode(&mut reader).unwrap();
    assert_eq!(reader.offset, bytes.len());
    assert!(decoded.attachment_exclusive);
    assert!(!decoded.attachment_foreign);
    assert_eq!(decoded.attachment_offset, None);
}

#[test]
fn attachment_policy_roundtrips_in_record_tag() {
    let def = crate::EntityDef {
        attachment_offset: Some((1, 2, 3)),
        attachment_foreign: true,
        attachment_exclusive: true,
        ..crate::EntityDef::default()
    };
    let mut bytes = Vec::new();
    def.encode(&mut bytes);
    let mut reader = Decoder::new(&bytes);
    let decoded = crate::EntityDef::decode(&mut reader).unwrap();
    assert_eq!(reader.offset, bytes.len());
    assert_eq!(decoded.attachment_offset, Some((1, 2, 3)));
    assert!(decoded.attachment_foreign);
    assert!(decoded.attachment_exclusive);
    let mut canonical = Vec::new();
    decoded.encode(&mut canonical);
    assert_eq!(canonical, bytes);
    let mut forged = bytes.clone();
    let tag = forged.iter().position(|&b| b == 7).expect("policy tag");
    forged[tag] = 8;
    assert!(crate::EntityDef::decode(&mut Decoder::new(&forged)).is_err());
}
