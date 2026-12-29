// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn charge(sim: &Sim, s: &Symbols, house: HouseId, name: &str) -> i64 {
    sim.counter(ScopeTarget::House(house), s.counter(name).unwrap())
        .unwrap()
}

fn unit_charge(sim: &Sim, s: &Symbols, entity: EntityId, name: &str) -> i64 {
    sim.counter(ScopeTarget::Entity(entity), s.counter(name).unwrap())
        .unwrap()
}

fn capture(sim: &mut Sim, s: &Symbols, h: HouseId, host: EntityId, x: i32) {
    sim.step(&[spawn(s, h, "ENGINEER", x - 1, 10)]).unwrap();
    let id = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(h) && sim.template(id) == s.template("ENGINEER"))
        .unwrap();
    sim.step(&[Command::RequestAbility {
        house: h,
        caster: id.into(),
        ability: s.ability("Engineer_Capture").unwrap(),
    }])
    .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        house: h,
        caster: id.into(),
        cast: sim.cast_sessions(id)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(host),
    }])
    .unwrap();
    wait_for_entry(sim, id);
    assert_eq!(sim.owner(host), Some(h));
}

#[test]
fn tech_airport_changes_hands_and_only_last_loss_resets_charge() {
    for input in inputs() {
        let (mut sim, s) = match_with_houses(input, 9, 0, &[], true);
        let neutral = HouseId(2);
        let enemy = HouseId(1);
        sim.step(&[spawn(&s, neutral, "Terrain_NeutralMarker", 2, 2)])
            .unwrap();
        sim.step(&[
            // Otherwise consuming the last engineer defeats the acquiring
            // player and immediately returns the passive facility.
            spawn(&s, PLAYER, "PCV", 35, 30),
            spawn(&s, enemy, "AMCV", 40, 30),
            spawn(&s, neutral, "CAAIRP", 10, 10),
            spawn(&s, neutral, "CAAIRP", 20, 10),
        ])
        .unwrap();
        let airports: Vec<_> = sim
            .entities()
            .filter(|&e| sim.template(e) == s.template("CAAIRP"))
            .collect();
        let [a, b] = airports[..] else { panic!() };
        assert_eq!(sim.is_blueprint_pending(a), Some(false));
        let stock = "Support_ParaDropStock";
        capture(&mut sim, &s, PLAYER, a, 10);
        let start = sim.frame();
        capture(&mut sim, &s, PLAYER, b, 20);
        // A second facility must neither restart nor accelerate the clock.
        let elapsed = sim.frame() - start;
        assert!((4..64).contains(&elapsed));
        tick(&mut sim, 3599 - elapsed);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        tick(&mut sim, 1);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 1);
        assert_eq!(charge(&sim, &s, neutral, stock), 0);
        capture(&mut sim, &s, enemy, a, 10);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 1);
        sim.step(&[Command::Despawn { entity: b }]).unwrap();
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        assert_eq!(charge(&sim, &s, enemy, stock), 0);
        tick(&mut sim, 3599);
        assert_eq!(charge(&sim, &s, enemy, stock), 1);
    }
}

#[test]
fn air_support_only_charges_from_placed_facilities_even_without_power() {
    for (side, vehicle, deploy, base, plant, refinery, provider, stock) in [
        (
            0,
            "AMCV",
            "AMCV_Deploy",
            "GACNST",
            "GAPOWR",
            "GAREFN",
            "AMRADR",
            "Support_AmericanParaDropStock",
        ),
        (
            5,
            "SMCV",
            "SMCV_Deploy",
            "NACNST",
            "NAPOWR",
            "NAREFN",
            "NARADR",
            "Support_SpyPlaneStock",
        ),
    ] {
        let (mut sim, s) = economy(side, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, vehicle, 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, vehicle);
        request(&mut sim, &s, mcv, deploy);
        let yard = unit(&sim, &s, base);
        let power = build(&mut sim, &s, yard, plant, 15, 10);
        build(&mut sim, &s, yard, refinery, 17, 13);
        let plan = order(&mut sim, &s, yard, &format!("{provider}_Build"), provider);
        tick(&mut sim, 3601);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        sim.step(&[Command::Despawn { entity: power }]).unwrap();
        place(&mut sim, &s, plan, 13, 14);
        tick(&mut sim, 3599);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        tick(&mut sim, 1);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 1);
        dispatch(
            &mut sim,
            &s,
            plan,
            if side == 0 {
                "AmericanParaDropSpecial"
            } else {
                "SpyPlaneSpecial"
            },
        );
        let plane = unit(&sim, &s, if side == 0 { "PDPLANE" } else { "SPYP" });
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        if side == 0 {
            assert_eq!(sim.container_templates(plane).count(), 8);
            airdrop::observe_run(&mut sim, plane, 8);
            tick(&mut sim, 3299);
        } else {
            tick(&mut sim, 3599);
        }
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
        assert!(sim.owner(plane).is_none());
        tick(&mut sim, 1);
        assert_eq!(charge(&sim, &s, PLAYER, stock), 1);
        sim.step(&[Command::Despawn { entity: plan }]).unwrap();
        assert_eq!(charge(&sim, &s, PLAYER, stock), 0);
    }
}

pub(super) fn dispatch(sim: &mut Sim, s: &Symbols, caster: EntityId, ability: &str) {
    dispatch_at(sim, s, caster, ability, CellCoord { x: 28, y: 22 })
}

pub(super) fn dispatch_at(
    sim: &mut Sim,
    s: &Symbols,
    caster: EntityId,
    ability: &str,
    cell: CellCoord,
) {
    let caster = engine_sim::AbilityCaster::Entity(caster);
    sim.step(&[Command::RequestAbility {
        house: PLAYER,
        caster,
        ability: s.ability(ability).unwrap(),
    }])
    .unwrap();
    let cast = sim
        .cast_sessions(caster)
        .first()
        .unwrap_or_else(|| panic!("{ability}: {:?}", sim.diagnostics()))
        .id;
    sim.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster,
        cast,
        attempt: 0,
        stage: 0,
        target: AbilityTarget::Cell(cell),
    }])
    .unwrap();
}

#[path = "support/airdrop.rs"]
mod airdrop;

#[test]
fn installed_source_keeps_its_own_grid_charge_and_pauses_while_offline() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 5, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "SMCV_Deploy");
        sim.step(&[
            spawn(&s, PLAYER, "NAIRON", 2, 2),
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("Power_Supply").unwrap(),
                delta: 200,
            },
        ])
        .unwrap();
        let tower = unit(&sim, &s, "NAIRON");
        let stock = |sim: &Sim| unit_charge(sim, &s, tower, "NAIRON_Charge");
        let online =
            |sim: &Sim| sim.has_tag(ScopeTarget::Entity(tower), s.tag("NAIRON_Online").unwrap());
        let ready = |sim: &Sim| {
            sim.has_tag(
                ScopeTarget::Entity(tower),
                s.tag("Superweapon_NAIRONReady").unwrap(),
            )
        };
        assert_eq!(stock(&sim), 0);
        assert!(!online(&sim));
        place(&mut sim, &s, tower, 15, 10);
        assert_eq!(charge(&sim, &s, PLAYER, "Power_Demand"), 200);
        assert_eq!(stock(&sim), 1);
        assert!(online(&sim));
        tick(&mut sim, 100);
        request(&mut sim, &s, tower, "Structure_TogglePower");
        assert!(!online(&sim));
        tick(&mut sim, 500);
        assert_eq!(stock(&sim), 1);
        request(&mut sim, &s, tower, "Structure_TogglePower");
        assert!(online(&sim));
        let mut elapsed = 0;
        while stock(&sim) < 2 && elapsed < 4500 {
            tick(&mut sim, 1);
            elapsed += 1;
        }
        assert_eq!(stock(&sim), 2, "{elapsed}");
        assert_eq!(elapsed, 4399, "{elapsed}");
        assert!(ready(&sim));
        dispatch(&mut sim, &s, tower, "IronCurtainSpecial");
        assert_eq!(stock(&sim), 1, "{:?}", sim.diagnostics());
        assert!(!ready(&sim));
        // Low power pauses the same deadline without removing the online tag.
        tick(&mut sim, 1000);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Supply").unwrap(),
            delta: -200,
        }])
        .unwrap();
        tick(&mut sim, 30);
        assert_eq!(stock(&sim), 1);
        assert!(online(&sim));
        tick(&mut sim, 4500);
        assert_eq!(stock(&sim), 1);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Supply").unwrap(),
            delta: 200,
        }])
        .unwrap();
        let mut resumed = 0;
        while stock(&sim) < 2 && resumed < 3600 {
            tick(&mut sim, 1);
            resumed += 1;
        }
        assert_eq!(stock(&sim), 2, "{resumed}");
        assert!(ready(&sim));
        sim.step(&[Command::Despawn { entity: tower }]).unwrap();
        assert!(
            sim.counter(
                ScopeTarget::Entity(tower),
                s.counter("NAIRON_Charge").unwrap()
            )
            .is_none()
        );
        assert!(!online(&sim));
    }
}

#[test]
fn twin_superweapon_buildings_charge_fire_and_pause_independently() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 5, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "SMCV_Deploy");
        sim.step(&[
            spawn(&s, PLAYER, "NAMISL", 2, 2),
            spawn(&s, PLAYER, "NAMISL", 2, 3),
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("Power_Supply").unwrap(),
                delta: 400,
            },
        ])
        .unwrap();
        let silos = find(&sim, &s, "NAMISL");
        assert_eq!(silos.len(), 2);
        let (a, b) = (silos[0], silos[1]);
        place(&mut sim, &s, a, 15, 10);
        place(&mut sim, &s, b, 15, 15);
        let stock = |sim: &Sim, silo: EntityId| unit_charge(sim, &s, silo, "NAMISL_Charge");
        let ready = |sim: &Sim, silo: EntityId| {
            sim.has_tag(
                ScopeTarget::Entity(silo),
                s.tag("Superweapon_NAMISLReady").unwrap(),
            )
        };
        let online = |sim: &Sim, silo: EntityId| {
            sim.has_tag(ScopeTarget::Entity(silo), s.tag("NAMISL_Online").unwrap())
        };
        assert_eq!((stock(&sim, a), stock(&sim, b)), (1, 1));
        assert!(!ready(&sim, a) && !ready(&sim, b));
        tick(&mut sim, 100);
        request(&mut sim, &s, b, "Structure_TogglePower");
        assert!(!online(&sim, b) && online(&sim, a));
        tick(&mut sim, 1000);
        assert_eq!(stock(&sim, b), 1);
        assert_eq!(stock(&sim, a), 1);
        request(&mut sim, &s, b, "Structure_TogglePower");
        assert!(online(&sim, b));
        let mut elapsed = 0;
        while stock(&sim, a) < 2 && elapsed < 9000 {
            tick(&mut sim, 1);
            elapsed += 1;
        }
        assert_eq!(stock(&sim, a), 2, "a elapsed={elapsed}");
        assert!((7890..=7905).contains(&elapsed), "a elapsed={elapsed}");
        assert!(ready(&sim, a));
        assert_eq!(stock(&sim, b), 1);
        assert!(!ready(&sim, b));
        let mut b_elapsed = 0;
        while stock(&sim, b) < 2 && b_elapsed < 2000 {
            tick(&mut sim, 1);
            b_elapsed += 1;
        }
        assert_eq!(stock(&sim, b), 2, "b elapsed={b_elapsed}");
        assert!((1000..=1015).contains(&b_elapsed), "b elapsed={b_elapsed}");
        assert!(ready(&sim, b));
        let origin_a = sim.position(a).unwrap();
        dispatch(&mut sim, &s, a, "NukeSpecial");
        assert_eq!(stock(&sim, a), 1, "{:?}", sim.diagnostics());
        assert!(!ready(&sim, a));
        assert_eq!(stock(&sim, b), 2);
        assert!(ready(&sim, b));
        let first = unit(&sim, &s, "Superweapon_NuclearAscent");
        let first_pos = sim.position(first).unwrap();
        assert_eq!(first_pos.x.to_bits() - origin_a.x.to_bits(), 375 << 24);
        assert_eq!(first_pos.y.to_bits() - origin_a.y.to_bits(), 375 << 24);
        let origin_b = sim.position(b).unwrap();
        dispatch(&mut sim, &s, b, "NukeSpecial");
        assert_eq!(stock(&sim, b), 1, "{:?}", sim.diagnostics());
        assert!(!ready(&sim, b));
        assert_eq!(stock(&sim, a), 1);
        let second = find(&sim, &s, "Superweapon_NuclearAscent")
            .into_iter()
            .find(|&id| id != first)
            .unwrap();
        let second_pos = sim.position(second).unwrap();
        assert_eq!(second_pos.x.to_bits() - origin_b.x.to_bits(), 375 << 24);
        assert_eq!(second_pos.y.to_bits() - origin_b.y.to_bits(), 375 << 24);
    }
}

#[test]
fn sensor_reveals_only_exploration_without_power_or_strategic_permission() {
    use engine_sim::FogCell;
    for input in inputs() {
        let (mut sim, s) = roster_with_fog(
            input,
            9,
            10000,
            &[],
            2,
            Some(engine_schema::FogMode::ShroudAndFog),
        );
        sim.step(&[
            Command::AddCounter {
                target: ScopeTarget::Global,
                counter: s.counter("Technology_StrategicEnabled").unwrap(),
                delta: -1,
            },
            spawn(&s, PLAYER, "YACNST", 5, 5),
            spawn(&s, PLAYER, "NAPSIS", 2, 2),
        ])
        .unwrap();
        let sensor = unit(&sim, &s, "NAPSIS");
        tick(&mut sim, 3601);
        assert_eq!(charge(&sim, &s, PLAYER, "Support_PsychicRevealStock"), 0);
        place(&mut sim, &s, sensor, 9, 5);
        tick(&mut sim, 3600);
        assert_eq!(charge(&sim, &s, PLAYER, "Support_PsychicRevealStock"), 1);
        let point = |x| CellCoord { x, y: 22 };
        assert_eq!(sim.fog_cell_with_mask(1, point(13)), FogCell::Unexplored);
        dispatch(&mut sim, &s, sensor, "PsychicRevealSpecial");
        assert_eq!(charge(&sim, &s, PLAYER, "Support_PsychicRevealStock"), 0);
        assert_eq!(sim.fog_cell_with_mask(1, point(28)), FogCell::Fog);
        assert_eq!(sim.fog_cell_with_mask(1, point(13)), FogCell::Fog);
        assert_eq!(sim.fog_cell_with_mask(1, point(12)), FogCell::Unexplored);
        assert_eq!(sim.fog_cell_with_mask(2, point(28)), FogCell::Unexplored);
        tick(&mut sim, 1800);
        sim.step(&[spawn(&s, PLAYER, "NAPSIS_OnMap", 16, 4)])
            .unwrap();
        sim.step(&[Command::Despawn { entity: sensor }]).unwrap();
        tick(&mut sim, 1798);
        assert_eq!(charge(&sim, &s, PLAYER, "Support_PsychicRevealStock"), 1);
        let other = unit(&sim, &s, "NAPSIS_OnMap");
        sim.step(&[Command::Despawn { entity: other }]).unwrap();
        assert_eq!(charge(&sim, &s, PLAYER, "Support_PsychicRevealStock"), 0);
    }
}

#[test]
fn twin_radars_share_one_spy_plane_charge_and_cooldown() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 5, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "SMCV_Deploy");
        sim.step(&[
            spawn(&s, PLAYER, "NARADR", 2, 2),
            spawn(&s, PLAYER, "NARADR", 2, 3),
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("Power_Supply").unwrap(),
                delta: 200,
            },
        ])
        .unwrap();
        let radars = find(&sim, &s, "NARADR");
        assert_eq!(radars.len(), 2);
        let (a, b) = (radars[0], radars[1]);
        place(&mut sim, &s, a, 15, 10);
        place(&mut sim, &s, b, 15, 13);
        assert_eq!(charge(&sim, &s, PLAYER, "Support_SpyPlaneStock"), 0);
        tick(&mut sim, 3600);
        assert_eq!(charge(&sim, &s, PLAYER, "Support_SpyPlaneStock"), 1);
        dispatch(&mut sim, &s, a, "SpyPlaneSpecial");
        assert_eq!(charge(&sim, &s, PLAYER, "Support_SpyPlaneStock"), 0);
        let caster_b = engine_sim::AbilityCaster::Entity(b);
        sim.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: caster_b,
            ability: s.ability("SpyPlaneSpecial").unwrap(),
        }])
        .unwrap();
        assert!(sim.cast_sessions(caster_b).is_empty());
        tick(&mut sim, 100);
        assert_eq!(charge(&sim, &s, PLAYER, "Support_SpyPlaneStock"), 0);
        let mut elapsed = 0;
        while charge(&sim, &s, PLAYER, "Support_SpyPlaneStock") < 1 && elapsed < 3700 {
            tick(&mut sim, 1);
            elapsed += 1;
        }
        assert_eq!(
            charge(&sim, &s, PLAYER, "Support_SpyPlaneStock"),
            1,
            "{elapsed}"
        );
        assert!((3490..=3505).contains(&elapsed), "{elapsed}");
        dispatch(&mut sim, &s, b, "SpyPlaneSpecial");
        assert_eq!(charge(&sim, &s, PLAYER, "Support_SpyPlaneStock"), 0);
    }
}

#[test]
fn grid_follows_factory_prerequisites_room_switch_and_one_order_limit() {
    for (side, enabled) in [(5, true), (5, false), (10, false), (10, true)] {
        let (mut sim, s) = economy(side, 10000, &[]);
        if !enabled {
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::Global,
                counter: s.counter("Technology_StrategicEnabled").unwrap(),
                delta: -1,
            }])
            .unwrap();
        }
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "SMCV_Deploy");
        let yard = unit(&sim, &s, "NACNST");
        if side == 5 {
            request(&mut sim, &s, yard, "NAIRON_Build");
            assert!(sim.production_queue(yard).is_empty());
            sim.step(&[spawn(&s, PLAYER, "NATECH", 2, 2)]).unwrap();
            let lab = unit(&sim, &s, "NATECH");
            place(&mut sim, &s, lab, 15, 10);
        }
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Supply").unwrap(),
            delta: 500,
        }])
        .unwrap();
        let cash = funds(&sim, &s);
        if !enabled {
            request(&mut sim, &s, yard, "NAIRON_Build");
            assert!(sim.production_queue(yard).is_empty());
            assert_eq!(funds(&sim, &s), cash);
            sim.step(&[spawn(&s, PLAYER, "NAIRON", 2, 2)]).unwrap();
            let provider = unit(&sim, &s, "NAIRON");
            place(&mut sim, &s, provider, 10, 15);
            assert_eq!(unit_charge(&sim, &s, provider, "NAIRON_Charge"), 0);
            continue;
        }
        let blueprint = order(&mut sim, &s, yard, "NAIRON_Build", "NAIRON");
        assert_eq!(unit_charge(&sim, &s, blueprint, "NAIRON_Charge"), 0);
        request(&mut sim, &s, yard, "NAIRON_Build");
        assert!(sim.production_queue(yard).is_empty());
        assert_eq!(cash - funds(&sim, &s), 2500);
        place(&mut sim, &s, blueprint, 10, 15);
        request(&mut sim, &s, yard, "NAIRON_Build");
        assert!(sim.production_queue(yard).is_empty());
        assert_eq!(unit_charge(&sim, &s, blueprint, "NAIRON_Charge"), 1);
    }
}

#[path = "support/chrono_terrain.rs"]
mod chrono_terrain;

#[test]
fn chrono_preserves_offsets_and_only_moves_available_members_at_confirmation() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 0, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "AMCV");
        request(&mut sim, &s, mcv, "AMCV_Deploy");
        sim.step(&[
            spawn(&s, PLAYER, "GACSPH", 2, 2),
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("Power_Supply").unwrap(),
                delta: 200,
            },
        ])
        .unwrap();
        let device = unit(&sim, &s, "GACSPH");
        place(&mut sim, &s, device, 15, 10);
        tick(&mut sim, 6300);
        let stock = |sim: &Sim| unit_charge(sim, &s, device, "GACSPH_Charge");
        assert_eq!(stock(&sim), 2);
        let subject = engine_sim::AbilityCaster::Entity(device);
        request(&mut sim, &s, device, "Structure_TogglePower");
        assert!(!sim.has_tag(ScopeTarget::Entity(device), s.tag("GACSPH_Online").unwrap()));
        sim.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: subject,
            ability: s.ability("ChronoSphereSpecial").unwrap(),
        }])
        .unwrap();
        assert!(sim.cast_sessions(subject).is_empty());
        request(&mut sim, &s, device, "Structure_TogglePower");
        assert!(sim.has_tag(ScopeTarget::Entity(device), s.tag("GACSPH_Online").unwrap()));
        sim.set_presentation_enabled(true);
        dispatch(&mut sim, &s, device, "ChronoSphereSpecial");
        assert_eq!(stock(&sim), 2);
        assert!(sim.broadcast_activations(HouseId(1)).next().is_none());
        sim.step(&[
            spawn(&s, PLAYER, "MTNK", 28, 22),
            spawn(&s, PLAYER, "HTNK", 29, 22),
            spawn(&s, PLAYER, "E2", 27, 23),
            spawn(&s, PLAYER, "CLEG", 27, 21),
            spawn(&s, PLAYER, "CCOMAND", 28, 21),
            spawn(&s, PLAYER, "CIVAN", 29, 21),
            spawn(&s, PLAYER, "FV", 23, 22),
        ])
        .unwrap();
        let caster = subject;
        let cast = sim.cast_sessions(caster)[0].id;
        let choose = Command::SelectAbilityTarget {
            house: PLAYER,
            caster,
            cast,
            attempt: 0,
            stage: 1,
            target: AbilityTarget::Cell(CellCoord { x: 22, y: 22 }),
        };
        sim.step(&[choose]).unwrap();
        assert_eq!(stock(&sim), 1, "{:?}", sim.diagnostics());
        assert_eq!(
            sim.position(unit(&sim, &s, "MTNK")).unwrap().cell_floor(),
            CellCoord { x: 22, y: 22 }
        );
        assert_eq!(
            sim.position(unit(&sim, &s, "HTNK")).unwrap().cell_floor(),
            CellCoord { x: 29, y: 22 }
        );
        assert!(find(&sim, &s, "E2").is_empty());
        assert!(
            sim.broadcast_activations(HouseId(1))
                .eq([s.ability("ChronoSphereSpecial").unwrap()])
        );
        for (name, x) in [("CLEG", 21), ("CCOMAND", 22), ("CIVAN", 23)] {
            let member = unit(&sim, &s, name);
            assert_eq!(
                sim.position(member).unwrap().cell_floor(),
                CellCoord { x, y: 21 },
                "{name}"
            );
        }
    }
}

#[test]
fn mutation_is_tied_to_a_lethal_hit_then_delayed_at_the_original_cell() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 9, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "PCV");
        request(&mut sim, &s, mcv, "PCV_Deploy");
        sim.step(&[
            spawn(&s, PLAYER, "YAGNTC", 2, 2),
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("Power_Supply").unwrap(),
                delta: 200,
            },
        ])
        .unwrap();
        let device = unit(&sim, &s, "YAGNTC");
        place(&mut sim, &s, device, 15, 10);
        tick(&mut sim, 4500);
        sim.step(&[
            spawn(&s, HouseId(1), "E2", 28, 22),
            spawn(&s, PLAYER, "HTNK", 29, 22),
            spawn(&s, PLAYER, "E1", 34, 22),
        ])
        .unwrap();
        let victim = sim
            .entities()
            .find(|&e| sim.template(e) == s.template("E2"))
            .unwrap();
        assert_eq!(sim.owner(victim), Some(HouseId(1)));
        let hull = unit(&sim, &s, "HTNK");
        let far = unit(&sim, &s, "E1");
        let before = sim.health(hull);
        dispatch(&mut sim, &s, device, "GeneticConverterSpecial");
        assert_eq!(
            unit_charge(&sim, &s, device, "YAGNTC_Charge"),
            1,
            "{:?}",
            sim.diagnostics()
        );
        assert!(sim.health(victim).is_none(), "{:?}", sim.diagnostics());
        assert_eq!(sim.health(hull), before);
        assert!(sim.health(far).is_some());
        assert_eq!(
            find(&sim, &s, "Superweapon_MutationPod").len(),
            1,
            "{:?}",
            sim.diagnostics()
        );
        tick(&mut sim, 59);
        assert!(find(&sim, &s, "BRUTE").is_empty());
        tick(&mut sim, 1);
        let brute = unit(&sim, &s, "BRUTE");
        assert_ne!(brute, victim);
        assert_eq!(sim.owner(brute), Some(PLAYER));
        assert_eq!(
            sim.position(brute).unwrap().cell_floor(),
            CellCoord { x: 28, y: 22 }
        );
        assert!(find(&sim, &s, "Superweapon_MutationPod").is_empty());
    }
}

#[test]
fn laboratory_force_shield_observes_centers_relations_and_independent_house_timer() {
    for (input, lab) in inputs().into_iter().zip(["NATECH", "GATECH", "YATECH"]) {
        let (mut sim, s) = match_roster(input, 5, 10000, &[], 3);
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "SMCV_Deploy");
        sim.step(&[
            spawn(&s, PLAYER, lab, 2, 2),
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("Power_Supply").unwrap(),
                delta: 500,
            },
            Command::SetAlliance {
                house: HouseId(1),
                alliance: 0,
            },
        ])
        .unwrap();
        let source = unit(&sim, &s, lab);
        place(&mut sim, &s, source, 15, 10);
        tick(&mut sim, 4501);
        assert_eq!(
            unit_charge(&sim, &s, source, "Superweapon_BarrierStock"),
            2,
            "{lab}"
        );
        sim.step(&[
            spawn(&s, HouseId(1), "GACNST", 18, 9),
            spawn(&s, HouseId(2), "YACNST", 18, 13),
            spawn(&s, PLAYER, "MTNK", 17, 13),
        ])
        .unwrap();
        let owner_yard = |name| {
            sim.entities()
                .find(|&e| sim.template(e) == s.template(name))
                .unwrap()
        };
        let allied = owner_yard("GACNST");
        let enemy = owner_yard("YACNST");
        let tank = unit(&sim, &s, "MTNK");
        let status = s
            .iter()
            .find(|x| x.kind == RuleKind::Status && x.name == "State_ForceShield")
            .unwrap()
            .id;
        let protected = |sim: &Sim, e| sim.active_statuses(e).any(|st| st.0 == status);
        let outage = |sim: &Sim| charge(sim, &s, PLAYER, "Match_GridOutage");
        // Soviet lab is 3x3, centered at (16,11). Other labs are 3x2.
        let boundary = lab == "NATECH";
        dispatch_at(
            &mut sim,
            &s,
            source,
            "ForceShieldSpecial",
            CellCoord {
                x: if boundary { 20 } else { 19 },
                y: 11,
            },
        );
        assert_eq!(outage(&sim), 1, "{lab} {:?}", sim.diagnostics());
        assert_eq!(charge(&sim, &s, HouseId(1), "Match_GridOutage"), 0);
        assert_eq!(protected(&sim, source), !boundary, "{lab}");
        assert!(protected(&sim, allied));
        assert!(!protected(&sim, enemy));
        assert!(!protected(&sim, tank));
        tick(&mut sim, 499);
        assert!(protected(&sim, allied));
        tick(&mut sim, 1);
        assert!(!protected(&sim, allied));
        tick(&mut sim, 499);
        assert_eq!(outage(&sim), 1);
        tick(&mut sim, 1);
        assert_eq!(outage(&sim), 0);
        assert_eq!(charge(&sim, &s, PLAYER, "Power_Supply"), 500);
        tick(&mut sim, 3600);
        assert_eq!(unit_charge(&sim, &s, source, "Superweapon_BarrierStock"), 1);
        tick(&mut sim, 950);
        assert_eq!(unit_charge(&sim, &s, source, "Superweapon_BarrierStock"), 2);
    }
}

#[path = "support/clocks.rs"]
mod clocks;
#[path = "support/intelligence.rs"]
mod intelligence;
#[path = "support/strategic.rs"]
mod strategic;

#[test]
fn outpost_needs_capture_and_engages_a_real_enemy() {
    for input in inputs() {
        let (mut sim, s) = match_with_houses(input, 0, 100, &[], true);
        let neutral = HouseId(2);
        sim.step(&[spawn(&s, neutral, "Terrain_NeutralMarker", 2, 2)])
            .unwrap();
        sim.step(&[
            spawn(&s, PLAYER, "AMCV", 36, 30),
            spawn(&s, neutral, "CAOUTP", 10, 10),
            spawn(&s, HouseId(1), "AMCV", 14, 10),
        ])
        .unwrap();
        let post = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("CAOUTP"))
            .unwrap();
        let truck = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("AMCV") && sim.owner(id) == Some(HouseId(1)))
            .unwrap();
        let hp = sim.health(truck).unwrap().0;
        tick(&mut sim, 80);
        assert_eq!(sim.health(truck).unwrap().0, hp);
        capture(&mut sim, &s, PLAYER, post, 10);
        tick(&mut sim, 80);
        assert!(sim.health(truck).unwrap().0 < hp);
    }
}
