// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn locomotor_radius_has_explicit_little_endian_layout() {
    let locomotor = LocomotorDef {
        mode: Some(LocomotorMode::Ground),
        corner_arc: CornerArc::CellArc,
        corner_arc_radius: 0x0102_0304,
        ..LocomotorDef::default()
    };
    let mut bytes = Vec::new();
    locomotor.encode(&mut bytes);
    assert_eq!(&bytes[..11], &[1, 0, 1, 4, 3, 2, 1, 0, 0, 0, 0]);
}

#[test]
fn held_ascent_raise_rate_has_explicit_little_endian_layout() {
    let ascent = Ascent {
        height: 3_i64 << 32,
        rest: 1_i64 << 32,
        pitch: 1_i64 << 32,
        wait: 20,
        descent: Descent::Dive(1_i64 << 32),
        probe: 1_i64 << 31,
        raise_rate: 1_i64 << 24,
    };
    let mut bytes = Vec::new();
    ascent.encode(&mut bytes);
    assert_eq!(bytes.len(), 51);
    assert_eq!(&bytes[..8], &(3_i64 << 32).to_le_bytes());
    assert_eq!(&bytes[24..26], &20_u16.to_le_bytes());
    assert_eq!(bytes[26], 0);
    assert_eq!(&bytes[27..35], &(1_i64 << 32).to_le_bytes());
    assert_eq!(&bytes[35..43], &(1_i64 << 31).to_le_bytes());
    assert_eq!(&bytes[43..], &(1_i64 << 24).to_le_bytes());
}

#[test]
fn fog_effects_have_stable_codes_and_unsigned_fields() {
    let mut bytes = Vec::new();
    EffectOp::RevealArea {
        beneficiary: None,
        if_hidden: false,
        center: CellSelector::TargetCell,
        radius: 64,
        duration_frames: 0x01020304,
    }
    .encode(&mut bytes);
    assert_eq!(bytes, [68, 255, 64, 0, 4, 3, 2, 1]);
    bytes.clear();
    EffectOp::ShroudArea {
        center: CellSelector::Actor(ActorSelector::Self_),
        radius: 3,
        relation: Relation::Enemy,
    }
    .encode(&mut bytes);
    assert_eq!(bytes, [69, 0, 3, 0, 2]);
}

#[test]
fn surface_transaction_has_explicit_encoding() {
    let mut bytes = Vec::new();
    EffectOp::SetSurfaceSpan(
        SurfaceSpanId(258),
        false,
        super::super::OccupiedSurfacePolicy::Reject,
    )
    .encode(&mut bytes);
    assert_eq!(bytes, [67, 2, 1, 0, 0, 0, 0]);
    bytes.clear();
    EffectOp::SetSurfaceSpan(
        SurfaceSpanId(258),
        true,
        super::super::OccupiedSurfacePolicy::Destroy,
    )
    .encode(&mut bytes);
    assert_eq!(bytes, [67, 2, 1, 0, 0, 1, 1]);
}

#[test]
fn owner_change_event_and_house_selectors_have_explicit_codes() {
    let mut bytes = Vec::new();
    EventOp::OwnerChanged.encode(&mut bytes);
    ActorSelector::PreviousOwner.encode(&mut bytes);
    ActorSelector::NewOwner.encode(&mut bytes);
    ActorSelector::SourceHouse.encode(&mut bytes);
    assert_eq!(bytes, [49, 12, 13, 17]);
}

#[test]
fn cell_query_and_cell_effects_have_explicit_codes() {
    let mut bytes = Vec::new();
    EffectOp::SearchCells(
        CellSelector::Actor(ActorSelector::Self_),
        CellQueryId(258),
        EffectId(3),
    )
    .encode(&mut bytes);
    assert_eq!(bytes, [65, 0, 2, 1, 0, 0, 3, 0, 0, 0]);
    bytes.clear();
    EffectOp::AddTileResource(CellSelector::TargetCell, TileResourceId(2), 17).encode(&mut bytes);
    let mut expected = vec![66, 255, 2, 0, 0, 0];
    expected.extend_from_slice(&17_i64.to_le_bytes());
    assert_eq!(bytes, expected);
    bytes.clear();
    EffectOp::ApplyTileEffect(CellSelector::Actor(ActorSelector::Target), TileEffectId(3))
        .encode(&mut bytes);
    assert_eq!(bytes, [29, 1, 3, 0, 0, 0]);
    bytes.clear();
    EffectOp::ApplyTileEffect(CellSelector::TargetCell, TileEffectId(3)).encode(&mut bytes);
    assert_eq!(bytes, [29, 255, 3, 0, 0, 0]);
}

#[test]
fn cell_contact_and_effects_have_explicit_codes() {
    let mut bytes = Vec::new();
    EventOp::CellContact.encode(&mut bytes);
    EffectOp::PlaceEntity(CellPlacementId(258)).encode(&mut bytes);
    EffectOp::ChooseWeighted(WeightedChoiceId(3)).encode(&mut bytes);
    assert_eq!(bytes, [48, 63, 2, 1, 0, 0, 64, 3, 0, 0, 0]);
}

#[test]
fn vector_operations_have_explicit_codes_and_signed_components() {
    let mut bytes = Vec::new();
    InitialAim::None.encode(&mut bytes);
    InitialAim::Full.encode(&mut bytes);
    InitialAim::Horizontal.encode(&mut bytes);
    assert_eq!(bytes, [0, 1, 2]);
    bytes.clear();
    EventOp::Landed.encode(&mut bytes);
    EventOp::LandingBlocked.encode(&mut bytes);
    EventOp::MotionTimeout.encode(&mut bytes);
    assert_eq!(bytes, [44, 45, 46]);
    bytes.clear();
    EffectOp::ApplyImpulse {
        actor: ActorSelector::Target,
        origin: ActorSelector::Self_,
        vector: (1, -2, 3),
        radial: -4,
        locomotor: Some(LocomotorId(258)),
    }
    .encode(&mut bytes);
    let mut expected = vec![62, 1, 0];
    for component in [1_i64, -2, 3, -4] {
        expected.extend_from_slice(&component.to_le_bytes());
    }
    expected.extend_from_slice(&[1, 2, 1, 0, 0]);
    assert_eq!(bytes, expected);
}

#[test]
fn m4b_operations_use_explicit_codes_and_numeric_operands() {
    let mut bytes = Vec::new();
    EventOp::Fire.encode(&mut bytes);
    EventOp::StatusExpired(StatusId(258)).encode(&mut bytes);
    EventOp::CellEntered.encode(&mut bytes);
    assert_eq!(bytes, [41, 42, 2, 1, 0, 0, 43]);
    bytes.clear();
    ConditionOp::Chance {
        pct: 50_i64 << 32,
        salt: 7,
    }
    .encode(&mut bytes);
    let mut expected = vec![14];
    expected.extend_from_slice(&(50_i64 << 32).to_le_bytes());
    expected.extend_from_slice(&7_u64.to_le_bytes());
    assert_eq!(bytes, expected);
    bytes.clear();
    EffectOp::TransferTileCounter(
        TileResourceId(2),
        ActorSelector::Self_,
        CounterId(3),
        4,
        Some(5),
    )
    .encode(&mut bytes);
    let mut expected = vec![61];
    expected.extend_from_slice(&2_u32.to_le_bytes());
    expected.push(0);
    expected.extend_from_slice(&3_u32.to_le_bytes());
    expected.extend_from_slice(&4_i64.to_le_bytes());
    expected.push(1);
    expected.extend_from_slice(&5_i64.to_le_bytes());
    assert_eq!(bytes, expected);
}

#[test]
fn production_records_have_stable_encodings() {
    let mut bytes = Vec::new();
    AbilityCost {
        counter: CounterId(258),
        amount: 100,
    }
    .encode(&mut bytes);
    assert_eq!(bytes, [2, 1, 0, 0, 100, 0, 0, 0, 0, 0, 0, 0]);
    bytes.clear();
    AbilityDef {
        payment: PaymentPlan::Paid {
            scale: None,
            mode: CostMode::Prepay,
            costs: vec![AbilityCost {
                counter: CounterId(258),
                amount: 100,
            }],
        },
        ..AbilityDef::default()
    }
    .encode(&mut bytes);
    let mut expected = vec![0; 11]; // trigger, start conditions, abandon_when(None), search area and select conditions
    expected.extend_from_slice(&1_u16.to_le_bytes()); // default burst
    expected.extend_from_slice(&[0; 6]); // burst delay, filter and cooldown
    expected.extend_from_slice(&[0; 4]); // effects
    expected.extend_from_slice(&[0, 1, 0]); // charge and cost presence
    expected.extend_from_slice(&[2, 1, 0, 0, 100, 0, 0, 0, 0, 0, 0, 0]);
    expected.extend_from_slice(&[0; 4]); // cast steps
    expected.extend_from_slice(&[0, 0]); // queue and entity
    expected.extend_from_slice(&[0; 4]); // eject effects
    expected.extend_from_slice(&[0; 4]); // data links
    expected.extend_from_slice(&[6, 0, 0]); // RechargeSpeed, Target, Shot cost scope
    assert_eq!(bytes, expected);
    bytes.clear();
    QueueManagerDef {
        scope: Scope::Entity,
        concurrency: 1,
        capacity: 256,
        exit_offsets: vec![(1, -2), (-64, 64)],
        service: None,
        rally_offset: None,
    }
    .encode(&mut bytes);
    assert_eq!(
        bytes,
        [
            0, 1, 0, 0, 1, 2, 0, 0, 0, 1, 0, 0, 0, 254, 255, 255, 255, 192, 255, 255, 255, 64, 0,
            0, 0, 0, 0
        ]
    );
}

#[test]
fn same_owner_and_limited_transfer_have_explicit_layouts() {
    let mut bytes = Vec::new();
    ConditionOp::SameOwner(ActorSelector::Self_, ActorSelector::Target).encode(&mut bytes);
    assert_eq!(bytes, [13, 0, 1]);
    bytes.clear();
    AbilityDef {
        activation: Activation {
            elevation: None,
            charge_condition: None,
            public_activation: false,
            sustain: None,
            subject: AbilitySubject::Entity,
            grant_tag: None,
            dispatch: None,
            triggers: Some(TriggerMode::ACTIVE),
        },
        start_conditions: vec![ConditionOp::SameOwner(
            ActorSelector::Self_,
            ActorSelector::Target,
        )],
        ..AbilityDef::default()
    }
    .encode(&mut bytes);
    assert_eq!(&bytes[..9], &[1, 1, 1, 0, 0, 0, 13, 0, 1]);
    bytes.clear();
    EffectOp::TransferCounterScaled(
        ActorSelector::Self_,
        CounterId(258),
        ActorSelector::OwnerHouse,
        CounterId(3),
        25,
        crate::TransferTerms {
            limit: Some(2),
            ..Default::default()
        },
    )
    .encode(&mut bytes);
    assert_eq!(
        bytes,
        [
            6, 0, 2, 1, 0, 0, 3, 3, 0, 0, 0, 25, 0, 0, 0, 0, 0, 0, 0, 1, 2, 0, 0, 0, 0, 0, 0, 0
        ]
    );
    bytes.clear();
    EffectOp::TransferCounterScaled(
        ActorSelector::Self_,
        CounterId(0),
        ActorSelector::Target,
        CounterId(1),
        1,
        crate::TransferTerms::default(),
    )
    .encode(&mut bytes);
    assert_eq!(
        bytes,
        [6, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]
    );
}

#[test]
fn cast_inputs_and_relocation_have_stable_layouts() {
    let mut bytes = Vec::new();
    EffectOp::Relocate(
        ActorSelector::TargetGroup,
        DestinationSelector::TargetCell,
        RelocationMode::Atomic,
    )
    .encode(&mut bytes);
    assert_eq!(bytes, [48, 4, 2]);
    bytes.clear();
    EffectOp::PlaceBlueprintAt(ActorSelector::Self_, DestinationSelector::TargetCell)
        .encode(&mut bytes);
    assert_eq!(bytes, [58, 0, 2]);
    bytes.clear();
    CastStepDef {
        input: Some(CastInput::Cell),
        capture: CapturePlan::Selected(SearchAreaId(258)),
        ..CastStepDef::default()
    }
    .encode(&mut bytes);
    assert_eq!(bytes, [0, 1, 1, 1, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn trigger_flags_and_auto_search_have_explicit_codes() {
    let mut bytes = Vec::new();
    TriggerMode::ACTIVE.encode(&mut bytes);
    TriggerMode::AUTO.encode(&mut bytes);
    (TriggerMode::ACTIVE | TriggerMode::AUTO).encode(&mut bytes);
    assert_eq!(bytes, [1, 2, 3]);
    bytes.clear();
    CastStepDef {
        input: Some(CastInput::Entity),
        capture: CapturePlan::Selected(SearchAreaId(1)),
        auto_search_area: Some(SearchAreaId(258)),
        auto_search_origin: Some(AutoSearchOrigin::Previous),
        ..CastStepDef::default()
    }
    .encode(&mut bytes);
    assert_eq!(
        bytes,
        [0, 1, 0, 1, 1, 0, 0, 0, 1, 2, 1, 0, 0, 1, 1, 0, 0, 0, 0, 0]
    );
}

#[test]
fn topology_operations_have_explicit_encodings() {
    let mut bytes = Vec::new();
    EventOp::EnterContainer.encode(&mut bytes);
    EventOp::ExitContainer.encode(&mut bytes);
    EffectOp::EnterContainer(ActorSelector::Self_, ActorSelector::Target).encode(&mut bytes);
    EffectOp::ExitContainer(ActorSelector::Self_, false).encode(&mut bytes);
    EffectOp::AttachEntity(ActorSelector::Child, ActorSelector::Source).encode(&mut bytes);
    EffectOp::DetachEntity(ActorSelector::Child, false).encode(&mut bytes);
    EffectOp::PlaceBlueprint(ActorSelector::Self_).encode(&mut bytes);
    EffectOp::TransformEntity(
        ActorSelector::Self_,
        TemplateId(258),
        TransformInherit::LIFE_RATIO,
        (0, 0),
    )
    .encode(&mut bytes);
    EffectOp::RecordOwner(ActorSelector::Self_).encode(&mut bytes);
    EffectOp::TransferOwner(ActorSelector::Target, ActorSelector::OwnerHouse).encode(&mut bytes);
    EffectOp::RestoreOwner(ActorSelector::Target).encode(&mut bytes);
    assert_eq!(
        bytes,
        [
            37, 38, 49, 0, 1, 50, 0, 51, 5, 6, 52, 5, 53, 0, 54, 0, 2, 1, 0, 0, 1, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 55, 0, 56, 1, 3, 57, 1
        ]
    );
    bytes.clear();
    EntityDef {
        vision_radius: 64,
        container_capacity: Some(256),
        count_members: true,
        fire_from_host: Some(crate::FirePorts {
            range_bonus: 2,
            alternate: true,
            platform_fire: false,
            damage_multiplier: 6_i64 << 32,
            blocked_by: None,
        }),
        cargo_size: 3,
        container_size_limit: Some(6),
        container_max_depth: None,
        exit_surfaces: Some(SurfaceMask(2)),
        attachment_offset: Some((1, -2, 3)),
        footprint: vec![(0, 0)],
        footprint_surfaces: Some(SurfaceMask(3)),
        footprint_adjacent: Some(SurfaceMask(2)),
        blueprint: true,
        ..EntityDef::default()
    }
    .encode(&mut bytes);
    assert_eq!(
        bytes,
        [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            1, 0, 193, 2, 1, 0, 0, 0, 0, 0, 6, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 254, 255, 255,
            255, 255, 255, 255, 255, 3, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
            3, 225, 2, 2, 3, 0, 1, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 64, 0, 0, 0
        ]
    );
    bytes.clear();
    QueueManagerDef {
        rally_offset: Some((-1, 2)),
        ..QueueManagerDef::default()
    }
    .encode(&mut bytes);
    assert_eq!(
        bytes,
        [
            0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 1, 255, 255, 255, 255, 2, 0, 0, 0
        ]
    );
}

#[test]
fn house_outcomes_have_explicit_encodings() {
    let mut bytes = Vec::new();
    EventOp::HouseDefeated.encode(&mut bytes);
    EffectOp::DefeatHouse(ActorSelector::OwnerHouse).encode(&mut bytes);
    EffectOp::VictoryHouse(ActorSelector::CasterHouse).encode(&mut bytes);
    assert_eq!(bytes, [39, 59, 3, 60, 11]);
}

#[test]
fn area_effects_have_explicit_stable_encodings() {
    let mut bytes = Vec::new();
    EffectOp::SearchArea(ActorSelector::Target, SearchAreaId(258), EffectId(3)).encode(&mut bytes);
    assert_eq!(bytes, [30, 1, 2, 1, 0, 0, 3, 0, 0, 0]);
    bytes.clear();
    EffectOp::DestroyEntity(ActorSelector::Target).encode(&mut bytes);
    assert_eq!(bytes, [31, 1]);
    bytes.clear();
    EffectOp::ApplyStatus(ActorSelector::Target, StatusId(0x12345678)).encode(&mut bytes);
    assert_eq!(bytes, [41, 1, 0x78, 0x56, 0x34, 0x12]);
    bytes.clear();
    EffectOp::RemoveStatus(ActorSelector::Self_, StatusId(0)).encode(&mut bytes);
    assert_eq!(bytes, [42, 0, 0, 0, 0, 0]);
}

#[test]
fn owned_counts_distinguish_the_current_house_from_an_entity_owner() {
    let mut bytes = Vec::new();
    ValueOp::OwnedCount(ActorSelector::OwnerHouse, TagId(258)).encode(&mut bytes);
    assert_eq!(bytes, [27, 2, 1, 0, 0]);
    bytes.clear();
    ValueOp::OwnedCount(ActorSelector::Target, TagId(258)).encode(&mut bytes);
    assert_eq!(bytes, [36, 1, 2, 1, 0, 0]);
}

#[test]
fn value_and_damage_operation_codes_are_stable() {
    let mut bytes = Vec::new();
    EventOp::PreArmorDamage.encode(&mut bytes);
    ActorSelector::CasterHouse.encode(&mut bytes);
    ValueOp::Raw.encode(&mut bytes);
    ValueOp::Clamp.encode(&mut bytes);
    EffectOp::SetDamage(ValueInput::Expr(ValueExprId(258))).encode(&mut bytes);
    assert_eq!(bytes, [35, 11, 5, 14, 44, 1, 2, 1, 0, 0]);
    bytes.clear();
    EventOp::PostDealDamage.encode(&mut bytes);
    EffectOp::Heal(ActorSelector::Target, ValueInput::Expr(ValueExprId(258))).encode(&mut bytes);
    assert_eq!(bytes, [36, 47, 1, 1, 2, 1, 0, 0]);
    bytes.clear();
    EffectOp::DealDamage(
        ActorSelector::Target,
        ValueInput::Expr(ValueExprId(258)),
        None,
        Some(ActorSelector::Self_),
    )
    .encode(&mut bytes);
    assert_eq!(bytes, [43, 1, 1, 2, 1, 0, 0, 0, 1, 0]);
}

#[test]
fn pathfinding_policies_have_explicit_scoped_codes() {
    let mut bytes = Vec::new();
    for value in [
        super::super::BlockedGoal::Adjacent,
        super::super::BlockedGoal::Fail,
    ] {
        value.encode(&mut bytes);
    }
    for value in [
        super::super::UnreachableGoal::Stop,
        super::super::UnreachableGoal::Project,
    ] {
        value.encode(&mut bytes);
    }
    for value in [
        super::super::CornerMode::Loose,
        super::super::CornerMode::TerrainOnly,
        super::super::CornerMode::Strict,
    ] {
        value.encode(&mut bytes);
    }
    assert_eq!(bytes, [0, 1, 0, 1, 0, 1, 2]);
}

#[test]
fn scalar_field_payload_is_checked_on_both_paths() {
    let c=crate::compile_ini("test","[CellField:F]\nPulseInterval=1\nMaxLevel=2\nLifetimePerLevel=3\nDecayInterval=4\nPulseSignal=P\n[Event:P]\nEvent=OnCustomSignal(P)\nGlobal=yes\nEffect=Eff_AddField(Self,F,1,2)\n").unwrap();
    let mut bytes = c.rules.to_bytes();
    let decode = super::super::decode::decode_tables;
    let got = decode(&bytes).unwrap();
    assert_eq!(got.cell_fields, c.rules.cell_fields);
    let marker = bytes.windows(7).position(|x| x == b"FIELDS\0").unwrap();
    assert!(decode(&bytes[..marker]).is_err());
    let base = marker + 7 + 4;
    for offset in [0, 2, 4, 6] {
        let mut invalid = bytes.clone();
        invalid[base + offset..base + offset + 2].fill(0);
        assert!(decode(&invalid).is_err());
    }
    bytes[base + 8..base + 12].fill(255);
    assert!(decode(&bytes).is_err());
}

#[test]
fn house_activation_is_tagged_and_rejects_wrong_scope_or_reference() {
    let c=crate::compile_ini("grant.ini", "[Tag:Permit]\n[Ability:A]\nSubject=House\nGrantTag=Permit\nTriggerMode=Active\nEffects=Eff_SetTag(OwnerHouse,Permit,false)\n").unwrap();
    let bytes = c.rules.to_bytes();
    let decode = super::super::decode::decode_tables;
    assert_eq!(decode(&bytes).unwrap().abilities, c.rules.abilities);
    let mut record = Vec::new();
    c.rules.abilities[0].encode(&mut record);
    let at = bytes
        .windows(record.len())
        .position(|b| b == record)
        .unwrap();
    assert_eq!(&record[..6], &[7, 0, 0, 0, 0, 1]);
    for (offset, v) in [(0, 5), (0, 15), (1, 1), (5, 0), (5, 2), (5, 3)] {
        let mut bad = bytes.clone();
        bad[at + offset] = v;
        assert!(decode(&bad).is_err(), "offset {offset}={v}");
    }
    assert!(decode(&bytes[..at + 4]).is_err());
}

#[test]
fn match_phase_checks_source_and_binary_bounds() {
    let source = |args: &str| {
        crate::compile_ini(
            "phase.ini",
            &format!("[Condition:Pulse]\nOp=Cond_FramePhase({args})\n"),
        )
    };
    for args in ["0,0", "5,5", "4,7", "-1,0", "9,-1", "30", "4294967296,0"] {
        assert!(source(args).is_err(), "{args}");
    }
    let bytes = source("30,7").unwrap().rules.to_bytes();
    let decode = super::super::decode::decode_tables;
    assert!(decode(&bytes).is_ok());
    let pos = bytes
        .windows(9)
        .position(|window| window == [32, 30, 0, 0, 0, 7, 0, 0, 0])
        .unwrap();
    for (index, value) in [(1, 0), (5, 30), (5, 31)] {
        let mut bad = bytes.clone();
        bad[pos + index] = value;
        assert!(decode(&bad).is_err());
    }
}

#[test]
fn diplomacy_bounds_and_group_selectors_are_checked_before_play() {
    let compile = |scope: &str, gate: &str, limit: u32| {
        crate::compile_ini(
            "room.ini",
            &format!(
                "[Condition:Gate]\nOp=Cond_ValueGT(ActiveCount({scope}),0)\n[Diplomacy]\nChangeCondition={gate}\nMinimumAlliances={limit}\nAutoTargetExemptTag=Known\nAutoTargetLeaseDelay=15\n[Tag:Known]\n"
            ),
        )
    };
    for (scope, limit) in [("House", 1), ("Side", 32), ("Alliance", 2)] {
        let c = compile(scope, "Gate", limit).unwrap();
        let bytes = c.rules.to_bytes();
        let decode = super::super::decode::decode_tables;
        let got = decode(&bytes).unwrap();
        assert_eq!(got.diplomacy, c.rules.diplomacy);
        let end = bytes.len();
        for (index, byte) in [
            (end - 1, 255),
            (end - 5, 2),
            (end - 6, 0),
            (end - 6, 33),
            (end - 7, 255),
            (end - 11, 2),
        ] {
            let mut bad = bytes.clone();
            bad[index] = byte;
            assert!(decode(&bad).is_err(), "{index}");
        }
        assert!(decode(&bytes[..end - 1]).is_err());
    }
    for (scope, gate, limit) in [
        ("Global", "Gate", 1),
        ("House", "Other", 1),
        ("Side", "Gate", 0),
        ("Alliance", "Gate", 33),
    ] {
        assert!(compile(scope, gate, limit).is_err());
    }
    for bad in [
        "[Diplomacy]\nAutoTargetExemptTag=Unknown\n",
        "[Diplomacy]\nAutoTargetLeaseDelay=-1\n",
        "[Diplomacy:A]\nMinimumAlliances=2\n",
        "[Tag:Old]\n[Entity:X]\nBlueprint=yes\nPlacement.Range=2\nPlacement.ProviderTag=Old\n",
        "[Tag:Old]\n[Entity:X]\nBlueprint=yes\nPlacement.Range=2\nPlacement.ProviderFilter=Old\n",
    ] {
        assert!(crate::compile_ini("bad.ini", bad).is_err(), "{bad}");
    }
}

#[test]
fn public_timer_checks_index_actor_charge_and_provider_in_text_and_bytes() {
    let text = "[Counter:Stock]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n\
        [Entity:Relay]\nCounters=Stock\nAbilities=Launch\nEvents=Charged\n\
        [Ability:Launch]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Stock(1)\n\
        Effects=Eff_ResetTimer(Self,Charged,120)\n\
        [Event:Charged]\nEvent=OnCustomSignal(Charged)\nEffect=Eff_SetCounter(Self,Stock,2)\n\
        [UiBinding:Display]\nSource=PublicTimer(Launch,1,Stock,Relay)\n";
    let compile = |ini: &str| crate::compile_ini("clock.ini", ini);
    let rules = compile(text).unwrap().rules;
    let house = text
        .replace("Scope=Entity", "Scope=House")
        .replace("Counters=Stock\nAbilities=Launch\nEvents=Charged\n", "")
        .replace("(Self,", "(OwnerHouse,")
        .replace("Event=OnCustomSignal", "Global=yes\nEvent=OnCustomSignal")
        .replace(",Stock,Relay)", ",Stock)");
    let decode = super::super::decode::decode_tables;
    assert!(decode(&compile(&house).unwrap().rules.to_bytes()).is_ok());
    for bad in [
        text.replace(",1,Stock", ",0,Stock"),
        text.replace(",1,Stock", ",2,Stock"),
        text.replace(",1,Stock", ",256,Stock"),
        text.replace("Stock,Relay)", "Stock)"),
        text.replace("Launch,1,Stock,Relay", "Charged,Stock"),
        text.replace("Stock,Relay)", "Stock,X)"),
        text.replace("Events=Charged", ""),
        text.replace("CostMode=PayOnCast\nCost=Stock(1)\n", ""),
        format!("{text}VisualSlot=Slot\n[UiSlot:Slot]\n"),
        house.replace(",Stock)", ",Stock,Relay)"),
    ] {
        assert!(compile(&bad).is_err(), "{bad}");
    }
    let bytes = rules.to_bytes();
    assert_eq!(decode(&bytes).unwrap().ui_bindings, rules.ui_bindings);
    let source = rules.ui_bindings[0].source.unwrap();
    let mut marker = Vec::new();
    source.encode(&mut marker);
    let at = bytes
        .windows(marker.len())
        .rposition(|b| b == marker)
        .unwrap();
    for (offset, value) in [(1, 255), (5, 0), (5, 2), (6, 255), (10, 2), (11, 255)] {
        let mut bad = bytes.clone();
        bad[at + offset] = value;
        assert!(decode(&bad).is_err(), "{offset}={value}");
    }
}
