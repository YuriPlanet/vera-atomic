// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    BlockedGoal, CornerMode, IniLayer, PathfindingDef, RuleKind, UnreachableGoal, compile_ini,
    compile_layers,
};

#[test]
fn defaults_and_boundaries_are_typed_without_an_extra_cost_ceiling() {
    let default = compile_ini("default.ini", "").unwrap().rules;
    assert_eq!(default.pathfinding, PathfindingDef::default());
    let expected = PathfindingDef {
        outside_playable_tag: None,
        corridor_retry: false,
        passage_rules: Vec::new(),
        following_trail_multiplier: 0,
        orthogonal_step_cost: 1000,
        diagonal_step_cost: 1004,
        target_cell_cost: true,
        blocked_goal: BlockedGoal::Adjacent,
        unreachable_goal: UnreachableGoal::Stop,
        corner_mode: CornerMode::Loose,
        path_delay: 8,
        enemy_occupied_cost: 20,
        moving_ally_cost: 0,
        jammed_ally_cost: 3,
        route_around_ally_cost: 999,
        idle_ally_cost: 7,
        blocked_neighbor_penalty: 0,
        jam_lookahead_hops: 10,
        replan_urgency_steps: [0, 1, 2],
        ..PathfindingDef::default()
    };
    assert_eq!(default.pathfinding, expected);
    let text = "[Pathfinding]\nMovingAllyCost=4294967295\nJammedAllyCost=4294967295\nRouteAroundAllyCost=4294967295\nIdleAllyCost=4294967295\nBlockedNeighborPenalty=0\nJamLookaheadHops=65535\nReplanUrgencySteps=0,127,255\n";
    let rules = compile_ini("bounds.ini", text).unwrap().rules;
    assert_eq!(rules.pathfinding.moving_ally_cost, u32::MAX);
    assert_eq!(rules.pathfinding.idle_ally_cost, u32::MAX);
    assert_eq!(rules.pathfinding.blocked_neighbor_penalty, 0);
    assert_eq!(rules.pathfinding.jam_lookahead_hops, u16::MAX);
    assert_eq!(rules.pathfinding.replan_urgency_steps, [0, 127, 255]);
    let zero_hops = compile_ini("zero.ini", "[Pathfinding]\nJamLookaheadHops=0\n").unwrap();
    assert_eq!(zero_hops.rules.pathfinding.jam_lookahead_hops, 0);
}

#[test]
fn malformed_and_out_of_range_values_report_the_authored_line() {
    for key in ["JammedAllyCost", "RouteAroundAllyCost", "IdleAllyCost"] {
        for value in ["0", "-1", "4294967296", "no"] {
            let text = format!("[Pathfinding]\n{key}={value}\n");
            let errors = compile_ini("invalid.ini", &text).unwrap_err();
            assert!(
                errors
                    .iter()
                    .any(|e| e.source == "invalid.ini" && e.line == 2),
                "{key}={value}: {errors:?}"
            );
        }
    }
    for value in ["-1", "4294967296", "no"] {
        let text = format!("[Pathfinding]\nMovingAllyCost={value}\n");
        assert!(compile_ini("invalid.ini", &text).is_err(), "{text}");
    }
    let zero = compile_ini("zero.ini", "[Pathfinding]\nMovingAllyCost=0\n").unwrap();
    assert_eq!(zero.rules.pathfinding.moving_ally_cost, 0);
    for field in [
        "SearchClosure=Unknown",
        "BlockedNeighborPenalty=-1",
        "BlockedNeighborPenalty=4294967296",
        "JamLookaheadHops=65536",
        "JamLookaheadHops=-1",
        "ReplanUrgencySteps=",
        "ReplanUrgencySteps=0,1",
        "ReplanUrgencySteps=0,1,2,3",
        "ReplanUrgencySteps=1,2,3",
        "ReplanUrgencySteps=0,1,1",
        "ReplanUrgencySteps=0,2,1",
        "ReplanUrgencySteps=0,1,256",
        "Unknown=1",
    ] {
        let errors = compile_ini("invalid.ini", &format!("[Pathfinding]\n{field}\n")).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.source == "invalid.ini" && e.line == 2),
            "{field}: {errors:?}"
        );
    }
    for text in [
        "[Pathfinding:Named]\n",
        "[Pathfinding]\n[Pathfinding]\n",
        "[Pathfinding]\nMovingAllyCost=1\nMovingAllyCost=2\n",
    ] {
        assert!(compile_ini("invalid.ini", text).is_err(), "{text}");
    }
}

#[test]
fn layers_share_one_singleton() {
    let layers = [
        IniLayer {
            name: "base",
            text: "[Pathfinding]\nJammedAllyCost=11\nMovingAllyCost=3\n",
        },
        IniLayer {
            name: "mod",
            text: "[Pathfinding]\nMovingAllyCost=9\n",
        },
    ];
    let c = compile_layers(&layers).unwrap();
    assert_eq!(c.rules.pathfinding.moving_ally_cost, 9);
    assert_eq!(c.rules.pathfinding.jammed_ally_cost, 11);
    let equivalent = compile_ini(
        "one",
        "[Pathfinding]\nMovingAllyCost=9\nJammedAllyCost=11\n",
    )
    .unwrap();
    assert_eq!(c.rules.to_bytes(), equivalent.rules.to_bytes());
    let base = compile_ini("base", "[Entity:Tank]\n[Tag:Mobile]\n").unwrap();
    let with = compile_ini(
        "with",
        "[Pathfinding]\nMovingAllyCost=2\n[Entity:Tank]\n[Tag:Mobile]\n",
    )
    .unwrap();
    for kind in [RuleKind::Entity, RuleKind::Tag] {
        let ids = |c: &engine_schema::Compilation| {
            c.symbols
                .iter()
                .filter(|entry| entry.kind == kind)
                .map(|entry| (entry.name.clone(), entry.id))
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&base), ids(&with));
    }
}

#[test]
fn every_pathfinding_field_is_in_current_encoding() {
    let base = compile_ini("base", "").unwrap().rules;
    assert_eq!(&base.to_bytes()[..3], &[0x56, 0x41, 0]);
    for field in [
        "OrthogonalStepCost=999",
        "DiagonalStepCost=1414",
        "TargetCellCost=no",
        "BlockedGoal=Fail",
        "UnreachableGoal=Project",
        "CornerMode=TerrainOnly",
        "PathDelay=0",
        "EnemyOccupiedCost=21",
        "MovingAllyCost=2",
        "JammedAllyCost=5",
        "RouteAroundAllyCost=998",
        "IdleAllyCost=21",
        "BlockedNeighborPenalty=5",
        "JamLookaheadHops=11",
        "ReplanUrgencySteps=0,2,4",
    ] {
        let changed = compile_ini("changed", &format!("[Pathfinding]\n{field}\n"))
            .unwrap()
            .rules;
        assert_ne!(base.fingerprint(), changed.fingerprint(), "{field}");
    }
    let layers = [
        IniLayer {
            name: "base",
            text: "[Pathfinding]\nMovingAllyCost=7\n",
        },
        IniLayer {
            name: "over",
            text: "[Pathfinding]\nJammedAllyCost=8\n",
        },
    ];
    assert_eq!(
        compile_layers(&layers).unwrap().rules.to_bytes(),
        compile_ini("one", "[Pathfinding]\nJammedAllyCost=8\nMovingAllyCost=7\n")
            .unwrap()
            .rules
            .to_bytes()
    );
}

#[test]
fn slopes_use_positive_q32_and_require_ground_mode() {
    let defaults = compile_ini("default", "[Locomotor:L]\nMode=Ground\n")
        .unwrap()
        .rules;
    assert_eq!(defaults.locomotors[0].uphill_speed_factor, 1_i64 << 32);
    assert_eq!(defaults.locomotors[0].downhill_speed_factor, 1_i64 << 32);
    let rules = compile_ini(
        "slopes",
        "[Locomotor:L]\nMode=Ground\nSpeedPerTick=1\nUphillSpeedFactor=0.75\nDownhillSpeedFactor=1.2\n",
    )
    .unwrap()
    .rules;
    assert_eq!(rules.locomotors[0].uphill_speed_factor, 3_i64 << 30);
    assert_eq!(rules.locomotors[0].downhill_speed_factor, 5_153_960_755);
    assert_ne!(defaults.fingerprint(), rules.fingerprint());
    for key in ["UphillSpeedFactor", "DownhillSpeedFactor"] {
        for value in ["0", "-1", "oops", "2147483648"] {
            let text = format!("[Locomotor:L]\nMode=Ground\n{key}={value}\n");
            let errors = compile_ini("bad", &text).unwrap_err();
            assert!(
                errors.iter().any(|e| e.source == "bad" && e.line == 3),
                "{text}"
            );
        }
        for mode in ["Flight", "Ballistic", "Teleport"] {
            assert!(
                compile_ini("bad", &format!("[Locomotor:L]\nMode={mode}\n{key}=1.2\n")).is_err()
            );
        }
        let tiny = format!("[Locomotor:L]\nMode=Ground\n{key}=0.000000000232830645\n");
        assert!(compile_ini("tiny", &tiny).is_ok());
    }
}

#[test]
fn nondefault_slope_rejects_fixed_point_underflow_on_usable_terrain() {
    for key in ["UphillSpeedFactor", "DownhillSpeedFactor"] {
        let input = format!("[Locomotor:L]\nMode=Ground\nSpeedPerTick=0.5\n{key}=0.0000000003\n");
        let errors = compile_ini("slope.ini", &input).unwrap_err();
        assert!(
            errors.iter().any(|error| error.line == 4
                && error.source == "slope.ini"
                && error.message.contains("zero speed")),
            "{errors:?}"
        );
        let road = format!(
            "[Locomotor:L]\nMode=Ground\nSpeedPerTick=1\nSpeedByLand=Road(0.5)\n{key}=0.0000000003\n"
        );
        assert!(compile_ini("road.ini", &road).is_err());
        let water = format!(
            "[Locomotor:L]\nMode=Ground\nSpeedPerTick=0.5\nSpeedByLand=Water(0.0000000003)\n{key}=0.75\n"
        );
        assert!(compile_ini("ground.ini", &water).is_ok());
        assert!(
            compile_ini(
                "amphibious.ini",
                &water.replace("Mode=Ground", "Mode=Ground\nSurfaces=Ground|Water")
            )
            .is_err()
        );
        let blocked = format!(
            "[Locomotor:L]\nMode=Ground\nSpeedPerTick=1\nSpeedByLand=Road(0)\n{key}=0.0000000003\n"
        );
        assert!(compile_ini("blocked.ini", &blocked).is_ok());
    }
    let prior = "[Locomotor:L]\nMode=Ground\nSpeedPerTick=0.5\nSpeedByLand=Road(0.0000000003)\n";
    assert!(compile_ini("prior.ini", prior).is_ok());
}

#[test]
fn beach_slope_speed_is_checked_only_when_authorized_and_nonzero() {
    for key in ["UphillSpeedFactor", "DownhillSpeedFactor"] {
        let text = format!(
            "[Locomotor:L]\nMode=Ground\nSpeedPerTick=1\nSurfaces=Ground|Water\n\
             SpeedByLand=Beach(0.5)\n{key}=0.0000000003\n"
        );
        let dry = compile_ini("dry.ini", &text).unwrap();
        assert!(dry.rules.locomotors[0].valid_ground_policy());
        let enabled = text.replace("Ground|Water", "Ground|Water|Beach");
        let errors = compile_ini("shore.ini", &enabled).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.line == 6 && e.message.contains("zero speed"))
        );
        for speed in ["0", "1"] {
            let valid = enabled.replace("Beach(0.5)", &format!("Beach({speed})"));
            let compiled = compile_ini("valid.ini", &valid).unwrap();
            assert!(compiled.rules.locomotors[0].valid_ground_policy());
        }
    }
}

#[test]
fn pathfinding_policies_and_cost_boundaries_compile_from_ini() {
    for (ini, goal) in [
        ("Adjacent", BlockedGoal::Adjacent),
        ("Fail", BlockedGoal::Fail),
    ] {
        let rules = compile_ini("policy", &format!("[Pathfinding]\nBlockedGoal={ini}\n"))
            .unwrap()
            .rules;
        assert_eq!(rules.pathfinding.blocked_goal, goal);
    }
    for (ini, goal) in [
        ("Stop", UnreachableGoal::Stop),
        ("Project", UnreachableGoal::Project),
    ] {
        let rules = compile_ini("policy", &format!("[Pathfinding]\nUnreachableGoal={ini}\n"))
            .unwrap()
            .rules;
        assert_eq!(rules.pathfinding.unreachable_goal, goal);
    }
    for (ini, mode) in [
        ("Loose", CornerMode::Loose),
        ("TerrainOnly", CornerMode::TerrainOnly),
        ("Strict", CornerMode::Strict),
    ] {
        let rules = compile_ini("policy", &format!("[Pathfinding]\nCornerMode={ini}\n"))
            .unwrap()
            .rules;
        assert_eq!(rules.pathfinding.corner_mode, mode);
    }
    for (orth, diagonal) in [
        (1, 1),
        (1, 2),
        (1000, 1414),
        (2_147_483_648, u32::MAX),
        (u32::MAX, u32::MAX),
    ] {
        let ini = format!(
            "[Pathfinding]\nOrthogonalStepCost={orth}\nDiagonalStepCost={diagonal}\nPathDelay=65535\nTargetCellCost=no\n"
        );
        let path = &compile_ini("bounds", &ini).unwrap().rules.pathfinding;
        assert_eq!(
            (path.orthogonal_step_cost, path.diagonal_step_cost),
            (orth, diagonal)
        );
        assert_eq!(path.path_delay, u16::MAX);
        assert!(!path.target_cell_cost);
    }
}

#[test]
fn pathfinding_rejects_invalid_values_and_step_relationships() {
    for field in [
        "OrthogonalStepCost=0",
        "OrthogonalStepCost=-1",
        "OrthogonalStepCost=4294967296",
        "DiagonalStepCost=0",
        "DiagonalStepCost=no",
        "EnemyOccupiedCost=0",
        "EnemyOccupiedCost=-1",
        "TargetCellCost=maybe",
        "BlockedGoal=Stop",
        "UnreachableGoal=Fail",
        "CornerMode=terrainonly",
        "PathDelay=-1",
        "PathDelay=65536",
    ] {
        let errors = compile_ini("invalid.ini", &format!("[Pathfinding]\n{field}\n")).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.source == "invalid.ini" && error.line == 2),
            "{field}: {errors:?}"
        );
    }
    for (orth, diagonal) in [(1000, 999), (1000, 2001), (1, u32::MAX)] {
        let ini =
            format!("[Pathfinding]\nOrthogonalStepCost={orth}\nDiagonalStepCost={diagonal}\n");
        let errors = compile_ini("invalid.ini", &ini).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("twice OrthogonalStepCost")),
            "{ini}: {errors:?}"
        );
    }
    for ini in [
        "[Pathfinding]\nOrthogonalStepCost=2000\n",
        "[Pathfinding]\nDiagonalStepCost=999\n",
    ] {
        assert!(compile_ini("invalid.ini", ini).is_err(), "{ini}");
    }
}
