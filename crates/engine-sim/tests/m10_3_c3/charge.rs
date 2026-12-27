// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Charge cancellation, refund and authorization invalidation cases.
use engine_map::CellCoord;
use engine_sim::{Command, HouseId, ScopeTarget};

use super::support::*;

#[test]
fn fire_lock_cancels_charged_host_shot_with_refund_and_preserves_host_order() {
    let (mut sim, symbols) = scenario();
    let house = HouseId(0);
    let carrier = spawn(
        &mut sim,
        symbols.template("C3AuthCarrier").unwrap(),
        0,
        CellCoord { x: 10, y: 10 },
    );
    let switch = symbols.counter("FireSwitch").unwrap();
    let wallet = symbols.counter("C3Wallet").unwrap();
    let wallet_scope = ScopeTarget::House(house);
    let gunner_t = symbols.template("C3ChargedGunner").unwrap();
    let target_t = symbols.template("C3Target").unwrap();
    let ability = symbols.ability("C3ChargedShot").unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(carrier),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[
        Command::Spawn {
            template: target_t,
            house: HouseId(1),
            position: center(CellCoord { x: 16, y: 10 }),
        },
        Command::Spawn {
            template: target_t,
            house: HouseId(1),
            position: center(CellCoord { x: 13, y: 14 }),
        },
    ])
    .unwrap();
    let spawned: Vec<_> = sim.entities().filter(|id| !before.contains(id)).collect();
    let far = spawned
        .iter()
        .find(|&&id| sim.position(id).map(|p| p.cell_floor()) == Some(CellCoord { x: 16, y: 10 }))
        .copied()
        .unwrap();
    let near = spawned
        .iter()
        .find(|&&id| sim.position(id).map(|p| p.cell_floor()) == Some(CellCoord { x: 13, y: 14 }))
        .copied()
        .unwrap();
    let gunner = spawn(&mut sim, gunner_t, 0, CellCoord { x: 9, y: 10 });
    assert!(
        load(&mut sim, house, carrier, gunner),
        "{:?}",
        sim.ability_diagnostics()
    );
    assert_eq!(sim.counter(wallet_scope, wallet), Some(1000));
    sim.step(&[Command::Attack {
        house,
        entities: vec![carrier],
        target: far,
    }])
    .unwrap();
    assert_eq!(sim.counter(wallet_scope, wallet), Some(1000));
    assert_eq!(sim.cast_sessions(gunner).len(), 0);

    // Unlock: the forced target is farther than the nearest candidate, and its cost prepays once.
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(carrier),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    assert_eq!(sim.counter(wallet_scope, wallet), Some(970), "prepay once");
    assert_eq!(sim.cast_sessions(gunner).len(), 1, "charge started");
    assert_eq!(sim.health(far), Some((100_000, 100_000)));
    assert_eq!(sim.health(near), Some((100_000, 100_000)));

    // Relock mid-charge: authorization snapshot fails, refunds and never rotates or fires.
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(carrier),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    for _ in 0..4 {
        if sim.cast_sessions(gunner).is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
        assert!(shots(&sim).is_empty(), "locked charge never fires");
    }
    assert_eq!(
        sim.counter(wallet_scope, wallet),
        Some(1000),
        "cancelled charge refunded"
    );
    assert_eq!(sim.cast_sessions(gunner).len(), 0);
    assert_eq!(sim.health(far), Some((100_000, 100_000)));

    // The root host order survives; unlocking resumes the far target through port zero.
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(carrier),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    assert_eq!(sim.counter(wallet_scope, wallet), Some(970));
    assert_eq!(
        sim.cast_sessions(gunner).len(),
        1,
        "charge restarted on host order"
    );
    let mut fired = Vec::new();
    for (frame, shot) in collect_shots(&mut sim, 35) {
        if shot.ability == ability {
            fired.push((frame, shot));
        }
    }
    assert!(
        !fired.is_empty(),
        "host order resumes firing on the first port"
    );
    assert!(
        fired
            .iter()
            .all(|(_, shot)| shot.target == Some(far) && shot.port == Some(0)),
        "every charged shot uses the ordered target and port zero: {fired:?}"
    );
    let shots_fired = fired.len() as i64;
    assert_eq!(
        sim.health(far).unwrap().0,
        100_000 - 17 * shots_fired,
        "each shot applies the open-top multiplier once: {fired:?}"
    );
    assert_eq!(
        sim.health(near),
        Some((100_000, 100_000)),
        "nearer candidate is never fired"
    );
    assert_eq!(
        sim.counter(wallet_scope, wallet),
        Some(1000 - 30 * shots_fired),
        "only completed charges are paid"
    );
}

#[test]
fn detaching_or_losing_host_cancels_in_flight_charge_and_refunds() {
    let (mut sim, symbols) = scenario();
    let house = HouseId(0);
    let carrier_t = symbols.template("C3AuthCarrier").unwrap();
    let gunner_t = symbols.template("C3ChargedGunner").unwrap();
    let target_t = symbols.template("C3Target").unwrap();
    let ability = symbols.ability("C3ChargedShot").unwrap();
    let switch = symbols.counter("FireSwitch").unwrap();
    let wallet = symbols.counter("C3Wallet").unwrap();
    let wallet_scope = ScopeTarget::House(house);

    let carrier = spawn(&mut sim, carrier_t, 0, CellCoord { x: 10, y: 10 });
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(carrier),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    let far = spawn(&mut sim, target_t, 1, CellCoord { x: 16, y: 10 });
    let gunner = spawn(&mut sim, gunner_t, 0, CellCoord { x: 9, y: 10 });
    assert!(
        load(&mut sim, house, carrier, gunner),
        "{:?}",
        sim.ability_diagnostics()
    );
    sim.step(&[Command::Attack {
        house,
        entities: vec![carrier],
        target: far,
    }])
    .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(carrier),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    assert_eq!(sim.counter(wallet_scope, wallet), Some(970));
    assert_eq!(sim.cast_sessions(gunner).len(), 1);

    // Unload while charging: the recorded origin/port is no longer live.
    let exit = symbols.ability("Ability_ExitCarrier").unwrap();
    sim.step(&[Command::RequestAbility {
        house,
        caster: carrier.into(),
        ability: exit,
    }])
    .unwrap();
    for _ in 0..6 {
        if sim.position(gunner).is_some() && sim.cast_sessions(gunner).is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(sim.position(gunner).is_some(), "passenger left the carrier");
    assert_eq!(sim.cast_sessions(gunner).len(), 0);
    assert_eq!(
        sim.counter(wallet_scope, wallet),
        Some(1000),
        "detach refunds"
    );
    assert_eq!(sim.health(far), Some((100_000, 100_000)));
    assert!(
        collect_shots(&mut sim, 8)
            .iter()
            .all(|(_, shot)| shot.ability != ability)
    );

    // Reload and resume a fresh charge when the host order is issued again.
    assert!(
        load(&mut sim, house, carrier, gunner),
        "{:?}",
        sim.ability_diagnostics()
    );
    sim.step(&[Command::Attack {
        house,
        entities: vec![carrier],
        target: far,
    }])
    .unwrap();
    let reloaded = collect_shots(&mut sim, 35);
    assert!(
        reloaded
            .iter()
            .any(|(_, shot)| shot.ability == ability && shot.target == Some(far)),
        "reloaded gunner resumes host-port fire: {reloaded:?}"
    );
    assert!(sim.counter(wallet_scope, wallet).unwrap() < 1000);
    assert_eq!(
        sim.counter(wallet_scope, wallet).unwrap() % 30,
        10,
        "whole charges only"
    );

    // Separate run: ownership transfer mid-charge invalidates the host port authorization.
    let (mut sim, symbols) = scenario();
    let carrier = spawn(
        &mut sim,
        symbols.template("C3AuthCarrier").unwrap(),
        0,
        CellCoord { x: 10, y: 10 },
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(carrier),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    let far = spawn(
        &mut sim,
        symbols.template("C3Target").unwrap(),
        1,
        CellCoord { x: 16, y: 10 },
    );
    let gunner = spawn(
        &mut sim,
        symbols.template("C3ChargedGunner").unwrap(),
        0,
        CellCoord { x: 9, y: 10 },
    );
    assert!(
        load(&mut sim, house, carrier, gunner),
        "{:?}",
        sim.ability_diagnostics()
    );
    sim.step(&[Command::Attack {
        house,
        entities: vec![carrier],
        target: far,
    }])
    .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(carrier),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    assert_eq!(sim.cast_sessions(gunner).len(), 1);
    let captor = spawn(
        &mut sim,
        symbols.template("C3Captor").unwrap(),
        1,
        CellCoord { x: 11, y: 11 },
    );
    let take_host = symbols.ability("TakeHost").unwrap();
    assert!(request_targeted(
        &mut sim,
        HouseId(1),
        captor,
        take_host,
        carrier
    ));
    for _ in 0..6 {
        if sim.owner(carrier) == Some(HouseId(1)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.owner(carrier), Some(HouseId(1)));
    for _ in 0..4 {
        if sim.cast_sessions(gunner).is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.cast_sessions(gunner).len(),
        0,
        "owner transfer cancels charge"
    );
    assert_eq!(
        sim.counter(wallet_scope, wallet),
        Some(1000),
        "owner transfer refunds the cancelled charge"
    );
    assert_eq!(sim.health(far), Some((100_000, 100_000)));
    assert!(
        collect_shots(&mut sim, 8)
            .iter()
            .all(|(_, shot)| shot.ability != ability)
    );
}

#[test]
fn allied_passenger_inside_open_carrier_never_fires_from_host_port() {
    let (mut sim, symbols) = scenario();
    let host = spawn(
        &mut sim,
        symbols.template("C3ShelterHost").unwrap(),
        0,
        CellCoord { x: 10, y: 10 },
    );
    let target = spawn(
        &mut sim,
        symbols.template("C3Target").unwrap(),
        2,
        CellCoord { x: 14, y: 10 },
    );
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    let gunner = spawn(
        &mut sim,
        symbols.template("C3AllyGunner").unwrap(),
        1,
        CellCoord { x: 9, y: 10 },
    );
    assert!(
        load(&mut sim, HouseId(1), host, gunner),
        "{:?}",
        sim.ability_diagnostics()
    );
    sim.step(&[Command::Attack {
        house: HouseId(0),
        entities: vec![host],
        target,
    }])
    .unwrap();
    let gi_ability = symbols.ability("E1_Primary").unwrap();
    let mut fired = Vec::new();
    for (frame, shot) in collect_shots(&mut sim, 30) {
        if shot.ability == gi_ability {
            fired.push((frame, shot));
        }
    }
    assert!(
        fired.is_empty(),
        "allied passenger does not inherit the host order: {fired:?}"
    );
    assert_eq!(sim.health(target), Some((100_000, 100_000)));
}

#[test]
fn port_index_change_invalidates_captured_host_port_and_refunds() {
    let (mut sim, symbols) = scenario();
    let house = HouseId(0);
    let carrier = spawn(
        &mut sim,
        symbols.template("C3AuthCarrier").unwrap(),
        0,
        CellCoord { x: 10, y: 10 },
    );
    let filler_t = symbols.template("C3SeatFiller").unwrap();
    let placeholder = spawn(&mut sim, filler_t, 0, CellCoord { x: 8, y: 10 });
    let gunner = spawn(
        &mut sim,
        symbols.template("C3PortGunner").unwrap(),
        0,
        CellCoord { x: 9, y: 10 },
    );
    let far = spawn(
        &mut sim,
        symbols.template("C3Target").unwrap(),
        1,
        CellCoord { x: 16, y: 10 },
    );
    // Free the lower slot before loading so a later filler can be inserted
    // ahead of the gunner in the carrier's sorted child list.
    sim.step(&[Command::Despawn {
        entity: placeholder,
    }])
    .unwrap();
    assert!(
        load(&mut sim, house, carrier, gunner),
        "{:?}",
        sim.ability_diagnostics()
    );
    let ability = symbols.ability("C3PortShot").unwrap();
    let wallet = symbols.counter("C3Wallet").unwrap();
    let wallet_scope = ScopeTarget::House(house);
    sim.step(&[Command::Attack {
        house,
        entities: vec![carrier],
        target: far,
    }])
    .unwrap();
    let mut started = !sim.cast_sessions(gunner).is_empty();
    for _ in 0..4 {
        if started {
            break;
        }
        sim.step(&[]).unwrap();
        started = !sim.cast_sessions(gunner).is_empty();
    }
    assert!(started, "charged shot started before port change");
    assert_eq!(sim.counter(wallet_scope, wallet), Some(970));

    let filler = spawn(&mut sim, filler_t, 0, CellCoord { x: 9, y: 10 });
    assert!(
        load(&mut sim, house, carrier, filler),
        "{:?}",
        sim.ability_diagnostics()
    );
    for _ in 0..8 {
        if sim.cast_sessions(gunner).is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.cast_sessions(gunner).len(),
        0,
        "sorted child index change cancels the captured port charge"
    );
    assert_eq!(
        sim.counter(wallet_scope, wallet),
        Some(1000),
        "invalidated port refunds the prepayment"
    );
    assert_eq!(sim.health(far), Some((100_000, 100_000)));
    assert!(
        collect_shots(&mut sim, 10)
            .iter()
            .all(|(_, shot)| shot.ability != ability),
        "invalidated captured port never fires"
    );
}

#[test]
fn charged_passenger_retains_port_rate_and_payment_across_sling_handoffs() {
    let (mut sim, ids) = scenario();
    let house = HouseId(0);
    let launch = ids.ability("C3PortShot").unwrap();
    let wallet = ids.counter("C3Wallet").unwrap();
    let create = |sim: &mut engine_sim::Sim, name: &str, h, x| {
        spawn(sim, ids.template(name).unwrap(), h, CellCoord { x, y: 10 })
    };
    let air = create(&mut sim, "HIND", 0, 10);
    let vehicle = create(&mut sim, "BFRT", 0, 11);
    let passenger = create(&mut sim, "C3PortGunner", 0, 12);
    assert!(load(&mut sim, house, vehicle, passenger));
    let near = create(&mut sim, "C3Target", 1, 14);
    let far = create(&mut sim, "C3Target", 1, 15);
    let balance = |sim: &engine_sim::Sim| sim.counter(ScopeTarget::House(house), wallet).unwrap();
    assert_eq!(balance(&sim), 970);
    let first = sim.cast_sessions(passenger)[0].id;
    let pick = sim.context_cast(house, air, vehicle).unwrap();
    assert!(request_targeted(&mut sim, house, air, pick, vehicle));
    for _ in 0..12 {
        if sim.spatial_pose(vehicle) == sim.spatial_pose(air) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(sim.spatial_pose(vehicle).is_some());
    assert_eq!(sim.spatial_pose(vehicle), sim.spatial_pose(air));
    assert_eq!(sim.cast_sessions(passenger)[0].id, first);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(passenger),
        counter: ids.counter("FireSwitch").unwrap(),
        delta: 1,
    }])
    .unwrap();
    let elapsed = sim.charge_elapsed(passenger, launch).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.charge_elapsed(passenger, launch), Some(elapsed + 2));
    assert_eq!(balance(&sim), 970);
    // A new root order is a preference for subsequent charges, not a new
    // source, seat, payer or target for the already committed selection.
    sim.step(&[Command::Attack {
        house,
        entities: vec![air],
        target: far,
    }])
    .unwrap();
    let mut port_shots = Vec::new();
    for _ in 0..115 {
        let events = step_shots(&mut sim, &[]);
        port_shots.extend(events.into_iter().filter(|s| s.ability == launch));
        if port_shots.len() == 2 {
            break;
        }
    }
    assert_eq!(port_shots.len(), 2, "{port_shots:?}");
    for (shot, target) in port_shots.iter().zip([near, far]) {
        assert_eq!(
            (shot.source, shot.port, shot.target),
            (vehicle, Some(0), Some(target))
        );
    }
    assert_eq!(balance(&sim), 940);
    // HIND must finish landing before the detach request. A rejected
    // airborne command cannot revive on its own after touchdown.
    let exit = ids.ability("Ability_ExitSling").unwrap();
    let can_exit = |sim: &engine_sim::Sim| {
        sim.observe_ability_admission(house, air, exit, &mut 128)
            .unwrap()
    };
    assert!(!can_exit(&sim), "{:?}", sim.spatial_pose(air));
    let release = || Command::RequestAbility {
        house,
        caster: air.into(),
        ability: exit,
    };
    sim.step(&[
        Command::Stop {
            house,
            entities: vec![air],
        },
        release(),
    ])
    .unwrap();
    for _ in 0..150 {
        assert_eq!(sim.spatial_pose(vehicle), sim.spatial_pose(air));
        if can_exit(&sim) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(
        can_exit(&sim),
        "{:?} {:?}",
        sim.spatial_pose(air),
        sim.ability_diagnostics()
    );
    assert_eq!(sim.spatial_pose(air).unwrap().z.to_bits(), 0);
    sim.step(&[release()]).unwrap();
    assert_ne!(sim.spatial_pose(vehicle), sim.spatial_pose(air));
    assert_eq!(sim.container_templates(vehicle).count(), 1);
    let primary = ids.ability("BFRT_Primary").unwrap();
    assert!(
        collect_shots(&mut sim, 120)
            .iter()
            .any(|(_, s)| s.source == vehicle && s.ability == primary)
    );
}
