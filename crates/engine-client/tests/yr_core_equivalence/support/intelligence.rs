// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[path = "training.rs"]
mod training;

fn infiltrator_camp(sim: &mut Sim, s: &Symbols) -> EntityId {
    sim.step(&[
        spawn(s, AGENT, "AMCV", 38, 26),
        spawn(s, AGENT, "GAPILE", 2, 2),
        Command::AddCounter {
            target: ScopeTarget::House(AGENT),
            counter: s.counter("Economy_Credits").unwrap(),
            delta: 8000,
        },
        Command::AddCounter {
            target: ScopeTarget::House(AGENT),
            counter: s.counter("Power_Supply").unwrap(),
            delta: 600,
        },
    ])
    .unwrap();
    let own = |name: &str| {
        sim.entities()
            .find(|&e| sim.template(e) == s.template(name) && sim.owner(e) == Some(AGENT))
            .unwrap()
    };
    let yard = own("AMCV");
    let barracks = own("GAPILE");
    sim.step(&[issue(s, yard, "AMCV_Deploy")]).unwrap();
    sim.step(&[issue(s, barracks, "Ability_PlaceBuilding")])
        .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        house: AGENT,
        caster: barracks.into(),
        cast: sim.cast_sessions(barracks)[0].id,
        attempt: 0,
        stage: 0,
        target: AbilityTarget::Cell(CellCoord { x: 42, y: 26 }),
    }])
    .unwrap();
    assert_eq!(sim.is_blueprint_pending(barracks), Some(false));
    barracks
}

fn issue(s: &Symbols, caster: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house: AGENT,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    }
}

#[test]
fn infiltration_authorizes_real_barracks_orders_and_respects_trainable_products() {
    let paths = inputs();
    let xp = paths[0].symbols.counter("Rank_Experience").unwrap();
    for input in paths {
        let (mut sim, s) = setup(input);
        let camp = infiltrator_camp(&mut sim, &s);
        let money = |sim: &Sim| {
            sim.counter(
                ScopeTarget::House(AGENT),
                s.counter("Economy_Credits").unwrap(),
            )
            .unwrap()
        };
        let target = site(&mut sim, &s, "NAHAND", 15, 10);
        infiltrate(&mut sim, &s, target, 19, 10);
        for (lab, product, price) in [
            ("GATECH", "CCOMAND", 2000),
            ("NATECH", "CIVAN", 1750),
            ("YATECH", "PTROOP", 1000),
        ] {
            let train = || issue(&s, camp, &format!("{product}_Train"));
            let before = money(&sim);
            sim.step(&[train()]).unwrap();
            assert!(sim.production_queue(camp).is_empty());
            assert_eq!(money(&sim), before);
            let x = 15;
            let t = site(&mut sim, &s, lab, x, 15);
            infiltrate(&mut sim, &s, t, x, 19);
            request(&mut sim, &s, t, "Structure_Sell");
            assert_eq!(sim.owner(t), None);
            sim.step(&[train()]).unwrap();
            assert!(
                !sim.production_queue(camp).is_empty(),
                "{product}: {:?}",
                sim.diagnostics()
            );
            tick(&mut sim, 1300);
            let sold = sim
                .entities()
                .find(|&e| sim.owner(e) == Some(AGENT) && sim.template(e) == s.template(product))
                .unwrap();
            assert_eq!(money(&sim), before - price);
            if product == "CIVAN" {
                // Trainable=no. Stolen training must not override the product.
                assert!(!sim.has_tag(ScopeTarget::Entity(sold), s.tag("Rank_Veteran").unwrap()));
                continue;
            }
            assert_eq!(
                sim.counter(ScopeTarget::Entity(sold), xp).unwrap(),
                3 * price,
                "{product}"
            );
            assert!(sim.has_tag(ScopeTarget::Entity(sold), s.tag("Rank_Veteran").unwrap()));
        }
    }
}

const AGENT: HouseId = HouseId(1);

fn infiltrate(sim: &mut Sim, s: &Symbols, target: EntityId, x: i32, y: i32) {
    let previous = unit_charge(sim, s, target, "Specialist_Intrusions");
    sim.step(&[spawn(s, AGENT, "SPY", x, y)]).unwrap();
    let agent = sim
        .entities()
        .find(|&e| sim.owner(e) == Some(AGENT) && sim.template(e) == s.template("SPY"))
        .unwrap();
    sim.step(&[Command::RequestAbility {
        house: AGENT,
        caster: agent.into(),
        ability: s.ability("Ability_Infiltrate").unwrap(),
    }])
    .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        house: AGENT,
        caster: agent.into(),
        cast: sim.cast_sessions(agent)[0].id,
        attempt: 0,
        stage: 0,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    for _ in 0..240 {
        if sim.owner(agent).is_none() {
            break;
        }
        tick(sim, 1);
    }
    assert_eq!(sim.owner(agent), None, "{:?}", sim.diagnostics());
    assert_eq!(
        unit_charge(sim, s, target, "Specialist_Intrusions"),
        previous + 1
    );
}

fn setup(input: Compilation) -> (Sim, Symbols) {
    setup_with_fog(input, None)
}

fn setup_with_fog(input: Compilation, mode: Option<engine_schema::FogMode>) -> (Sim, Symbols) {
    let (mut sim, s) = roster_with_fog(input, 5, 10001, &[], 2, mode);
    sim.step(&[
        spawn(&s, PLAYER, "SMCV", 11, 11),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Supply").unwrap(),
            delta: 600,
        },
    ])
    .unwrap();
    let mcv = unit(&sim, &s, "SMCV");
    request(&mut sim, &s, mcv, "SMCV_Deploy");
    (sim, s)
}

fn site(sim: &mut Sim, s: &Symbols, name: &str, x: i32, y: i32) -> EntityId {
    sim.step(&[spawn(s, PLAYER, name, 2, 2)]).unwrap();
    let plan = find(sim, s, name)
        .into_iter()
        .find(|&e| sim.is_blueprint_pending(e) == Some(true))
        .unwrap();
    place(sim, s, plan, x, y);
    plan
}

#[test]
fn each_army_trains_an_engineer_and_disarms_a_live_charge_before_detonation() {
    for (side, vehicle, deploy, yard, power, camp, engineer) in [
        (
            1,
            "AMCV",
            "AMCV_Deploy",
            "GACNST",
            "GAPOWR",
            "GAPILE",
            "ENGINEER",
        ),
        (
            5,
            "SMCV",
            "SMCV_Deploy",
            "NACNST",
            "NAPOWR",
            "NAHAND",
            "SENGINEER",
        ),
        (
            9,
            "PCV",
            "PCV_Deploy",
            "YACNST",
            "YAPOWR",
            "YABRCK",
            "YENGINEER",
        ),
    ] {
        for input in inputs() {
            let (mut sim, s) = match_with(input, side, 5000, &[]);
            sim.step(&[spawn(&s, PLAYER, vehicle, 11, 11)]).unwrap();
            let mcv = unit(&sim, &s, vehicle);
            request(&mut sim, &s, mcv, deploy);
            let base = unit(&sim, &s, yard);
            let target = build(&mut sim, &s, base, power, 15, 10);
            let barracks = build(&mut sim, &s, base, camp, 11, 15);
            let before = funds(&sim, &s);
            let technician = order(
                &mut sim,
                &s,
                barracks,
                &format!("{engineer}_Train"),
                engineer,
            );
            assert_eq!(before - funds(&sim, &s), 500);
            tick(&mut sim, 25);
            // Damage the host first. Repair is also valid, but would consume the engineer.
            let full = sim.health(target).unwrap();
            sim.step(&[spawn(&s, AGENT, "HTNK", 19, 10)]).unwrap();
            let tank = sim
                .entities()
                .find(|&id| sim.template(id) == s.template("HTNK"))
                .unwrap();
            sim.step(&[Command::Attack {
                house: AGENT,
                entities: vec![tank],
                target,
            }])
            .unwrap();
            for _ in 0..120 {
                if sim.health(target) != Some(full) {
                    break;
                }
                tick(&mut sim, 1);
            }
            sim.step(&[Command::Despawn { entity: tank }]).unwrap();
            let health = sim.health(target).unwrap();
            assert!(health.0 < full.0);
            // Approach until the engineer can detect the charge, before selecting Defuse.
            sim.step(&[Command::Move {
                house: PLAYER,
                entities: vec![technician],
                target: CellCoord { x: 14, y: 13 },
                append: false,
            }])
            .unwrap();
            for _ in 0..300 {
                if sim.position(technician).unwrap().cell_floor() == (CellCoord { x: 14, y: 13 }) {
                    break;
                }
                tick(&mut sim, 1);
            }
            let start = sim.position(technician);
            assert_eq!(start.unwrap().cell_floor(), CellCoord { x: 14, y: 13 });
            sim.step(&[spawn(&s, AGENT, "IVAN", 19, 10)]).unwrap();
            let bomber = sim
                .entities()
                .find(|&id| sim.template(id) == s.template("IVAN"))
                .unwrap();
            let bomb = s.tag("Match_IvanBomb").unwrap();
            let armed = |sim: &Sim| sim.has_tag(ScopeTarget::Entity(target), bomb);
            for (house, caster, skill, planted) in [
                (AGENT, bomber, "IVAN_Bomber", true),
                (PLAYER, technician, "Engineer_Defuse", false),
            ] {
                sim.step(&[Command::RequestAbility {
                    house,
                    caster: caster.into(),
                    ability: s.ability(skill).unwrap(),
                }])
                .unwrap();
                sim.step(&[Command::SelectAbilityTarget {
                    house,
                    caster: caster.into(),
                    cast: sim.cast_sessions(caster)[0].id,
                    stage: 0,
                    attempt: 0,
                    target: AbilityTarget::Entity(target),
                }])
                .unwrap();
                for _ in 0..449 {
                    if armed(&sim) == planted {
                        break;
                    }
                    tick(&mut sim, 1);
                }
                let expected = if planted {
                    "Engineer_Defuse"
                } else {
                    "Engineer_Repair"
                };
                assert_eq!(
                    sim.context_cast(PLAYER, technician, target),
                    s.ability(expected),
                    "{engineer}: technician at {:?}, target at {:?}, diagnostics {:?}",
                    sim.position(technician),
                    sim.position(target),
                    sim.diagnostics()
                );
                assert_eq!(
                    armed(&sim),
                    planted,
                    "{engineer} {skill} {:?}",
                    sim.diagnostics()
                );
            }
            assert!(sim.is_alive(technician));
            assert_ne!(start, sim.position(technician));
            tick(&mut sim, 451);
            assert_eq!(sim.health(target), Some(health));
            assert!(!armed(&sim));
        }
    }
}

#[test]
fn infiltration_resets_only_the_chosen_silo_and_respects_shutdown() {
    for input in inputs() {
        let (mut sim, s) = setup(input);
        let a = site(&mut sim, &s, "NAMISL", 15, 10);
        let b = site(&mut sim, &s, "NAMISL", 15, 15);
        let stock = |sim: &Sim, site| unit_charge(sim, &s, site, "NAMISL_Charge");
        tick(&mut sim, 9000);
        assert_eq!((stock(&sim, a), stock(&sim, b)), (2, 2));
        request(&mut sim, &s, a, "Structure_TogglePower");
        infiltrate(&mut sim, &s, a, 19, 10);
        assert!(!sim.has_tag(
            ScopeTarget::Entity(a),
            s.tag("Superweapon_NAMISLReady").unwrap()
        ));
        assert_eq!((stock(&sim, a), stock(&sim, b)), (1, 2));
        tick(&mut sim, 100);
        request(&mut sim, &s, a, "Structure_TogglePower");
        tick(&mut sim, 8999);
        assert_eq!((stock(&sim, a), stock(&sim, b)), (1, 2));
        tick(&mut sim, 1);
        assert_eq!(stock(&sim, a), 2);
    }
}

#[test]
fn infiltration_separates_lab_grid_and_fractional_theft() {
    for input in inputs() {
        let (mut sim, s) = setup(input);
        let lab = site(&mut sim, &s, "NATECH", 15, 10);
        let station = site(&mut sim, &s, "NAPOWR", 15, 15);
        let refinery = site(&mut sim, &s, "NAREFN", 10, 15);
        tick(&mut sim, 4500);
        infiltrate(&mut sim, &s, lab, 19, 10);
        assert!(sim.has_tag(
            ScopeTarget::House(AGENT),
            s.tag("Specialist_SovietSecrets").unwrap()
        ));
        assert!(!sim.has_tag(
            ScopeTarget::House(PLAYER),
            s.tag("Specialist_SovietSecrets").unwrap()
        ));
        assert_eq!(unit_charge(&sim, &s, lab, "Superweapon_BarrierStock"), 2);
        assert_eq!(charge(&sim, &s, PLAYER, "Match_GridOutage"), 0);
        infiltrate(&mut sim, &s, station, 19, 15);
        assert_eq!(charge(&sim, &s, PLAYER, "Match_GridOutage"), 1);
        tick(&mut sim, 999);
        assert_eq!(charge(&sim, &s, PLAYER, "Match_GridOutage"), 1);
        tick(&mut sim, 1);
        assert_eq!(charge(&sim, &s, PLAYER, "Match_GridOutage"), 0);
        let cash = |sim: &Sim| (funds(sim, &s), charge(sim, &s, AGENT, "Economy_Credits"));
        let (before, other) = cash(&sim);
        infiltrate(&mut sim, &s, refinery, 9, 15);
        assert_eq!(cash(&sim), (before - before / 2, other + before / 2));
    }
}

#[test]
fn deployed_mining_facility_can_be_infiltrated_independently_of_repair_access() {
    for input in inputs() {
        let (mut sim, s) = setup(input);
        let hub = site(&mut sim, &s, "YAREFN", 15, 10);
        let before = funds(&sim, &s);
        infiltrate(&mut sim, &s, hub, 17, 10);
        assert_eq!(funds(&sim, &s), before - before / 2);
    }
}

#[test]
fn commando_approaches_a_building_and_demolishes_without_a_charge() {
    assert!(shift_to_site("CCOMAND", "Ability_DemolishSite", 22, false) > 16);
}

#[test]
fn teleport_recovery_defers_an_ivan_charge_and_stop_cancels_both_approaches() {
    assert_eq!(shift_to_site("CIVAN", "IVAN_Bomber", 19, false), 16);
    for (name, ability) in [
        ("CCOMAND", "Ability_DemolishSite"),
        ("CIVAN", "IVAN_Bomber"),
    ] {
        shift_to_site(name, ability, 22, true);
    }
}

fn shift_to_site(name: &str, ability: &str, x: i32, cancel: bool) -> u64 {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let sims = paths.map(|input| {
        let (mut sim, s) = setup(input);
        site(&mut sim, &s, "NAPOWR", 15, 10);
        sim
    });
    let mut game = Match {
        frame: sims[0].frame() as usize,
        sims,
    };
    let building = unit(&game.sims[0], &s, "NAPOWR");
    let full = game.sims[0].health(building);
    game.step(&[spawn(&s, AGENT, name, x, 10)]);
    let actor = game.sims[0]
        .entities()
        .find(|&e| {
            game.sims[0].owner(e) == Some(AGENT) && game.sims[0].template(e) == s.template(name)
        })
        .unwrap();
    let skill = s.ability(ability).unwrap();
    let armed = |m: &Match| {
        m.sims[0].has_tag(
            ScopeTarget::Entity(building),
            s.tag("Match_IvanBomb").unwrap(),
        )
    };
    let from = game.sims[0].position(actor).unwrap();
    game.step(&[issue(&s, actor, ability)]);
    game.step(&[Command::SelectAbilityTarget {
        house: AGENT,
        caster: actor.into(),
        cast: game.sims[0].cast_sessions(actor)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(building),
    }]);
    for _ in 0..16 {
        if game.sims[0].position(actor) != Some(from) {
            break;
        }
        game.step(&[]);
    }
    let to = game.sims[0].position(actor).unwrap();
    assert_ne!(from, to, "{name} must actually cross the approach gap");
    // Distances use the actor's actual subcell endpoints, not a requested waypoint.
    let dx = i128::from(to.x.to_bits() - from.x.to_bits());
    let dy = i128::from(to.y.to_bits() - from.y.to_bits());
    let duration = (((dx * dx + dy * dy).isqrt() >> 24) / 48).max(16) as u64;
    let due = game.sims[0].frame() + duration;
    if cancel {
        game.step(&[Command::Stop {
            house: AGENT,
            entities: vec![actor],
        }]);
    }
    while game.sims[0].frame() < due {
        assert_eq!(game.sims[0].health(building), full);
        assert!(!armed(&game));
        assert_eq!(game.sims[0].ability_cooldown_until(actor, skill), None);
        game.step(&[]);
    }
    if cancel {
        game.until(game.frame + 60);
        assert_eq!(game.sims[0].health(building), full);
        assert!(!armed(&game));
        assert_eq!(game.sims[0].ability_cooldown_until(actor, skill), None);
    } else if name == "CIVAN" {
        assert!(armed(&game));
        assert_eq!(game.sims[0].health(building), full);
        assert_eq!(
            game.sims[0].ability_cooldown_until(actor, skill),
            Some(due + 50)
        );
    } else {
        assert!(
            !game.sims[0].is_alive(building),
            "{:?}",
            game.sims[0].diagnostics()
        );
        assert_eq!(
            game.sims[0].ability_cooldown_until(actor, skill),
            Some(due + 10)
        );
    }
    assert!(game.sims[0].cast_sessions(actor).is_empty());
    assert!(game.sims[0].is_alive(actor));
    duration
}

#[test]
fn delayed_demolition_survives_planter_loss_and_does_not_follow_a_reused_slot() {
    let paths = inputs();
    let armed = paths[0].symbols.tag("Specialist_C4Armed").unwrap();
    for input in paths {
        for (name, replace) in [("GHOST", false), ("TANY", true), ("PTROOP", false)] {
            let (mut sim, s) = setup(input.clone());
            let building = site(&mut sim, &s, "NAPOWR", 15, 10);
            sim.step(&[spawn(&s, AGENT, name, 18, 10)]).unwrap();
            let agent = sim
                .entities()
                .find(|&e| sim.owner(e) == Some(AGENT) && sim.template(e) == s.template(name))
                .unwrap();
            sim.step(&[issue(&s, agent, "Ability_PlantC4")]).unwrap();
            sim.step(&[Command::SelectAbilityTarget {
                house: AGENT,
                caster: agent.into(),
                cast: sim.cast_sessions(agent)[0].id,
                stage: 0,
                attempt: 0,
                target: AbilityTarget::Entity(building),
            }])
            .unwrap();
            for _ in 0..80 {
                if sim.has_tag(ScopeTarget::Entity(building), armed) {
                    break;
                }
                tick(&mut sim, 1);
            }
            assert!(
                sim.has_tag(ScopeTarget::Entity(building), armed),
                "{name} {:?}",
                sim.diagnostics()
            );
            sim.step(&[Command::Despawn { entity: agent }]).unwrap();
            if replace {
                sim.step(&[Command::Despawn { entity: building }]).unwrap();
                let next = site(&mut sim, &s, "NAPOWR", 15, 10);
                assert_ne!(next, building);
                tick(&mut sim, 40);
                assert!(sim.is_alive(next));
                assert!(!sim.has_tag(ScopeTarget::Entity(next), armed));
            } else {
                tick(&mut sim, 25);
                assert!(sim.is_alive(building));
                tick(&mut sim, 1);
                assert!(!sim.is_alive(building));
            }
        }
    }
}

#[test]
fn radar_infiltration_only_clears_unobserved_memory_after_satellite_power_loss() {
    use engine_sim::FogCell;
    for input in inputs() {
        let (mut sim, s) = setup_with_fog(input, Some(engine_schema::FogMode::ShroudAndFog));
        let radar = site(&mut sim, &s, "NARADR", 15, 10);
        let sat = site(&mut sim, &s, "GASPYSAT", 15, 15);
        let far = CellCoord { x: 40, y: 36 };
        let base = CellCoord { x: 11, y: 11 };
        tick(&mut sim, 30);
        assert_eq!(sim.fog_cell_with_mask(1, far), FogCell::Visible);
        infiltrate(&mut sim, &s, radar, 19, 10);
        assert_eq!(sim.fog_cell_with_mask(1, far), FogCell::Visible);
        request(&mut sim, &s, sat, "Structure_TogglePower");
        tick(&mut sim, 30);
        assert_eq!(sim.fog_cell_with_mask(1, far), FogCell::Fog);
        infiltrate(&mut sim, &s, radar, 19, 10);
        assert_eq!(sim.fog_cell_with_mask(1, far), FogCell::Unexplored);
        assert_eq!(sim.fog_cell_with_mask(1, base), FogCell::Visible);
        request(&mut sim, &s, sat, "Structure_TogglePower");
        tick(&mut sim, 30);
        assert_eq!(sim.fog_cell_with_mask(1, far), FogCell::Visible);
        assert_eq!(sim.fog_cell_with_mask(2, far), FogCell::Unexplored);
    }
}

#[path = "satellite.rs"]
mod satellite;

#[path = "grinder.rs"]
mod grinder;

#[test]
fn grinder_prices_follow_the_product_scale_only_at_intake() {
    for input in inputs() {
        let (mut sim, s) = setup(input);
        let processor = site(&mut sim, &s, "YAGRND", 15, 10);
        let mut plant = None;
        for (name, discounted, value) in [
            ("HTNK", false, 900),
            ("HTNK", true, 675),
            ("E1", true, 100),
            ("GGI", true, 150),
            ("CIVAN", true, 500),
            ("HTNK", false, 900),
        ] {
            sim.step(&[spawn(&s, PLAYER, name, 16, 13)]).unwrap();
            let passenger = unit(&sim, &s, name);
            match (discounted, plant) {
                (true, None) => plant = Some(site(&mut sim, &s, "NAINDP", 10, 15)),
                (false, Some(entity)) => {
                    sim.step(&[Command::Despawn { entity }]).unwrap();
                    plant = None;
                }
                _ => {}
            }
            let before = funds(&sim, &s);
            grinder::approach(&mut sim, processor, passenger);
            wait_for_entry(&mut sim, passenger);
            assert!(!sim.is_alive(passenger), "{name} {:?}", sim.diagnostics());
            assert_eq!(
                funds(&sim, &s) - before,
                value,
                "{name} discounted={discounted}"
            );
        }
    }
}

#[test]
fn unpriced_salvage_defaults_to_half_then_uses_the_live_production_factor() {
    let source = RuleSources::read(&pack().join("rules.ini")).unwrap();
    let mut layers = source.layers().collect::<Vec<_>>();
    layers.push(engine_schema::IniLayer {
        name: "salvage.ini",
        text: r#"
[Entity:SalvageProbe]
@Preset=YRGroundVehicle(Motion=Motion_Drive4Turn5),YRVehicleSlot()
Vitality.MaxHP=100
Vitality.Armor=Light
Tags=Combat_Machine
[Ability:TrainSalvageProbe]
TrainUnit.Product=SalvageProbe
TrainUnit.Queue=QueueManager_VehicleQueue
TrainUnit.Cost=800
TrainUnit.Scale=Value_UnitProductionScale
TrainUnit.Frames=100
"#,
    });
    let (mut sim, s) = setup(compile_layers(&layers).unwrap());
    let processor = site(&mut sim, &s, "YAGRND", 15, 10);
    site(&mut sim, &s, "NAINDP", 10, 15);
    sim.step(&[spawn(&s, PLAYER, "SalvageProbe", 16, 13)])
        .unwrap();
    let passenger = unit(&sim, &s, "SalvageProbe");
    let before = funds(&sim, &s);
    grinder::approach(&mut sim, processor, passenger);
    wait_for_entry(&mut sim, passenger);
    assert!(!sim.is_alive(passenger));
    assert_eq!(funds(&sim, &s) - before, 300);
}

#[path = "field_ops.rs"]
mod field_ops;
