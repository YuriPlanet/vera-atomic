// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end AI order, recorded commands and movement through an authored map.
use super::*;
use engine_sim::Command;

const RULES: &str = include_str!("../../../../tests/fixtures/ai-threat/rules.ini");
const SCENE: &str = include_str!("../../../../tests/fixtures/ai-threat/scene.ini");
const AI: &str = include_str!("../../../../tests/fixtures/ai-threat/ai.ini");

#[derive(Debug)]
struct Trace {
    cells: Vec<(u64, CellCoord)>,
    hashes: Vec<u64>,
    moves: Vec<(u64, bool, Option<u32>, CellCoord)>,
    threat_origin: CellCoord,
}

fn run(ai: &str) -> Trace {
    let scene = SceneFile::parse("ai-threat-scene.ini", SCENE).unwrap();
    let map_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/outside-playable.map");
    let map = crate::app::scenario::load_scenario_map(&map_path, None, &scene).unwrap();
    let bounds = map.map.bounds().unwrap();
    let rules = RuleLayerFile::new("ai-threat-rules.ini".into(), RULES.into());
    let mut session = ScenarioSession::from_map_with_scene(map.map, Some(&rules), &scene).unwrap();
    let host = &mut session.host;
    let threat_type = host.symbols().template("ThreatTower").unwrap();
    let threat_def = &host.rules().templates()[threat_type.0 as usize];
    assert_eq!(
        (threat_def.threat_strength, threat_def.threat_range),
        (100, 0)
    );
    let threat = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(threat_type))
        .unwrap();
    let source = host.sim().position(threat).unwrap().cell_floor();
    let min = bounds.min();
    let threat_origin = CellCoord {
        x: min.x + (source.x - min.x).div_euclid(4) * 4,
        y: min.y + (source.y - min.y).div_euclid(4) * 4,
    };
    let unit_type = host.symbols().template("TeamUnit").unwrap();
    let unit = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(unit_type))
        .unwrap();
    let plan = AiPlan::compile("ai-threat.ini", ai, host.rules(), host.symbols(), 2).unwrap();
    host.configure_ai(Some(plan)).unwrap();
    host.start_recording().unwrap();
    let mut cells = Vec::new();
    let mut hashes = Vec::new();
    for _ in 0..100 {
        host.step(&[]).unwrap();
        cells.push((
            host.sim().frame(),
            host.sim().position(unit).unwrap().cell_floor(),
        ));
        hashes.push(host.sim().state_hash());
    }
    let mut replay = host.finish_recording().unwrap();
    let mut moves = Vec::new();
    for index in 0..replay.frame_count() {
        for command in replay.frame_commands_mut(index).unwrap() {
            let (entities, target, attack, coefficient) = match command {
                Command::Move {
                    entities, target, ..
                } => (entities, *target, false, None),
                Command::AttackMove {
                    entities, target, ..
                } => (entities, *target, true, None),
                Command::MoveWithThreatAvoidance {
                    entities,
                    target,
                    attack_move,
                    coefficient,
                    ..
                } => (entities, *target, *attack_move, Some(coefficient.get())),
                _ => continue,
            };
            if entities.contains(&unit) {
                moves.push((index as u64 + 2, attack, coefficient, target));
            }
        }
    }
    assert_eq!(
        host.verify(&replay).unwrap(),
        hashes,
        "AI replay must reproduce every frame"
    );
    Trace {
        cells,
        hashes,
        moves,
        threat_origin,
    }
}

#[test]
fn ini_team_avoid_threats_changes_actual_route_and_reaches_its_target() {
    let zero = run(AI);
    let disabled = run(&AI.replace("AvoidThreats=yes", "AvoidThreats=no").replace(
        "ThreatAvoidanceCoefficient=0",
        "ThreatAvoidanceCoefficient=4",
    ));
    let weighted = run(&AI.replace(
        "ThreatAvoidanceCoefficient=0",
        "ThreatAvoidanceCoefficient=4",
    ));
    assert_eq!(
        zero.hashes, disabled.hashes,
        "zero team coefficient must be a no-op"
    );
    assert!(
        zero.moves
            .iter()
            .any(|(_, attack, coefficient, _)| !attack && coefficient.is_none())
    );
    assert!(
        weighted
            .moves
            .iter()
            .any(|(_, attack, coefficient, _)| !attack && *coefficient == Some(4))
    );
    let destination = |trace: &Trace| {
        trace
            .moves
            .iter()
            .find(|(_, attack, _, _)| *attack)
            .copied()
            .expect("AI must issue attack-move")
    };
    let plain = destination(&zero);
    let avoided = destination(&weighted);
    assert_eq!(plain.2, None);
    assert_eq!(avoided.2, Some(4));
    assert_eq!(
        plain.3, avoided.3,
        "both plans must choose the same destination"
    );
    let entered = |trace: &Trace, command: (u64, bool, Option<u32>, CellCoord)| {
        let arrival = trace
            .cells
            .iter()
            .position(|(frame, cell)| *frame >= command.0 && *cell == command.3)
            .expect("AI unit must reach its attack-move destination");
        let crossed = trace.cells[..=arrival]
            .iter()
            .filter(|(frame, _)| *frame >= command.0)
            .any(|(_, cell)| {
                (trace.threat_origin.x..trace.threat_origin.x + 4).contains(&cell.x)
                    && (trace.threat_origin.y..trace.threat_origin.y + 4).contains(&cell.y)
            });
        (crossed, trace.cells[arrival].0)
    };
    println!(
        "threat region origin={:?} command frames=({},{})",
        zero.threat_origin, plain.0, avoided.0
    );
    let (plain_crossed, plain_arrival) = entered(&zero, plain);
    let (weighted_crossed, weighted_arrival) = entered(&weighted, avoided);
    println!(
        "plain destination={:?} arrival={plain_arrival} path={:?}",
        plain.3,
        &zero.cells[..20]
    );
    println!(
        "avoid destination={:?} arrival={weighted_arrival} path={:?}",
        avoided.3,
        &weighted.cells[..20]
    );
    assert!(
        plain_crossed,
        "zero coefficient should enter the threat block"
    );
    assert!(
        !weighted_crossed,
        "enabled coefficient should avoid the threat block"
    );
}
