// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn pack_threat_real_scene_distinguishes_routes() {
    let mut session = movement_scene("threat");
    let threat = engine_sim::threat::ThreatSnapshot::prepare(
        session.host.map().bounds().unwrap(),
        &[0, 1],
        &[1],
        [engine_sim::threat::ThreatSource {
            house: engine_sim::HouseId(1),
            cell: CellCoord { x: 88, y: 54 },
            strength: 100,
            range: 0,
        }],
    )
    .unwrap()
    .unwrap();
    let hot = |&cell: &CellCoord| threat.weighted(PLAYER, cell, 1).unwrap() > 0;
    let host = &mut session.host;
    let direct = entity(host, "MTNK");
    let avoid = entity(host, "HTNK");
    let source = entity(host, "Test_ThreatSource");
    let targets = [
        (direct, CellCoord { x: 94, y: 54 }),
        (avoid, CellCoord { x: 94, y: 55 }),
    ];
    let mut paths = [vec![], vec![]];
    for (index, (id, target)) in targets.into_iter().enumerate() {
        let selected = [engine_render_proto::Handle(id.to_wire())]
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
            matches!(commands.as_slice(), [Command::Move { entities, .. }] if entities == &[id])
        );
        host.step(&commands).unwrap();
        for _ in 0..300 {
            let at = host.sim().position(id).unwrap().cell_floor();
            if paths[index].last() != Some(&at) {
                paths[index].push(at);
            }
            if at == target {
                break;
            }
            host.step(&[]).unwrap();
        }
        assert_eq!(
            host.sim().position(id).unwrap().cell_floor(),
            target,
            "{paths:?}"
        );
    }
    println!("direct: {:?}\navoid: {:?}", paths[0], paths[1]);
    assert!(
        host.sim().is_alive(source),
        "threat source must remain fixed"
    );
    assert_eq!(
        host.sim().position(source).unwrap().cell_floor(),
        CellCoord { x: 88, y: 54 }
    );
    assert!(paths[0].iter().any(hot));
    let exposed: Vec<_> = paths[1].iter().copied().filter(hot).collect();
    assert!(
        exposed.is_empty(),
        "avoidance entered threat at {exposed:?}"
    );
}
