// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    CornerArc, GroupFormation, Heuristic, PathSmoothing, compile_ini,
    vrules::{StripMode, export_runtime_rules, read_runtime_rules},
};

#[test]
fn defaults_and_authored_values_round_trip() {
    let defaults = compile_ini("defaults", "[Locomotor:G]\nMode=Ground\n").unwrap();
    let p = &defaults.rules.pathfinding;
    assert_eq!(
        (p.heuristic, p.path_smoothing, p.group_formation),
        (
            Heuristic::Euclidean,
            PathSmoothing::Octile,
            GroupFormation::Gather
        )
    );
    assert_eq!(
        (p.turn_cost, p.gather_ray_steps, p.close_enough_radius),
        (0, 6, 3)
    );
    let l = &defaults.rules.locomotors[0];
    assert_eq!(l.corner_arc_radius, 1 << 31);
    assert_eq!(
        (
            l.corner_arc,
            l.accel_fraction,
            l.brake_fraction,
            l.slowdown_distance
        ),
        (CornerArc::None, 0, 0, 0)
    );
    let ini = "[Pathfinding]\nHeuristic=Octile\nPathSmoothing=DirectRay\nGroupFormation=PreserveOffset\nTurnCost=4294967295\nGatherRaySteps=65535\nCloseEnoughRadius=65535\n[Locomotor:G]\nMode=Ground\nCornerArc=CellArc\nCornerArcRadius=0.25\nAccelFraction=0.25\nBrakeFraction=0.5\nSlowdownDistance=2\n";
    let compiled = compile_ini("authored", ini).unwrap();
    let p = &compiled.rules.pathfinding;
    assert_eq!(
        (p.heuristic, p.path_smoothing, p.group_formation),
        (
            Heuristic::Octile,
            PathSmoothing::DirectRay,
            GroupFormation::PreserveOffset
        )
    );
    assert_eq!(
        (p.turn_cost, p.gather_ray_steps, p.close_enough_radius),
        (u32::MAX, u16::MAX, u16::MAX)
    );
    let l = &compiled.rules.locomotors[0];
    assert_eq!(l.corner_arc_radius, 1 << 30);
    assert_eq!(
        (
            l.corner_arc,
            l.accel_fraction,
            l.brake_fraction,
            l.slowdown_distance
        ),
        (CornerArc::CellArc, 1 << 30, 1 << 31, 2 << 32)
    );
    let loaded =
        read_runtime_rules(&export_runtime_rules(&compiled, StripMode::All).unwrap()).unwrap();
    assert_eq!(compiled.rules, loaded.rules);
    assert_ne!(
        defaults.rules.simulation_fingerprint(),
        compiled.rules.simulation_fingerprint()
    );
}

#[test]
fn bad_values_modes_and_subcell_slots_are_rejected() {
    let minimum = compile_ini(
        "minimum",
        "[Locomotor:G]\nMode=Ground\nCornerArc=CellArc\nCornerArcRadius=0.000000000232830644\n",
    )
    .unwrap();
    assert_eq!(minimum.rules.locomotors[0].corner_arc_radius, 1);
    for field in [
        "Heuristic=Bad",
        "PathSmoothing=Bad",
        "GroupFormation=Bad",
        "DirectionTiebreak=maybe",
        "TurnCost=-1",
        "TurnCost=4294967296",
        "GatherRaySteps=65536",
        "CloseEnoughRadius=65536",
    ] {
        assert!(
            compile_ini("bad", &format!("[Pathfinding]\n{field}\n")).is_err(),
            "{field}"
        );
    }
    for field in [
        "CornerArc=Bad",
        "CornerArcRadius=0",
        "CornerArcRadius=-0.25",
        "CornerArcRadius=0.500000001",
        "CornerArcRadius=0.0000000001",
        "AccelFraction=-1",
        "BrakeFraction=-1",
        "SlowdownDistance=-1",
        "CornerArc=CellArc\nSubCellSlots=3",
        "CornerArc=CellArc\nSubCellSlots=5",
    ] {
        assert!(
            compile_ini("bad", &format!("[Locomotor:G]\nMode=Ground\n{field}\n")).is_err(),
            "{field}"
        );
    }
    for mode in ["Flight", "Ballistic", "Teleport"] {
        for field in [
            "CornerArc=CellArc",
            "CornerArcRadius=0.5",
            "BrakeFraction=1",
            "SlowdownDistance=1",
        ] {
            assert!(
                compile_ini("bad", &format!("[Locomotor:L]\nMode={mode}\n{field}\n")).is_err(),
                "{mode}: {field}"
            );
        }
    }
    let vector = compile_ini("vector", "[Locomotor:F]\nMode=Flight\nThrust=0.5\n").unwrap();
    assert_eq!(
        vector.rules.locomotors[0]
            .vector_motion
            .as_ref()
            .unwrap()
            .thrust,
        1 << 31
    );
    assert_eq!(vector.rules.locomotors[0].accel_fraction, 0);
}

#[test]
fn each_new_field_participates_in_simulation_fingerprint() {
    let base = compile_ini("base", "[Locomotor:G]\nMode=Ground\n")
        .unwrap()
        .rules
        .simulation_fingerprint();
    for field in [
        "Heuristic=Octile",
        "PathSmoothing=DirectRay",
        "GroupFormation=PreserveOffset",
        "TurnCost=16",
        "GatherRaySteps=0",
        "CloseEnoughRadius=0",
    ] {
        let ini = format!("[Pathfinding]\n{field}\n[Locomotor:G]\nMode=Ground\n");
        let fingerprint = compile_ini("changed", &ini)
            .unwrap()
            .rules
            .simulation_fingerprint();
        assert_ne!(base, fingerprint, "{field}");
    }
    for field in [
        "CornerArc=CellArc",
        "CornerArc=CellArc\nCornerArcRadius=0.25",
        "AccelFraction=0.25",
        "BrakeFraction=0.25",
        "SlowdownDistance=0.25",
    ] {
        let ini = format!("[Locomotor:G]\nMode=Ground\n{field}\n");
        let fingerprint = compile_ini("changed", &ini)
            .unwrap()
            .rules
            .simulation_fingerprint();
        assert_ne!(base, fingerprint, "{field}");
    }
}

#[test]
fn motion_and_ability_policies_are_typed_in_both_rule_paths() {
    let src = "[Locomotor:G]\nMode=Ground\nBrakeFloor=0.125\n\
 [Locomotor:F]\nMode=Flight\nSpeedPerTick=0.5\nFlightGuidance=Course\nApproachTolerance=0.2\nApproachAlignment=0.9\nReentryDistance=1.5\nReentryAlignment=0.8\nLandingRadius=0\n\
 [QueueManager:Q]\nExitOffsets=Offset(1,0)\n[Entity:X]\n[Ability:A]\nQueueManager=Q\nProduceEntity=X\nProductPlacement=Target\nChargeModifier=RechargeSpeed\n";
    let c = compile_ini("policy", src).unwrap();
    let bytes = export_runtime_rules(&c, StripMode::All).unwrap();
    let loaded = read_runtime_rules(&bytes).unwrap();
    assert_eq!(loaded.rules.locomotors, c.rules.locomotors);
    assert_eq!(loaded.rules.abilities, c.rules.abilities);
    assert!(!loaded.rules.abilities[0].uses_exits());
    for (key, bad) in [
        ("BrakeFloor=0.125", "BrakeFloor=0"),
        ("BrakeFloor=0.125", "BrakeFloor=1.01"),
        ("BrakeFloor=0.125", "LandingRadius=0"),
        ("LandingRadius=0", "LandingRadius=17"),
        ("FlightGuidance=Course", "FlightGuidance=Direct"),
        ("ApproachTolerance=0.2", "ApproachTolerance=-1"),
        ("ApproachAlignment=0.9", "ApproachAlignment=2"),
        ("ReentryDistance=1.5", "ReentryDistance=0"),
        ("ReentryAlignment=0.8", "ReentryAlignment=-1"),
        ("ChargeModifier=RechargeSpeed", "ChargeModifier=MoveSpeed"),
        ("ProductPlacement=Target", "ProductPlacement=Other"),
        ("ProduceEntity=X", ""),
    ] {
        assert!(
            compile_ini("bad", &src.replace(key, bad)).is_err(),
            "{key} -> {bad}"
        );
    }
    assert!(
        compile_ini(
            "bad",
            &src.replace("ProductPlacement=Target", "ProductPlacement=Exit")
                .replace("ExitOffsets=Offset(1,0)", "")
        )
        .is_err()
    );
}

#[test]
fn cut_requires_cell_arc_and_a_strict_fraction() {
    for fields in [
        "CornerArcCut=0.7",
        "CornerArc=CellArc\nCornerArcCut=1",
        "CornerArc=CellArc\nCornerArcCut=0",
        "CornerArc=CellArc\nCornerArcCut=-0.25",
    ] {
        assert!(compile_ini("cut.ini", &format!("[Locomotor:G]\nMode=Ground\n{fields}")).is_err());
    }
}
