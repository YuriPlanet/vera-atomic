// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn pack_allied_gate_opens_on_contact_before_cell_entry() {
    let mut session = movement_scene("passage");
    let host = &mut session.host;
    let mover = entity(host, "AMCV");
    let event = named(host, RuleKind::Event, "Test_OpenGate");
    assert!(
        host.rules().templates()[host.symbols().template("AMCV").unwrap().0 as usize]
            .events
            .iter()
            .any(|id| id.0 == event)
    );
    let gate = entity(host, "Test_Gate");
    assert!(host.sim().has_tag(
        ScopeTarget::Entity(gate),
        host.symbols().tag("Test_Gate").unwrap()
    ));
    assert_eq!(
        host.sim().resolve_path_passage(mover, gate, &mut 100),
        Ok(Some(engine_schema::PassageDecision::Prospective(1)))
    );
    let passage = &host.rules().pathfinding.passage_rules;
    assert_eq!(passage.len(), 2);
    assert_eq!(passage[0].occupant_tag, host.symbols().tag("Test_Gate"));
    assert_eq!(passage[0].relation, engine_schema::PassageRelation::Ally);
    assert_eq!(
        passage[0].decision,
        engine_schema::PassageDecision::Prospective(1)
    );
    assert_eq!(passage[1].mover_tag, host.symbols().tag("Combat_Crusher"));
    assert_eq!(
        passage[1].occupant_tag,
        host.symbols().tag("Combat_Crushable")
    );
    assert_eq!(passage[1].relation, engine_schema::PassageRelation::Enemy);
    assert_eq!(
        passage[1].decision,
        engine_schema::PassageDecision::Prospective(60)
    );
    let gate_cell = CellCoord { x: 85, y: 54 };
    let target = CellCoord { x: 88, y: 54 };
    let initial_money = house_counter(host, "Economy_Credits");
    let selected = [engine_render_proto::Handle(mover.to_wire())]
        .into_iter()
        .collect();
    let commands = host
        .move_commands_for_selection(
            &host.snapshot_for(PLAYER, None),
            PLAYER,
            &selected,
            target,
            true,
        )
        .unwrap();
    assert!(
        matches!(commands.as_slice(), [Command::Move { entities, .. }] if entities == &[mover])
    );
    host.step(&commands).unwrap();
    let mut previous = host.sim().position(mover).unwrap().cell_floor();
    let mut opened_from = None;
    let mut entered = false;
    let mut visited = Vec::new();
    for _ in 0..300 {
        let alive_before = host.sim().is_alive(gate);
        host.step(&[]).unwrap();
        let now = host.sim().position(mover).unwrap().cell_floor();
        if visited.last() != Some(&now) {
            visited.push(now);
        }
        if alive_before && !host.sim().is_alive(gate) {
            opened_from = Some(previous);
        }
        if now == gate_cell {
            assert!(
                !host.sim().is_alive(gate),
                "cannot occupy the gate before it opens"
            );
            entered = true;
        }
        if now == target {
            break;
        }
        previous = now;
    }
    assert_eq!(
        opened_from,
        Some(CellCoord { x: 84, y: 54 }),
        "route {visited:?}; gate alive {}",
        host.sim().is_alive(gate)
    );
    assert!(entered, "vehicle should pass through the vacated gate cell");
    assert_eq!(host.sim().position(mover).unwrap().cell_floor(), target);
    assert_eq!(house_counter(host, "Economy_Credits"), initial_money + 1);
}
