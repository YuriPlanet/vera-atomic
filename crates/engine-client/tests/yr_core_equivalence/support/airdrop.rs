// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn tech_flight_uses_the_captor_roster() {
    for (side, id, member, count) in [
        (0, "ParaDropSpecial", "E1", 6),
        (5, "Ability_ParaDropSoviet", "E2", 9),
        (9, "Ability_ParaDropYuri", "INIT", 6),
    ] {
        for input in inputs() {
            let (mut sim, s) = match_with_houses(input, side, 0, &[], true);
            sim.step(&[spawn(&s, HouseId(2), "CAAIRP", 10, 10)])
                .unwrap();
            let airport = sim
                .entities()
                .find(|&h| sim.template(h) == s.template("CAAIRP"))
                .unwrap();
            capture(&mut sim, &s, PLAYER, airport, 10);
            tick(&mut sim, 3600);
            assert_eq!(
                charge(&sim, &s, PLAYER, "Support_ParaDropStock"),
                1,
                "side={side} stock"
            );
            dispatch(&mut sim, &s, airport, id);
            assert_eq!(
                charge(&sim, &s, PLAYER, "Support_ParaDropStock"),
                0,
                "{:?}",
                sim.diagnostics()
            );
            let aircraft = unit(&sim, &s, "PDPLANE");
            assert_eq!(sim.container_templates(aircraft).count(), count);
            let ids: Vec<_> = sim
                .entities()
                .filter(|&h| sim.template(h) == s.template(member))
                .collect();
            assert_eq!(ids.len(), count);
            assert!(ids.iter().all(|&h| sim.spatial_pose(h).is_none()));
            observe_run(&mut sim, aircraft, count);
            assert!(
                ids.iter()
                    .all(|&h| sim.spatial_pose(h).is_some_and(|pose| pose.z.to_bits() > 0)),
                "side={side} {:?} {:?}",
                ids.iter().map(|&e| sim.spatial_pose(e)).collect::<Vec<_>>(),
                sim.diagnostics()
            );
            tick(&mut sim, 600);
            assert!(sim.owner(aircraft).is_none());
            assert!(
                ids.iter().all(|&h| sim
                    .spatial_pose(h)
                    .is_some_and(|pose| pose.z.to_bits() == 0)),
                "side={side} {:?} {:?}",
                ids.iter().map(|&e| sim.spatial_pose(e)).collect::<Vec<_>>(),
                sim.diagnostics()
            );
        }
    }
}

pub(super) fn observe_run(sim: &mut Sim, host: EntityId, count: usize) {
    sim.set_presentation_enabled(true);
    let mut left = count;
    let mut previous = None;
    for tick_index in 1..=300 {
        tick(sim, 1);
        let after = sim.container_templates(host).count();
        if after != left {
            let &[(aircraft, member)] = sim.airborne_exits() else {
                panic!("one observed release per departure")
            };
            assert_eq!(aircraft, host);
            assert!(
                sim.spatial_pose(member)
                    .is_some_and(|pose| pose.z.to_bits() > 0)
            );
            assert_eq!(after + 1, left, "one passenger each time");
            if let Some(start) = previous {
                assert_eq!(tick_index - start, 5, "remaining={after}");
            }
            previous = Some(tick_index);
            left = after;
        } else {
            assert!(sim.airborne_exits().is_empty())
        }
    }
    assert_eq!(left, 0);
}

#[test]
fn lost_plane_takes_only_unreleased_passengers_and_never_restores_spent_charge() {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let mut game = Match {
        sims: inputs.map(|p| match_with_houses(p, 5, 0, &[], true).0),
        frame: 0,
    };
    // One observer recording must not affect timing, membership, damage or hashes.
    game.sims[0].set_presentation_enabled(true);
    game.step(&[spawn(&s, PLAYER, "CAAIRP", 10, 10)]);
    let airport = unit(&game.sims[0], &s, "CAAIRP");
    game.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: s.counter("Support_ParaDropStock").unwrap(),
        delta: 1,
    }]);
    game.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: airport.into(),
        ability: s.ability("Ability_ParaDropSoviet").unwrap(),
    }]);
    game.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster: airport.into(),
        cast: game.sims[0].cast_sessions(airport)[0].id,
        attempt: 0,
        stage: 0,
        target: AbilityTarget::Cell(CellCoord { x: 28, y: 22 }),
    }]);
    let plane = unit(&game.sims[0], &s, "PDPLANE");
    for _ in 0..300 {
        game.step(&[]);
        if game.sims[0].container_templates(plane).count() == 7 {
            break;
        }
    }
    assert_eq!(game.sims[0].container_templates(plane).count(), 7);
    let released = find(&game.sims[0], &s, "E2")
        .into_iter()
        .filter(|&id| game.sims[0].spatial_pose(id).is_some())
        .collect::<Vec<_>>();
    assert_eq!(released.len(), 2);
    game.step(&[Command::Despawn { entity: plane }]);
    game.until(900);
    let sim = &game.sims[0];
    assert_eq!(find(sim, &s, "E2"), released);
    assert!(
        released
            .iter()
            .all(|&id| sim.spatial_pose(id).unwrap().z.to_bits() == 0)
    );
    assert_eq!(charge(sim, &s, PLAYER, "Support_ParaDropStock"), 0);
}

#[test]
fn explored_water_cancels_cost_and_retains_target_selection_before_launch() {
    for input in inputs() {
        let (mut sim, s) = super::super::naval::coast_input(0, input);
        sim.step(&[
            spawn(&s, PLAYER, "CAAIRP", 5, 10),
            spawn(&s, PLAYER, "HYD", 29, 20),
        ])
        .unwrap();
        let airport = unit(&sim, &s, "CAAIRP");
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Support_ParaDropStock").unwrap(),
            delta: 1,
        }])
        .unwrap();
        let sea = CellCoord { x: 29, y: 20 };
        assert_eq!(sim.fog_at(PLAYER, sea), Some(engine_sim::FogCell::Visible));
        dispatch_at(&mut sim, &s, airport, "ParaDropSpecial", sea);
        assert!(find(&sim, &s, "PDPLANE").is_empty());
        assert_eq!(charge(&sim, &s, PLAYER, "Support_ParaDropStock"), 1);
        let cast = &sim.cast_sessions(airport)[0];
        sim.step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: airport.into(),
            cast: cast.id,
            attempt: cast.attempt,
            stage: cast.stage,
            target: AbilityTarget::Cell(CellCoord { x: 7, y: 14 }),
        }])
        .unwrap();
        assert_eq!(
            find(&sim, &s, "PDPLANE").len(),
            1,
            "{:?}",
            sim.diagnostics()
        );
        assert_eq!(charge(&sim, &s, PLAYER, "Support_ParaDropStock"), 0);
    }
}
