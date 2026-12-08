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
        (
            p.direction_tiebreak,
            p.turn_cost,
            p.gather_ray_steps,
            p.close_enough_radius
        ),
        (true, 0, 6, 3)
    );
    let l = &defaults.rules.locomotors[0];
    assert_eq!(l.corner_arc_radius, 1 << 31);
    assert_eq!(
        (
            l.corner_arc,
            l.acceleration,
            l.deceleration,
            l.slowdown_distance
        ),
        (CornerArc::None, 0, 0, 0)
    );
    let ini = "[Pathfinding]\nHeuristic=Octile\nPathSmoothing=DirectRay\nGroupFormation=PreserveOffset\nDirectionTiebreak=no\nTurnCost=4294967295\nGatherRaySteps=65535\nCloseEnoughRadius=65535\n[Locomotor:G]\nMode=Ground\nCornerArc=TwoCellArc\nCornerArcRadius=0.25\nAcceleration=0.25\nDeceleration=0.5\nSlowdownDistance=2\n";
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
        (
            p.direction_tiebreak,
            p.turn_cost,
            p.gather_ray_steps,
            p.close_enough_radius
        ),
        (false, u32::MAX, u16::MAX, u16::MAX)
    );
    let l = &compiled.rules.locomotors[0];
    assert_eq!(l.corner_arc_radius, 1 << 30);
    assert_eq!(
        (
            l.corner_arc,
            l.acceleration,
            l.deceleration,
            l.slowdown_distance
        ),
        (CornerArc::TwoCellArc, 1 << 30, 1 << 31, 2 << 32)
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
        "[Locomotor:G]\nMode=Ground\nCornerArcRadius=0.000000000232830644\n",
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
        "Acceleration=-1",
        "Deceleration=-1",
        "SlowdownDistance=-1",
        "CornerArc=CellArc\nSubCellSlots=3",
        "CornerArc=TwoCellArc\nSubCellSlots=5",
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
            "Deceleration=1",
            "SlowdownDistance=1",
        ] {
            assert!(
                compile_ini("bad", &format!("[Locomotor:L]\nMode={mode}\n{field}\n")).is_err(),
                "{mode}: {field}"
            );
        }
    }
    let vector = compile_ini("vector", "[Locomotor:F]\nMode=Flight\nAcceleration=0.5\n").unwrap();
    assert_eq!(
        vector.rules.locomotors[0]
            .vector_motion
            .as_ref()
            .unwrap()
            .acceleration,
        1 << 31
    );
    assert_eq!(vector.rules.locomotors[0].acceleration, 0);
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
        "DirectionTiebreak=no",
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
        "CornerArc=TwoCellArc",
        "CornerArcRadius=0.25",
        "Acceleration=0.25",
        "Deceleration=0.25",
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
