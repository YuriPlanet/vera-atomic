// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Every explicit discriminant must decode and re-encode without drift.
use super::super::encode::Encode;
use super::*;

mod surfaces;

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
fn charge_condition_roundtrips_and_requires_a_direct_clock() {
    let ini = "[Tag:Ready]\n[Ability:Fire]\nTriggerMode=Active\nChargeTime=3\nChargeCondition=Cond_HasTag(Self,Ready,false)\n";
    for bad in [0, 4, 128, 255] {
        assert!(Activation::decode(&mut Decoder::new(&[128, bad])).is_err());
    }
    let base = crate::compile_ini("windup", ini).unwrap();
    let encode = super::super::encode::encode;
    let loaded = decode_tables(&encode(&base.rules)).unwrap();
    assert_eq!(loaded.abilities, base.rules.abilities);
    let mut forged = (*base.rules).clone();
    forged.abilities[0].charge_time = Some(0);
    assert!(decode_tables(&encode(&forged)).is_err());
}

#[test]
fn explicit_variants_roundtrip_and_reject_truncation() {
    check_variants::<SurfaceMask>(15, |_, _| {});
    check_variants::<CostScope>(2, |_, _| {});
    check_variants::<InitialAim>(4, |_, _| {});
    check_variants::<crate::Clearance>(2 * 16, |_, _| {});
    check_variants::<CornerArc>(3, |tag, b| {
        if tag == 2 {
            b[1] = 1;
        }
    });
    check_variants::<super::super::Heuristic>(2, |_, _| {});
    check_variants::<super::super::PathSmoothing>(2, |_, _| {});
    check_variants::<super::super::GroupFormation>(2, |_, _| {});
    check_variants::<AreaShape>(7, |_, _| {});
    check_variants::<AreaSample>(4, |_, _| {});
    check_variants::<AreaSurfaceSource>(3, |_, _| {});
    check_variants::<RouteCycleSource>(2, |_, _| {});
    check_variants::<DepotSelector>(3, |_, _| {});
    check_variants::<RouteStarts>(16, |_, bytes| bytes[1] = 48);
    check_variants::<ActorSelector>(17, |_, _| {});
    check_variants::<WatchScope>(5, |_, _| {});
    check_variants::<WatchEdge>(5, |_, _| {});
    check_variants::<WatchInitial>(2, |_, _| {});
    check_variants::<WatchDisable>(2, |_, _| {});
    check_variants::<WatchQuota>(3, |_, _| {});
    check_variants::<WatchUntil>(3, |_, _| {});
    check_variants::<ReceiptStage>(6, |_, _| {});
    check_variants::<crate::HouseTagEdge>(2, |_, _| {});
    check_variants::<NoticeAudience>(3, |_, _| {});
    check_variants::<EventOp>(31, |v, bytes| {
        if v == 5 {
            bytes[1] = 1;
        } else if v == 52 {
            bytes[7] = 1; // Watch.Hold
        }
    });
    check_variants::<ProductPlacement>(6, |v, bytes| {
        if matches!(v, 4 | 5) {
            for i in [1, 11, 13, 17, 25, 27, 29, 31, 33] {
                bytes[i] = 1;
            }
        }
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
    check_variants::<EffectOp>(77, |v, bytes| {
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
    check_variants::<ValueOp>(37, |_, _| {});
    check_variants::<SourceOp>(2, |_, _| {});
    check_variants::<CellResourceFilter>(5, |_, _| {});
}

#[test]
fn public_sight_and_announcement_use_independent_checked_grants() {
    let ini = "[Entity:Beacon]\nVision.Radius=6\nVision.Public=yes\n[Ability:Signal]\nTriggerMode=Active\nPublicActivation=yes\n";
    let base = crate::compile_ini("notice", ini).unwrap();
    let encode = super::super::encode::encode;
    let tables = decode_tables(&encode(&base.rules)).unwrap();
    assert!(tables.entities[0].public_sight);
    assert_eq!(tables.entities[0].vision_radius, 6);
    assert!(tables.abilities[0].activation.public_activation);
    for line in ["Vision.Radius=6\n", "TriggerMode=Active\n"] {
        assert!(crate::compile_ini("notice", &ini.replace(line, "")).is_err());
    }
    let mut forged = (*base.rules).clone();
    forged.entities[0].vision_radius = 0;
    assert!(decode_tables(&encode(&forged)).is_err());
    let mut forged = (*base.rules).clone();
    forged.abilities[0].activation.triggers = None;
    assert!(decode_tables(&encode(&forged)).is_err());
}

#[test]
fn muzzle_uses_one_checked_coordinate_frame_in_source_and_binary() {
    let ini = "[Entity:Mount]\nMuzzle.WorldOffset=Offset3(-0.5,0.25,1)\n";
    let base = crate::compile_ini("mount", ini).unwrap();
    assert_eq!(
        base.rules.entities[0].muzzle,
        crate::MuzzleOffset::World((-(1 << 31), 1 << 30, 1 << 32))
    );
    for invalid in [
        "Muzzle.FireFLH=1,2,3\nMuzzle.WorldOffset=Offset3(0,0,1)",
        "Muzzle.FireFLH=9223372036854775807,0,0",
        "Muzzle.WorldOffset=Offset3(65,0,0)",
        "Muzzle.WorldOffset=Vector3(0,1,0)",
        "AlternateFLH0=1,2,3,4",
    ] {
        assert!(
            crate::compile_ini("mount", &format!("[Entity:Mount]\n{invalid}\n")).is_err(),
            "{invalid}"
        );
    }
    let mut bytes = Vec::new();
    crate::MuzzleOffset::World((0, 0, i64::MAX)).encode(&mut bytes);
    assert!(crate::MuzzleOffset::decode(&mut Decoder::new(&bytes)).is_err());
}

#[test]
fn capacity_less_muzzle_and_sling_records_roundtrip() {
    assert!(crate::MuzzleOffset::decode(&mut Decoder::new(&[3; 25])).is_err());
    for def in [
        crate::EntityDef {
            muzzle: crate::MuzzleOffset::Body((0, 0, 50 << 24)),
            ..Default::default()
        },
        crate::EntityDef {
            muzzle: crate::MuzzleOffset::World((123, -58, 2 << 24)),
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
fn forged_tile_search_controls_are_not_accepted_by_the_runtime_pack_decoder() {
    let ini = "[Counter:Stock]\nScope=Entity\nMin=0\nMax=4\nInitial=0\n\
               [TileResource:Deposit]\nCapacity=4\nInterval=1\n\
               [Filter:Depot]\n[Event:Deliver]\nEvent=OnCustomSignal(Deliver)\n\
               [Entity:Worker]\nCounters=Stock\nEvents=Deliver\nRouteCycle.Resources=Deposit\n\
               RouteCycle.Counters=Stock\nRouteCycle.DepotFilter=Depot\nRouteCycle.Period=1\n\
               RouteCycle.Signal=Deliver\nRouteCycle.SearchRadius=48\nRouteCycle.RescanAfterUnload=yes\n";
    let compiled = crate::compile_ini("search.ini", ini).unwrap();
    let mut rules = (*compiled.rules).clone();
    assert!(decode_tables(&super::super::encode::encode(&rules)).is_ok());
    rules.entities[0]
        .route_cycle
        .as_mut()
        .unwrap()
        .starts
        .search_radius = Some(0);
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
            4 => policy.ascent.as_mut().unwrap().descent = crate::Descent::Dive(0),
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
            "Flight",
            "SpeedPerTick=1\nPreferredHeight=2\nLiftRate=1\nClearanceAhead=16\nClearanceSource=Surface",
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
        "Mode=Flight\nPreferredHeight=1\nSpeedPerTick=1\nLiftRate=1\nClearanceAhead=129",
        "Mode=Flight\nPreferredHeight=1\nSpeedPerTick=1\nLiftRate=1\nClearanceSource=Occupied",
        "Mode=Flight\nPreferredHeight=1\nSpeedPerTick=1\nLiftRate=1\nClearanceAhead=5\nClearanceSource=All",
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
        ("LandingFacing=7", "LandingFacing=7\nFollowTransform=yes"),
        (
            "TriggerMode=Active",
            "TriggerMode=Active\nCostScope=Operation",
        ),
    ] {
        assert!(crate::compile_ini("bad", &ini.replace(from, to)).is_err());
    }
    let mut forged = tables.clone();
    forged.statuses[0].policy.follow_transform = true;
    assert!(decode_tables(&encode(&forged)).is_err());
    let valid = crate::compile_ini(
        "transfer",
        "[Status:Timed]\nDuration=50\nFollowTransform=yes\n",
    )
    .unwrap();
    let round_trip = decode_tables(&encode(&valid.rules)).unwrap();
    assert!(round_trip.statuses[0].policy.follow_transform);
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
fn private_status_and_entity_admission_are_checked_in_both_formats() {
    use super::super::encode::encode;
    let ini = "[Tag:Read]\n[Status:S]\nVisibility.DetectorTag=Read\nVisibility.DetectorRadius=4\nVisibility.RevealToCaster=yes\n[CastStep:Clear]\nInput=Entity\nRequireVisibleStatus=S\n";
    let c = crate::compile_ini("status", ini).unwrap();
    let tables = &*c.rules;
    assert_eq!(decode_tables(&encode(tables)).unwrap(), *tables);
    for (from, to) in [
        ("DetectorTag=Read", "DetectorTag=Bad"),
        ("Visibility.DetectorTag=Read", ""),
        ("Visibility.DetectorRadius=4", ""),
        ("DetectorRadius=4", "DetectorRadius=0"),
        ("DetectorRadius=4", "DetectorRadius=65536"),
        ("RevealToCaster=yes", "RevealToCaster=other"),
        ("Input=Entity", "Input=Cell"),
        ("RequireVisibleStatus=S", "RequireVisibleStatus=Missing"),
    ] {
        assert!(
            crate::compile_ini("bad", &ini.replace(from, to)).is_err(),
            "{from} -> {to}"
        );
    }
    let mut forged = tables.clone();
    forged.statuses[0]
        .policy
        .visibility
        .as_mut()
        .unwrap()
        .radius = 0;
    assert!(decode_tables(&encode(&forged)).is_err());
    let mut forged = tables.clone();
    forged.cast_steps[0].input = Some(CastInput::Cell);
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

#[test]
fn ordinary_event_layout_has_no_watch_or_receipt_payload() {
    let definition =
        crate::compile_ini("event", "[Event:Ordinary]\nGlobal=yes\nEvent=OnSpawn\n").unwrap();
    let mut bytes = Vec::new();
    definition.rules.events[0].encode(&mut bytes);
    // Spawn, no priority, three empty lists and the global subscription bit.
    assert_eq!(bytes, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
}

#[test]
fn forged_watch_shapes_actor_bindings_and_receipt_origins_are_rejected() {
    let compilation = crate::compile_ini(
        "valid",
        "[Event:Ask]\nEvent=OnWatch\nGlobal=yes\nWatch.Scope=Visible\nWatch.Filter=Enemy\n\
         Watch.Until=Committed\nEffect=Eff_EnqueueAbility(OwnerHouse,Get)\n\
         [Filter:Enemy]\nAllowRelation=Enemy\n\
         [Ability:Get]\nTriggerMode=Active\nSubject=House\n\
         [Event:Report]\nGlobal=yes\nEvent=OnReceipt(Ask,Committed)\n",
    )
    .unwrap();
    let base = (*compilation.rules).clone();
    let EventOp::Watch(w) = base.events[0].event else {
        panic!()
    };
    let bad = |forged: &TypedTables| {
        assert!(decode_tables(&super::super::encode::encode(forged)).is_err())
    };
    for invalid in [
        WatchDef {
            house: Some(32),
            ..w
        },
        WatchDef { hold: 0, ..w },
        WatchDef {
            scope: WatchScope::Entity,
            ..w
        },
        WatchDef {
            rect: Some([4, 1, 3, 1]),
            ..w
        },
        WatchDef {
            initial: WatchInitial::Baseline,
            edge: WatchEdge::Death,
            ..w
        },
        WatchDef {
            filter: Some(FilterId(u32::MAX)),
            ..w
        },
        WatchDef {
            enabled: Some(ConditionId(u32::MAX)),
            ..w
        },
        WatchDef {
            until: WatchUntil::Dispatch,
            ..w
        },
        WatchDef {
            until: WatchUntil::Released,
            ..w
        },
        WatchDef {
            edge: WatchEdge::Death,
            retry_delay: 1,
            retries: 1,
            ..w
        },
        WatchDef { retries: 1, ..w },
    ] {
        let mut t = base.clone();
        t.events[0].event = EventOp::Watch(invalid);
        bad(&t);
    }
    for invalid in [
        EventOp::Receipt(EventId(0), ReceiptStage::Released),
        EventOp::Receipt(EventId(1), ReceiptStage::Accepted),
        EventOp::Receipt(EventId(u32::MAX), ReceiptStage::Cancelled),
    ] {
        let mut t = base.clone();
        t.events[1].event = invalid;
        bad(&t);
    }
    let mut t = base.clone();
    t.events[1]
        .conditions
        .push(ConditionOp::OwnerBound(ActorSelector::Target));
    bad(&t);
    let mut t = base.clone();
    t.filters[0].conditions.push(ConditionOp::Always);
    bad(&t);
    let mut t = base.clone();
    t.events[0]
        .effects
        .push(EffectOp::DestroyEntity(ActorSelector::Target));
    bad(&t);
}

#[test]
fn service_retry_requires_a_positive_interval_and_independent_client() {
    let ini = "[QueueManager:Slot]\nExitOffsets=Offset(0,0)\nService.Offset=Offset3(0,0,0)\n\
               Service.ClientTag=Worker\nService.Resource=Fuel\nService.Pulse=Fill\n\
               Service.Period=3\nService.RetryDelay=4\n[Tag:Worker]\n[Counter:Fuel]\n\
               Scope=Entity\nMin=0\nMax=1\nInitial=1\n[Event:Fill]\nEvent=OnCustomSignal(Fill)\n\
               Effect=Eff_AddCounter(Self,Fuel,1)\n";
    let compiled = crate::compile_ini("service.ini", ini).unwrap();
    let mut forged = (*compiled.rules).clone();
    let read = |tables: &TypedTables| decode_tables(&super::super::encode::encode(tables));
    assert_eq!(
        read(&forged).unwrap().queue_managers[0]
            .service
            .unwrap()
            .retry_delay,
        Some(4)
    );
    for bad in [
        "0",
        "-1",
        "4294967296",
        "1.5",
        "4\nService.Dependent=yes",
        "4\nService.Dispatch=1\nService.Release=1",
        "4\nService.VacancyDelay=2",
    ] {
        let invalid = ini.replace("RetryDelay=4", &format!("RetryDelay={bad}"));
        assert!(
            crate::compile_ini("service.ini", &invalid).is_err(),
            "{bad}"
        );
    }
    forged.queue_managers[0]
        .service
        .as_mut()
        .unwrap()
        .retry_delay = Some(0);
    assert!(read(&forged).is_err());
    let service = forged.queue_managers[0].service.as_mut().unwrap();
    service.retry_delay = Some(4);
    service.dependent = true;
    assert!(read(&forged).is_err());
}

#[test]
fn followup_offsets_are_absolute_and_leave_only_unlisted_shots_to_the_fallback() {
    let ini = "[Locomotor:M]\nMode=Ballistic\nSpeedPerTick=0.25\nMirrorBurst=yes\n\
               LaunchOffset=Vector3(1,2,3)\nFollowupOffsets=Vector3(-4,5,-6),Vector3(-4,5,-6)\n";
    let base = crate::compile_ini("offsets", ini).unwrap();
    let read = |tables: &TypedTables| decode_tables(&super::super::encode::encode(tables));
    let decoded = read(&base.rules).unwrap();
    let v = decoded.locomotors[0].vector_motion.as_ref().unwrap();
    let unit = 1_i64 << 32;
    assert_eq!(v.muzzle_offset(0), (unit, 2 * unit, 3 * unit));
    assert_eq!(v.muzzle_offset(1), (-4 * unit, 5 * unit, -6 * unit));
    assert_eq!(v.muzzle_offset(2), v.muzzle_offset(1));
    assert_eq!(v.muzzle_offset(3), (unit, -2 * unit, 3 * unit));
    assert_eq!(v.muzzle_offset(4), v.muzzle_offset(0));
    for bad in ["", "Vector3(1,2)", "Vector3(65,0,1)", "Vector3(0,0,-129)"] {
        assert!(
            crate::compile_ini(
                "offsets",
                &ini.replace("Vector3(-4,5,-6),Vector3(-4,5,-6)", bad)
            )
            .is_err(),
            "{bad}"
        );
    }
    assert!(
        crate::compile_ini(
            "offsets",
            "[Locomotor:M]\nMode=Ground\nFollowupOffsets=Vector3(0,0,0)\n"
        )
        .is_err()
    );
    let maximum = vec!["Vector3(0,0,0)"; 255].join(",");
    let many = ini.replace("Vector3(-4,5,-6),Vector3(-4,5,-6)", &maximum);
    assert!(crate::compile_ini("offsets", &many).is_ok());
    assert!(
        crate::compile_ini(
            "offsets",
            &many.replace(&maximum, &format!("{maximum},Vector3(0,0,0)"))
        )
        .is_err()
    );
    for invalid in [
        vec![(0, 0, 0); 256],
        vec![(0, i64::MIN, 0)],
        vec![(0, 0, 129 * unit)],
    ] {
        let mut forged = decoded.clone();
        forged.locomotors[0]
            .vector_motion
            .as_mut()
            .unwrap()
            .launch
            .followup_offsets = invalid;
        assert!(read(&forged).is_err());
    }
}

#[test]
fn staged_descent_curve_and_contact_probe_require_observable_inputs() {
    check_variants::<crate::Descent>(2, |_, _| {});
    let base = "[Locomotor:M]\nMode=Ballistic\nSpeedPerTick=0.15625\nInitialAim=None\nThrust=0.02\n\
        ClimbHeight=3\nClimbPitch=0.5\n";
    for invalid in [
        "BlendDescent=yes\nDescentRatio=1",
        "BlendDescent=invalid",
        "DescentRatio=0",
        "DescentProbe=0.5",
        "DescentProbe=-1\nBlockedByTerrain=yes",
        "DescentProbe=16.01\nBlockedByTerrain=yes",
    ] {
        assert!(
            crate::compile_ini("descent", &format!("{base}{invalid}")).is_err(),
            "{invalid}"
        );
    }
    let source = format!("{base}BlendDescent=yes\nDescentProbe=1\nBlockedByTerrain=yes");
    let compiled = crate::compile_ini("descent", &source).unwrap();
    let rules = decode_tables(&compiled.rules.to_bytes()).unwrap();
    let motion = rules.locomotors[0].vector_motion.as_ref().unwrap();
    let ascent = motion.launch.ascent.unwrap();
    assert_eq!(ascent.descent, crate::Descent::Blend);
    assert_eq!(ascent.probe, 1_i64 << 32);
    for probe in [-1, (16_i64 << 32) + 1] {
        let mut forged = (*compiled.rules).clone();
        forged.locomotors[0]
            .vector_motion
            .as_mut()
            .unwrap()
            .launch
            .ascent
            .as_mut()
            .unwrap()
            .probe = probe;
        assert!(decode_tables(&super::super::encode::encode(&forged)).is_err());
    }
}
