// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Reference observations use public fixture APIs and are not gamemd recordings.
//! Sampled frame-end cell sequences are not complete A* search paths.
#[path = "pathfinding_parity/fixture.rs"]
pub(super) mod fixture;
#[path = "pathfinding_parity/run.rs"]
mod run;
#[path = "pathfinding_parity/workers.rs"]
mod workers;
#[path = "pathfinding_parity/zone.rs"]
mod zone;

use engine_map::CellCoord;
use fixture::Fixture;
use run::{Run, execute};

const RULES: &str = include_str!("../fixtures/pathfinding_parity/rules.ini");
const CASES: &[(&str, &str)] = &[
    (
        "open-diagonal",
        include_str!("../fixtures/pathfinding_parity/open-diagonal.ini"),
    ),
    (
        "l-obstacle",
        include_str!("../fixtures/pathfinding_parity/l-obstacle.ini"),
    ),
    (
        "one-cell-gate",
        include_str!("../fixtures/pathfinding_parity/one-cell-gate.ini"),
    ),
    (
        "two-lane-traffic",
        include_str!("../fixtures/pathfinding_parity/two-lane-traffic.ini"),
    ),
    (
        "idle-ally",
        include_str!("../fixtures/pathfinding_parity/idle-ally.ini"),
    ),
    (
        "enemy-crush",
        include_str!("../fixtures/pathfinding_parity/enemy-crush.ini"),
    ),
    (
        "ally-no-crush",
        include_str!("../fixtures/pathfinding_parity/ally-no-crush.ini"),
    ),
    (
        "slope-up",
        include_str!("../fixtures/pathfinding_parity/slope-up.ini"),
    ),
    (
        "slope-down",
        include_str!("../fixtures/pathfinding_parity/slope-down.ini"),
    ),
    (
        "yellow-health",
        include_str!("../fixtures/pathfinding_parity/yellow-health.ini"),
    ),
    (
        "amphibious",
        include_str!("../fixtures/pathfinding_parity/amphibious.ini"),
    ),
    (
        "building-seal",
        include_str!("../fixtures/pathfinding_parity/building-seal.ini"),
    ),
    (
        "wall-seal",
        include_str!("../fixtures/pathfinding_parity/wall-seal.ini"),
    ),
    (
        "island-projection",
        include_str!("../fixtures/pathfinding_parity/island-projection.ini"),
    ),
    (
        "infantry-five",
        include_str!("../fixtures/pathfinding_parity/infantry-five.ini"),
    ),
    (
        "corridor-diversion",
        include_str!("../fixtures/pathfinding_parity/corridor-diversion.ini"),
    ),
];

fn fixture(name: &str) -> Fixture {
    let text = CASES.iter().find(|(case, _)| *case == name).unwrap().1;
    let fixture = Fixture::parse(text);
    assert_eq!(fixture.name, name);
    fixture
}

fn run(case: &Fixture) -> Run {
    if matches!(case.name.as_str(), "enemy-crush" | "ally-no-crush") {
        let rules = RULES.replace(
            "[Pathfinding]",
            "[Pathfinding]\nPassageRules=Rule(Tank,Crushable,Enemy,Any,Prospective(8))",
        );
        run_with_rules(case, &rules)
    } else {
        run_with_rules(case, RULES)
    }
}

fn run_with_rules(case: &Fixture, rules: &str) -> Run {
    let actual = execute(case, rules);
    report(case, &actual);
    assert!(
        actual.rejections.is_empty(),
        "{}: rejected orders: {:?}",
        case.name,
        actual.rejections
    );
    assert_eq!(
        actual.accepted,
        case.moves.len(),
        "{}: admitted orders",
        case.name
    );
    actual
}

fn report(case: &Fixture, actual: &Run) {
    for (index, (actor, result)) in case.actors.iter().zip(&actual.actors).enumerate() {
        let reference = &actor.reference;
        println!(
            "parity\t{}\t{}\t{:?}\t{}\t{}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{:?}",
            case.name,
            index,
            reference.end_cell,
            reference.last_health,
            reference.last_alive,
            reference.first_target,
            reference.missing_after,
            result.cells.last(),
            result.house,
            result.health,
            result.first_target,
            result.retired,
            reference.transitions,
            reference.turns,
            reference.batch_steps_all,
            actual.search_pops,
            actual.searches_by_urgency,
            actual.path_cost_checks,
            actual.zone_rejects,
            result.distance_q32,
        );
        println!(
            "sampled_trajectory\t{}\t{}\t{:?}\t{:?}",
            case.name, index, reference.cells, result.cells
        );
        let trajectory_relation = if reference.cells == result.cells {
            "same_frame_sampled_cells"
        } else {
            "different_frame_sampled_cells_unattributed"
        };
        println!(
            "trajectory_observation\t{}\t{}\t{}",
            case.name, index, trajectory_relation
        );
        assert!(
            reference.last_alive,
            "reference last-observed alive, not final survival"
        );
        assert!(reference.last_health > 0);
        assert_eq!(reference.cells.last(), Some(&reference.end_cell));
    }
    for diagnostic in &actual.diagnostics {
        println!("movement_diagnostic\t{}\t{:?}", case.name, diagnostic);
    }
    for (frame, counts) in actual.urgency_by_frame.iter().enumerate() {
        if counts.iter().any(|&count| count > 0) {
            println!(
                "urgency_work\t{}\t{}\t{}\t{}\t{}",
                case.name, frame, counts[0], counts[1], counts[2]
            );
        }
    }
}

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

#[test]
fn source_observations_are_compact_and_have_consistent_trajectories() {
    assert_eq!(CASES.len(), 16);
    for (name, _) in CASES {
        let case = fixture(name);
        assert_eq!(case.frames, 1200);
        for actor in &case.actors {
            assert_eq!(actor.reference.cells.first(), Some(&actor.cell), "{name}");
            assert_eq!(
                actor.reference.cells.len() - 1,
                actor.reference.transitions,
                "{name}"
            );
        }
        if let Some(reference) = &case.static_astar {
            assert_eq!(reference.cells.first(), Some(&case.actors[0].cell));
            assert_eq!(reference.cells.last(), Some(&case.moves[0].target));
            assert_eq!(reference.cells.len() - 1, reference.steps);
            assert!(reference.turns <= reference.steps);
        }
    }
}

#[test]
fn report_all_cases_including_later_stages_without_asserting_support() {
    println!(
        "parity_fields\tcase\tactor\treference_last_cell\treference_last_health\treference_last_alive\treference_first_target\treference_missing_after\tatomic_last_cell\tatomic_owner\tatomic_health\tatomic_first_target\tatomic_retired\treference_sampled_transitions\treference_sampled_turns\treference_batch_steps_all\tatomic_search_pops_all\tatomic_searches_by_urgency_all\tatomic_path_cost_checks_all\tatomic_zone_rejects_all\tatomic_sampled_distance_q32"
    );
    for (name, _) in CASES {
        let case = fixture(name);
        report(&case, &execute(&case, RULES));
    }
}

#[test]
fn open_ground_obstacle_and_single_gate_reach_the_reference_targets() {
    for name in ["open-diagonal", "l-obstacle", "one-cell-gate"] {
        let case = fixture(name);
        let result = run(&case);
        let actor = &result.actors[0];
        assert!(case.actors[0].reference.first_target.is_some());
        assert!(actor.first_target.is_some(), "{name}: target not reached");
        assert_eq!(
            actor.cells.last(),
            Some(&case.actors[0].reference.end_cell),
            "{name}"
        );
        assert_eq!(actor.house, Some(case.actors[0].house));
        for &(_, obstacle) in &case.obstacles {
            assert!(
                !actor.cells.contains(&obstacle),
                "{name}: traversed live building"
            );
        }
        if name == "one-cell-gate" {
            assert!(
                actor.cells.contains(&cell(12, 12)),
                "the only opening was not used"
            );
        }
        if name == "l-obstacle" {
            let reference_crossing = case.actors[0]
                .reference
                .cells
                .iter()
                .find(|cell| cell.x >= 12)
                .unwrap();
            let actual_crossing = actor.cells.iter().find(|cell| cell.x >= 12).unwrap();
            assert!(
                reference_crossing.y > 15 && actual_crossing.y > 15,
                "{name}: traversed the wrong side of the L obstacle"
            );
        }
    }
}

#[test]
fn idle_ally_remains_in_place_while_the_unit_routes_around_it() {
    let case = fixture("idle-ally");
    let result = run(&case);
    assert!(result.actors[0].first_target.is_some());
    assert_eq!(result.actors[1].cells.last(), Some(&case.actors[1].cell));
    assert_eq!(result.actors[1].house, Some(case.actors[1].house));
    assert!(case.actors[0].reference.cells.contains(&cell(12, 11)));
    assert!(
        result.actors[0].cells.contains(&cell(12, 11))
            || result.actors[0].cells.contains(&cell(12, 13))
    );
}

#[test]
fn traffic_uses_both_preassigned_openings() {
    let case = fixture("two-lane-traffic");
    let result = run(&case);
    for (index, y) in [(0, 10), (1, 16)] {
        assert!(case.actors[index].reference.cells.contains(&cell(12, y)));
        assert!(
            result.actors[index].cells.contains(&cell(12, y)),
            "lane {y}"
        );
        assert!(result.actors[index].first_target.is_some());
    }
}

#[test]
fn enemy_contact_and_allied_blocker_are_distinguished() {
    let enemy = fixture("enemy-crush");
    let enemy_result = run(&enemy);
    assert!(enemy.actors[1].reference.missing_after.is_some());
    assert!(
        enemy_result.actors[1].retired.is_some(),
        "enemy was not retired by contact"
    );
    assert!(
        enemy_result.actors[0].cells.contains(&cell(14, 12)),
        "tank did not traverse enemy cell"
    );
    assert!(enemy_result.actors[0].first_target.is_some());

    let ally = fixture("ally-no-crush");
    let ally_result = run(&ally);
    assert!(ally.actors[1].reference.missing_after.is_none());
    assert!(
        ally_result.actors[1].retired.is_none(),
        "allied infantry was destroyed"
    );
    assert_eq!(ally.actors[1].reference.end_cell, cell(15, 12));
    // The scaled idle-ally cost now selects the outer lane before contact;
    // the friendly blocker stays in its original cell.
    assert_eq!(
        ally_result.actors[1].cells.last(),
        Some(&ally.actors[1].cell)
    );
    assert_eq!(ally_result.actors[1].health, Some((125, 125)));
    assert_eq!(ally_result.actors[1].house, Some(ally.actors[1].house));
    assert!(
        ally_result.actors[0].first_target.is_some(),
        "tank did not bypass its ally"
    );
}

#[test]
fn sustained_blockage_exercises_three_urgency_levels() {
    let case = fixture("corridor-diversion");
    // Keep this escalation scenario meaningful after costs changed units:
    // a one-step idle cost makes the rear unit attempt the congested lane.
    let rules = RULES.replace("IdleAllyCost=20", "IdleAllyCost=1");
    let result = run_with_rules(&case, &rules);
    assert_eq!(case.reference_urgency_steps, Some((45, 66)));
    let overlap = case
        .reference_overlap
        .as_ref()
        .expect("reference overlap observation");
    assert_eq!(overlap.actors, (0, 1));
    assert_eq!(overlap.cell, cell(14, 12));
    assert_eq!(overlap.frames, (104, 129));
    assert_eq!(
        overlap.world_leptons_at_start,
        [cell(3597, 3200), cell(3788, 3136)]
    );
    assert!(result.actors[1].retired.is_none());
    assert_eq!(case.actors[1].reference.end_cell, cell(15, 12));
    assert_eq!(
        result.actors[1].cells.last(),
        Some(&cell(15, 12)),
        "slow ally did not yield forward"
    );
    assert_eq!(result.actors[1].health, Some((125, 125)));
    assert!(case.actors[0].reference.cells.contains(&cell(12, 14)));
    assert!(
        result.actors[0].cells.contains(&cell(12, 14))
            || result.actors[0].cells.contains(&cell(12, 10)),
        "rear tank did not divert onto an outer lane"
    );
    assert!(
        result.actors[2].first_target.is_some(),
        "lead tank failed to use the main lane"
    );
    assert!(result.actors[2].cells.contains(&cell(18, 12)));
    for other in [1, 2] {
        for (frame, (rear, peer)) in result.actors[0]
            .positions
            .iter()
            .zip(&result.actors[other].positions)
            .enumerate()
        {
            if let (Some((rear_x, rear_y)), Some((peer_x, peer_y))) = (rear, peer) {
                assert_ne!(
                    (rear_x >> 32, rear_y >> 32),
                    (peer_x >> 32, peer_y >> 32),
                    "overlapping exclusive ground entities at frame {frame}"
                );
            }
        }
    }
    assert!(
        result.searches_by_urgency.iter().all(|count| *count > 0),
        "{}: {:?}",
        case.name,
        result.searches_by_urgency
    );
    let lead_arrival = result.actors[2].first_target.unwrap() as usize;
    let first = |level: usize, start: usize| {
        result
            .urgency_by_frame
            .iter()
            .enumerate()
            .skip(start)
            .find_map(|(frame, counts)| (counts[level] > 0).then_some(frame))
            .unwrap_or_else(|| panic!("{}: missing urgency {level} after frame {start}", case.name))
    };
    let first_zero = first(0, 0);
    // After the lead tank arrives, the rear tank is the only commanded mover.
    let first_one = first(1, lead_arrival);
    let first_two = first(2, first_one + 1);
    assert!(first_zero < first_one && first_one < first_two);
    let outer_frame = result.actors[0]
        .positions
        .iter()
        .position(|position| {
            position.is_some_and(|(x, y)| (x >> 32) == 12 && matches!(y >> 32, 10 | 14))
        })
        .expect("rear tank did not enter the outer lane");
    assert!(
        first_two < outer_frame,
        "outer-lane crossing preceded urgency 2"
    );
}

#[test]
fn yellow_health_and_amphibious_rules_produce_observable_results() {
    let yellow = fixture("yellow-health");
    let result = run(&yellow);
    let full = result.actors[0]
        .first_target
        .expect("full-health tank did not arrive");
    let damaged = result.actors[1]
        .first_target
        .expect("damaged tank did not arrive");
    assert!(damaged > full, "health status did not slow travel");
    assert_eq!(result.actors[1].health, Some((150, 300)));
    assert!(yellow.actors[1].reference.first_target > yellow.actors[0].reference.first_target);

    let water = fixture("amphibious");
    let result = run(&water);
    assert!(result.actors[0].first_target.is_some());
    assert_eq!(
        water
            .map
            .cell(*result.actors[0].cells.last().unwrap())
            .unwrap()
            .land_type,
        3
    );
}

#[test]
fn slope_factors_affect_downhill_without_mutating_ini_semantics() {
    let down = fixture("slope-down");
    let fast = run(&down);
    let default_rules = RULES.replace("DownhillSpeedFactor=1.2", "DownhillSpeedFactor=1.0");
    assert_ne!(default_rules, RULES);
    let neutral = execute(&down, &default_rules);
    assert!(fast.actors[0].first_target.is_some());
    assert!(neutral.actors[0].first_target.is_some());
    assert_ne!(
        fast.actors[0].positions, neutral.actors[0].positions,
        "downhill multiplier had no observable movement effect"
    );
    let up = fixture("slope-up");
    assert!(run(&up).actors[0].first_target.is_some());
}

#[test]
fn independently_initialized_runs_are_deterministic() {
    let case = fixture("corridor-diversion");
    let first = run(&case);
    let second = run(&case);
    assert_eq!(first.hashes, second.hashes);
}

#[test]
fn later_stage_reference_data_is_preserved_without_claiming_support() {
    for name in ["building-seal", "wall-seal"] {
        let case = fixture(name);
        assert_eq!(case.retire.len(), 1);
        assert!(case.actors[0].reference.first_target.is_none());
        assert!(case.actors[1].reference.first_target.is_some());
        let resend = case
            .resend
            .as_ref()
            .expect("same-actor reference calibration");
        assert_eq!(resend.command.frame, 310);
        assert_eq!(resend.before_gate, case.actors[0].cell);
        assert_eq!(resend.command.target, resend.final_cell);
    }
    let island = fixture("island-projection");
    assert_eq!(island.actors[0].reference.end_cell, island.actors[0].cell);
    let infantry = fixture("infantry-five");
    assert_eq!(infantry.actors.len(), 5);
    assert_eq!(
        infantry
            .actors
            .iter()
            .filter(|actor| actor.reference.end_cell == cell(17, 12))
            .count(),
        3
    );
    let click = include_str!("../fixtures/pathfinding_parity/reference-clicks.ini");
    assert!(
        engine_schema::ini_text::lines(click).any(|line| line.section() == Some("ClickUnique"))
    );
    assert!(
        engine_schema::ini_text::lines(click).any(|line| line.section() == Some("ClickIsland"))
    );
}

#[test]
fn infantry_five_slot_policy_is_separate_from_the_recorded_reference_result() {
    let case = fixture("infantry-five");
    let target = cell(17, 12);
    assert_eq!(
        case.actors
            .iter()
            .filter(|actor| actor.reference.end_cell == target)
            .count(),
        3
    );
    assert_eq!(
        case.actors
            .iter()
            .filter(|actor| actor.reference.end_cell == cell(16, 12))
            .count(),
        2
    );
    let rules = RULES.replace("[Locomotor:Foot]", "[Locomotor:Foot]\nSubCellSlots=5");
    assert_ne!(rules, RULES);
    let actual = execute(&case, &rules);
    assert!(actual.rejections.is_empty(), "{:?}", actual.rejections);
    let mut positions = Vec::new();
    for actor in &actual.actors {
        assert_eq!(actor.cells.last(), Some(&target));
        assert!(actor.first_target.is_some());
        let position = actor.positions.last().copied().flatten().unwrap();
        assert!(!positions.contains(&position));
        positions.push(position);
    }
    println!("atomic_five_slot_positions\t{:?}", positions);
}

#[test]
fn removed_gates_allow_the_same_actor_to_reissue_the_same_order() {
    for name in ["building-seal", "wall-seal"] {
        let mut case = fixture(name);
        let resend = case.resend.as_ref().unwrap();
        let command = resend.command;
        let before_gate = resend.before_gate;
        let final_cell = resend.final_cell;
        case.actors.truncate(1);
        case.moves.retain(|action| action.actor == 0);
        case.moves.push(command);
        let actual = run(&case);
        let before = actual.actors[0].positions[299].unwrap();
        assert_eq!(
            (before.0 >> 32, before.1 >> 32),
            (i64::from(before_gate.x), i64::from(before_gate.y))
        );
        assert_eq!(actual.actors[0].cells.last(), Some(&final_cell), "{name}");
        assert!(
            actual.actors[0]
                .first_target
                .is_some_and(|frame| frame >= command.frame)
        );
    }
}
