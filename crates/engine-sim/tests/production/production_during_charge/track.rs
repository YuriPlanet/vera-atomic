// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const TRACK: &str =
    "Track(1,Offset(0,0),Door(3,2,0),Drive(-256,0,3,64),Lift(4,2),Tether(256,Transfer),Scatter)";

fn track_rules() -> String {
    RULES
        .replace("SCOPE", "House")
        .replace("INITIAL", "200")
        .replace(
            "[Entity:Unit]",
            "[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.25\n[Entity:Unit]\nLocomotor=Drive",
        )
        + &format!("ProductPlacement={TRACK}\nEjectEffect=Eff_MoveTo(Child,RallyPoint)\n")
}

fn pay(s: &mut Case) -> u64 {
    s.sim.step(&[request(s)]).unwrap();
    let paid = s.sim.production_queue(s.factory)[0].due_frame.unwrap();
    while s.sim.frame() < paid {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(s.sim.releasing_product(s.factory), None);
    assert_eq!(money(s), 160);
    paid
}

#[test]
fn track_commits_one_birth_snapshots_the_rally_and_leases_the_only_outlet() {
    let mut s = setup_rules(&track_rules());
    let f = pay(&mut s);
    let rally = |target| Command::SetRallyPoint {
        house: HouseId(0),
        factories: vec![s.factory],
        target,
    };
    let old = CellCoord { x: 10, y: 5 };
    let new = CellCoord { x: 7, y: 10 };
    s.sim.step(&[rally(old)]).unwrap();
    let child = s.sim.exit_product(s.factory).unwrap();
    assert!(s.sim.production_queue_is_empty(s.factory));
    assert!(s.sim.exit_tethered(child));
    assert_eq!(s.sim.position(child), Some(pos(4, 5)));
    assert_eq!(s.sim.releasing_product(s.factory), None);
    s.sim
        .step(&[
            rally(new),
            Command::Move {
                house: HouseId(0),
                entities: vec![child],
                target: new,
                append: false,
            },
        ])
        .unwrap();
    assert_eq!(s.sim.factory_rally_point(s.factory), Some(new));
    assert_eq!(s.sim.releasing_product(s.factory), Some(s.unit_type));
    assert!(s.sim.movement_destinations(child).next().is_none());
    // First probe at F+4. Travel starts at F+6. Four samples cost
    // exactly four ticks of speed, with strict overflow on tick five.
    while s.sim.frame() < f + 9 {
        s.sim.step(&[]).unwrap();
        assert!(s.sim.exit_tethered(child));
    }
    s.sim.step(&[]).unwrap();
    assert!(!s.sim.exit_tethered(child));
    assert_eq!(s.sim.position(child), Some(pos(5, 5)));
    assert_eq!(
        s.sim.movement_destinations(child).next(),
        Some((old, false))
    );
    while s.sim.frame() < f + 14 {
        s.sim.step(&[]).unwrap();
        assert_eq!(s.sim.releasing_product(s.factory), Some(s.unit_type));
    }
    s.sim.step(&[]).unwrap();
    assert_eq!(s.sim.releasing_product(s.factory), None);
    assert_eq!(units(&s), 1);
    assert_eq!(money(&s), 160);
}

#[test]
fn a_busy_host_does_not_hold_the_next_paid_product_on_a_shared_line() {
    let mut s = setup_rules(&track_rules());
    let paid = pay(&mut s);
    s.sim
        .step(&[spawn(s.host_type, 5, 5), spawn(s.factory_type, 11, 5)])
        .unwrap();
    let other = s
        .sim
        .entities()
        .find(|&id| id != s.factory && s.sim.template(id) == Some(s.factory_type))
        .unwrap();
    let first = s.sim.exit_product(s.factory).unwrap();
    s.sim.step(&[request(&s)]).unwrap();
    while s.sim.frame() < paid + 9 {
        s.sim.step(&[]).unwrap();
    }
    let second = s.sim.exit_product(other).unwrap();
    assert_ne!(first, second);
    assert_eq!(s.sim.position(first), Some(pos(4, 5)));
    assert!(s.sim.production_queue_is_empty(other));
    assert_eq!(money(&s), 120);
    s.sim
        .step(&[Command::Despawn { entity: s.factory }])
        .unwrap();
    assert!(!s.sim.is_alive(first));
    s.sim
        .step(&[spawn(s.factory_type, 4, 5), spawn(s.unit_type, 9, 3)])
        .unwrap();
    for _ in 0..20 {
        s.sim.step(&[]).unwrap();
    }
    assert!(!s.sim.exit_tethered(second));
    assert!(
        s.sim
            .entities()
            .all(|id| !s.sim.exit_tethered(id) && s.sim.exit_product(id).is_none())
    );
    assert_eq!(units(&s), 2);
}

#[test]
fn track_scatter_uses_current_free_neighbors_only_when_requested() {
    for (scatter, at_exit, blocked, expected) in [
        (true, false, false, Some((6, 5))),
        (true, true, true, Some((5, 6))),
        (false, false, false, None),
    ] {
        let mut ini = track_rules();
        if !scatter {
            ini = ini.replace(",Scatter)", ")");
        }
        let mut s = setup_rules(&ini);
        let f = pay(&mut s);
        if at_exit {
            s.sim
                .step(&[Command::SetRallyPoint {
                    house: HouseId(0),
                    factories: vec![s.factory],
                    target: CellCoord { x: 5, y: 5 },
                }])
                .unwrap();
        } else {
            s.sim.step(&[]).unwrap();
        }
        let child = s.sim.exit_product(s.factory).unwrap();
        if blocked {
            s.sim.step(&[spawn(s.host_type, 6, 5)]).unwrap();
        }
        while s.sim.frame() < f + 10 {
            s.sim.step(&[]).unwrap();
        }
        assert_eq!(
            s.sim.movement_destinations(child).next(),
            expected.map(|(x, y)| (CellCoord { x, y }, false))
        );
    }
}

#[test]
fn loss_of_host_uses_the_authored_contact_radius_with_a_strict_boundary() {
    for (radius, survives) in [(128, true), (129, false)] {
        let mut s = setup_rules(
            &track_rules().replace("Tether(256,Transfer)", &format!("Tether({radius})")),
        );
        let f = pay(&mut s);
        while s.sim.frame() < f + 8 {
            s.sim.step(&[]).unwrap();
        }
        let child = s.sim.exit_product(s.factory).unwrap();
        assert_eq!(
            s.sim.position(child).unwrap().x.to_bits() - pos(4, 5).x.to_bits(),
            1_i64 << 31
        );
        s.sim
            .step(&[Command::Despawn { entity: s.factory }])
            .unwrap();
        assert_eq!(s.sim.is_alive(child), survives);
        assert!(!s.sim.exit_tethered(child));
        if survives {
            assert_eq!(s.sim.position(child), Some(pos(5, 5)));
        }
    }
}

#[test]
fn mapless_exit_and_invalid_path_parameters_are_checked() {
    let ini = track_rules().replace("EjectEffect=Eff_MoveTo(Child,RallyPoint)", "");
    for invalid in [
        ini.replace("3,2,0", "0,2,0"),
        ini.replace("3,2,0", "3,0,0"),
        ini.replace("3,64", "0,64"),
        ini.replace("4,2)", "4,0)"),
        ini.replace("Tether(256", "Tether(0"),
        ini.replace("Scatter)", "Scatter,Scatter)"),
        ini.replace("Offset(0,0)", "Offset(1,0)"),
        ini.replace("Locomotor=Drive", ""),
    ] {
        assert!(compile_ini("invalid.ini", &invalid).is_err());
    }
    let c = compile_ini("track.ini", &ini).unwrap();
    let err = Sim::try_new(c.rules, 1)
        .err()
        .expect("mapped production requires terrain");
    assert!(err.details.iter().any(|item| matches!(
        item.reason,
        engine_sim::RuntimeUnsupportedReason::Ability(_, "requires a map")
    )));
}
