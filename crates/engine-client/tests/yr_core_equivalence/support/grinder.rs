// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn finish_delivery(sim: &mut Sim, entrant: EntityId) {
    for _ in 0..180 {
        if !sim.is_alive(entrant) {
            return;
        }
        tick(sim, 1);
    }
    panic!(
        "entry stalled at {:?} {:?}: {:?}",
        sim.position(entrant),
        sim.cast_sessions(entrant),
        sim.diagnostics()
    );
}

pub(super) fn approach(sim: &mut Sim, building: EntityId, entrant: EntityId) {
    let house = sim.owner(entrant).unwrap();
    let ability = sim
        .context_cast(house, entrant, building)
        .unwrap_or_else(|| {
            panic!(
                "no entry for {entrant:?} {:?} into {building:?} {:?} at frame {}: {:?}",
                sim.template(entrant),
                sim.template(building),
                sim.frame(),
                sim.diagnostics()
            )
        });
    sim.step(&[Command::RequestAbility {
        house,
        caster: entrant.into(),
        ability,
    }])
    .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        house,
        caster: entrant.into(),
        cast: sim.cast_sessions(entrant)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(building),
    }])
    .unwrap();
}

#[test]
fn grinder_does_not_pay_for_a_unit_outside_or_after_interruption() {
    for interrupt in [false, true] {
        let (mut sim, s) = setup(PLAIN.clone());
        let plant = site(&mut sim, &s, "YAGRND", 15, 10);
        sim.step(&[spawn(&s, PLAYER, "HTNK", 16, 13)]).unwrap();
        let tank = unit(&sim, &s, "HTNK");
        let before = funds(&sim, &s);
        sim.set_presentation_enabled(true);
        approach(&mut sim, plant, tank);
        assert_eq!(funds(&sim, &s), before, "paid at the curb");
        assert_eq!(sim.notices(PLAYER).count(), 0);
        assert!(sim.is_alive(tank));
        sim.step(&[if interrupt {
            Command::Stop {
                house: PLAYER,
                entities: vec![tank],
            }
        } else {
            Command::Despawn { entity: plant }
        }])
        .unwrap();
        tick(&mut sim, 30);
        assert!(sim.is_alive(tank));
        assert_eq!(funds(&sim, &s), before);
    }
}

#[test]
fn grinder_tallies_the_vehicle_and_each_passenger_exactly_once() {
    for input in inputs() {
        let (mut sim, s) = setup(input);
        let plant = site(&mut sim, &s, "YAGRND", 15, 10);
        sim.step(&[
            spawn(&s, PLAYER, "HTK", 16, 13),
            spawn(&s, PLAYER, "E1", 16, 14),
            spawn(&s, PLAYER, "GGI", 17, 14),
        ])
        .unwrap();
        let truck = unit(&sim, &s, "HTK");
        let crew = ["E1", "GGI"].map(|name| unit(&sim, &s, name));
        for rider in crew {
            super::super::super::naval::embark(&mut sim, &s, rider, truck);
        }
        assert_eq!(sim.container_slots(truck).count(), 2);
        let before = funds(&sim, &s);
        sim.set_presentation_enabled(true);
        approach(&mut sim, plant, truck);
        for _ in 0..60 {
            if !sim.is_alive(truck) {
                break;
            }
            assert_eq!(funds(&sim, &s), before);
            tick(&mut sim, 1);
        }
        assert!(!sim.is_alive(truck), "{:?}", sim.diagnostics());
        let entered = sim.notices(PLAYER).filter(|notice| {
            Some(notice.tag) == s.tag("Combat_GrinderStarted") && notice.anchor == plant
        });
        assert_eq!(entered.count(), 1);
        assert!(!sim.notices(AGENT).any(|notice| notice.anchor == plant));
        for rider in crew {
            assert!(!sim.is_alive(rider));
        }
        assert_eq!(funds(&sim, &s) - before, 500 + 100 + 150);
        tick(&mut sim, 30);
        assert_eq!(funds(&sim, &s) - before, 750);
    }
}

#[test]
fn grinder_distinguishes_local_shutdown_from_a_brownout() {
    let (mut sim, s) = setup(PLAIN.clone());
    let plant = site(&mut sim, &s, "YAGRND", 15, 10);
    sim.step(&[
        spawn(&s, PLAYER, "HTNK", 16, 13),
        spawn(&s, PLAYER, "E1", 15, 13),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Supply").unwrap(),
            delta: -600,
        },
    ])
    .unwrap();
    let tank = unit(&sim, &s, "HTNK");
    let gi = unit(&sim, &s, "E1");
    let recycle = s.ability("Recycling_Enter");
    assert!(recycle.is_some());
    assert!(charge(&sim, &s, PLAYER, "Power_Supply") < charge(&sim, &s, PLAYER, "Power_Demand"));
    assert_eq!(sim.context_cast(PLAYER, tank, plant), recycle);
    assert_eq!(sim.context_cast(PLAYER, gi, plant), recycle);
    let before = funds(&sim, &s);
    approach(&mut sim, plant, tank);
    request(&mut sim, &s, plant, "Structure_TogglePower");
    tick(&mut sim, 30);
    assert!(sim.is_alive(tank));
    assert_eq!(funds(&sim, &s), before);
    assert_eq!(sim.context_cast(PLAYER, tank, plant), None);
    assert_eq!(sim.context_cast(PLAYER, gi, plant), recycle);
    approach(&mut sim, plant, gi);
    wait_for_entry(&mut sim, gi);
    assert_eq!(funds(&sim, &s) - before, 100);
    request(&mut sim, &s, plant, "Structure_TogglePower");
    assert_eq!(sim.context_cast(PLAYER, tank, plant), recycle);
}

#[test]
fn grinder_accepts_both_sides_of_a_mind_control_link_and_cleans_it() {
    for recycle_controller in [false, true] {
        let (mut sim, s) = setup(PLAIN.clone());
        let plant = site(&mut sim, &s, "YAGRND", 15, 10);
        sim.step(&[
            spawn(&s, PLAYER, "YURI", 16, 13),
            spawn(&s, AGENT, "AMCV", 17, 13),
            spawn(&s, AGENT, "AMCV", 40, 27),
        ])
        .unwrap();
        tick(&mut sim, 14);
        let source = unit(&sim, &s, "YURI");
        let victim = unit(&sim, &s, "AMCV");
        assert_eq!(sim.owner_link_count(source), 1);
        assert!(sim.owner_bound(victim));
        let before = funds(&sim, &s);
        let member = if recycle_controller { source } else { victim };
        approach(&mut sim, plant, member);
        finish_delivery(&mut sim, member);
        if recycle_controller {
            assert_eq!(sim.owner(victim), Some(AGENT));
            assert!(!sim.owner_bound(victim));
            assert_eq!(funds(&sim, &s) - before, 400);
        } else {
            assert_eq!(sim.owner_link_count(source), 0);
            assert_eq!(funds(&sim, &s) - before, 3000);
        }
    }
}

#[test]
fn grinder_credits_the_plant_once_for_an_allied_nested_delivery() {
    for input in inputs() {
        // Room diplomacy cannot merge the last two opposing sides.
        let (mut sim, s) = match_roster(input, 5, 10001, &[], 3);
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let yard = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, yard, "SMCV_Deploy");
        let plant = site(&mut sim, &s, "YAGRND", 15, 10);
        sim.step(&[
            Command::SetAlliance {
                house: AGENT,
                alliance: 0,
            },
            spawn(&s, AGENT, "LCRF", 16, 13),
            spawn(&s, AGENT, "FV", 16, 14),
            spawn(&s, AGENT, "E1", 16, 15),
            spawn(&s, AGENT, "AMCV", 36, 25),
        ])
        .unwrap();
        let guest = |name| {
            sim.entities()
                .find(|&id| sim.owner(id) == Some(AGENT) && sim.template(id) == s.template(name))
                .unwrap()
        };
        let craft = guest("LCRF");
        let car = guest("FV");
        let crew = guest("E1");
        assert_eq!(sim.allied_houses_mask(AGENT), Some(3));
        assert!(
            sim.observe_ability(AGENT, craft, s.ability("Recycling_Enter").unwrap())
                .is_ok()
        );
        assert_eq!(sim.visible_to(AGENT, plant, &mut 50_000), Ok(true));
        assert_eq!(
            sim.context_cast(AGENT, craft, plant),
            s.ability("Recycling_Enter"),
            "empty allied delivery {:?}",
            sim.spatial_pose(craft)
        );
        assert_eq!(sim.context_cast(AGENT, crew, plant), None);
        assert_eq!(sim.context_cast(AGENT, car, plant), None);
        assert_eq!(
            sim.context_cast(AGENT, crew, car),
            s.ability("Ability_EmbarkCarrier"),
            "infantry boarding"
        );
        approach(&mut sim, car, crew);
        assert_eq!(
            sim.context_cast(AGENT, car, craft),
            s.ability("Ability_EmbarkCarrier"),
            "IFV boarding"
        );
        approach(&mut sim, craft, car);
        assert_eq!(sim.container_slots(car).count(), 1);
        assert_eq!(sim.container_slots(craft).count(), 3);
        let before = funds(&sim, &s);
        let other = charge(&sim, &s, AGENT, "Economy_Credits");
        assert_eq!(
            sim.context_cast(AGENT, craft, plant),
            s.ability("Recycling_Enter"),
            "allied processor"
        );
        approach(&mut sim, plant, craft);
        finish_delivery(&mut sim, craft);
        assert!(!sim.is_alive(car));
        assert!(!sim.is_alive(crew));
        assert_eq!(funds(&sim, &s) - before, 900 + 600 + 100);
        assert_eq!(charge(&sim, &s, AGENT, "Economy_Credits"), other);
    }
}

fn opposing_plant(sim: &mut Sim, s: &Symbols) {
    infiltrator_camp(sim, s);
    sim.step(&[spawn(s, AGENT, "NAINDP", 2, 2)]).unwrap();
    let plant = sim
        .entities()
        .find(|&id| sim.template(id) == s.template("NAINDP"))
        .unwrap();
    sim.step(&[issue(s, plant, "Ability_PlaceBuilding")])
        .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        house: AGENT,
        caster: plant.into(),
        cast: sim.cast_sessions(plant)[0].id,
        attempt: 0,
        stage: 0,
        target: AbilityTarget::Cell(CellCoord { x: 38, y: 30 }),
    }])
    .unwrap();
    assert_eq!(sim.is_blueprint_pending(plant), Some(false));
}

#[test]
fn grinder_pays_for_the_host_and_suppressed_land_parasite_once() {
    for (industrial_owner, reimbursement) in [
        (None, 1400 + 500),
        (Some(PLAYER), 1050 + 500),
        (Some(AGENT), 1400 + 375),
    ] {
        let paths = inputs();
        let s = paths[0].symbols.clone();
        let sims = paths.map(|input| {
            let (mut sim, s) = setup(input);
            site(&mut sim, &s, "YAGRND", 15, 10);
            if industrial_owner == Some(PLAYER) {
                site(&mut sim, &s, "NAINDP", 10, 15);
            } else if industrial_owner == Some(AGENT) {
                opposing_plant(&mut sim, &s);
            }
            sim
        });
        let mut m = Match { sims, frame: 0 };
        m.check();
        m.step(&[
            spawn(&s, PLAYER, "CMIN", 16, 13),
            spawn(&s, AGENT, "DRON", 16, 14),
        ]);
        let sim = &m.sims[0];
        let plant = unit(sim, &s, "YAGRND");
        let host = unit(sim, &s, "CMIN");
        let drone = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("DRON"))
            .unwrap();
        // Autonomous acquisition runs on its own schedule as the roster changes.
        while m.sims[0].spatial_pose(host) != m.sims[0].spatial_pose(drone) && m.frame < 40 {
            m.step(&[]);
        }
        assert_eq!(
            m.sims[0].spatial_pose(host),
            m.sims[0].spatial_pose(drone),
            "{industrial_owner:?}"
        );
        let before = funds(&m.sims[0], &s);
        let other = charge(&m.sims[0], &s, AGENT, "Economy_Credits");
        for sim in &mut m.sims {
            approach(sim, plant, host);
        }
        m.check();
        while m.sims[0].is_alive(host) && m.frame < 180 {
            assert_eq!(funds(&m.sims[0], &s), before);
            m.step(&[]);
        }
        // A non-naval parasite under exit suppression is removed, not ejected.
        assert!(!m.sims[0].is_alive(host));
        assert!(!m.sims[0].is_alive(drone));
        assert_eq!(funds(&m.sims[0], &s) - before, reimbursement);
        m.until(m.frame + 60);
        assert_eq!(funds(&m.sims[0], &s) - before, reimbursement);
        assert_eq!(charge(&m.sims[0], &s, AGENT, "Economy_Credits"), other);
    }
}
