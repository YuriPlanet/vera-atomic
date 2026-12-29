// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn m11_l3_loss_in_flight_cannot_mark_the_landing_successful() {
    let mut s = session();
    let h = &mut s.host;
    prepare_airlift(h, &read("testing/ai-airlift.ini"), true);
    let craft = spawn_at(h, "SHAD", PLAYER, map_cell(19, 9));
    for _ in 0..1100 {
        h.step(&[]).unwrap();
        if h.sim().container_templates(craft).count() == 5
            && h.sim().position(craft).unwrap().cell_floor().x > 112
        {
            break;
        }
    }
    assert_eq!(
        h.sim().container_templates(craft).count(),
        5,
        "{:?}",
        h.ai_missions()
    );
    assert!(h.sim().position(craft).unwrap().cell_floor().x > 112);
    let passengers: Vec<_> = (0..5)
        .map(|i| h.sim().seat_handle(craft, i).unwrap())
        .collect();
    h.step(&[Command::Despawn { entity: craft }]).unwrap();
    for _ in 0..96 {
        h.step(&[]).unwrap();
        assert!(
            !h.ai_missions()
                .iter()
                .any(|m| m.squad == "Landing" && m.success)
        );
    }
    assert!(!h.ai_missions().iter().any(|m| m.squad == "Landing"));
    assert!(
        passengers
            .iter()
            .all(|&id| !h.sim().is_alive(id) || h.sim().position(id).is_some())
    );
    let recording = h.finish_recording().unwrap();
    assert_eq!(
        h.verify(&recording).unwrap().last(),
        Some(&h.sim().state_hash())
    );
}

#[test]
fn m11_l3_two_carriers_wait_for_every_named_passenger_and_unload_both() {
    let mut s = session();
    let h = &mut s.host;
    let source = read("testing/ai-airlift.ini")
        .replace("Count(E1,3),Count(SHAD,1)", "Count(E1,4),Count(SHAD,2)");
    prepare_airlift(h, &source, true);
    let last = spawn_at(h, "E1", PLAYER, map_cell(17, 9));
    let transports = [
        spawn_at(h, "SHAD", PLAYER, map_cell(19, 9)),
        spawn_at(h, "SHAD", PLAYER, map_cell(19, 11)),
    ];
    let mut departed = false;
    let mut success = false;
    for _ in 0..3000 {
        h.step(&[]).unwrap();
        let Some(m) = h.ai_missions().into_iter().find(|m| m.squad == "Landing") else {
            continue;
        };
        if !departed && m.step >= 3 {
            let mut seated = Vec::new();
            for host in transports {
                let count = h.sim().container_templates(host).count();
                assert!((1..=5).contains(&count));
                for index in 0..count {
                    seated.push(h.sim().seat_handle(host, index).unwrap());
                }
            }
            seated.sort_unstable();
            seated.dedup();
            assert_eq!(seated.len(), 6);
            assert!(seated.contains(&last));
            departed = true;
        }
        if m.success {
            assert_eq!(m.members, 6);
            assert!(
                transports
                    .iter()
                    .all(|&t| h.sim().container_templates(t).next().is_none())
            );
            assert!(
                h.sim()
                    .position(last)
                    .is_some_and(|v| v.cell_floor().x > 130)
            );
            success = true;
            break;
        }
    }
    assert!(
        departed && success,
        "{departed} {:?} {:?}",
        h.ai_missions(),
        transports.map(|t| (h.sim().position(t), h.sim().container_templates(t).count()))
    );
    let replay = h.finish_recording().unwrap();
    assert_eq!(
        h.verify(&replay).unwrap().last(),
        Some(&h.sim().state_hash())
    );
}
