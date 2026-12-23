// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn request(s: &engine_schema::Symbols, caster: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    }
}
#[test]
fn skirmish_pack_repairs_have_a_switch_one_debit_per_pulse_and_stop_on_empty() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    let money = s.counter("Money").unwrap();
    let house = ScopeTarget::House(PLAYER);
    let yard = spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let plant = place_building(&mut sim, s, "GAPOWR", PLAYER, 15, 10);
    assert_eq!(sim.is_blueprint_pending(plant), Some(false));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(plant),
            s.counter("StandardPrice").unwrap()
        ),
        Some(800)
    );
    let hostile = spawn_template(&mut sim, s, "HTNK", HouseId(1), 19, 10);
    for _ in 0..180 {
        sim.step(&[Command::Attack {
            house: HouseId(1),
            entities: vec![hostile],
            target: plant,
        }])
        .unwrap();
        if sim.health(plant).unwrap().0 < 725 {
            break;
        }
    }
    sim.step(&[Command::Despawn { entity: hostile }]).unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    let hp = sim.health(plant).unwrap().0;
    assert!(hp < 725);
    let balance = sim.counter(house, money).unwrap();
    sim.step(&[
        Command::AddCounter {
            target: house,
            counter: money,
            delta: 100 - balance,
        },
        request(s, plant, "RepairBuilding"),
    ])
    .unwrap();
    for _ in 0..15 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(house, money), Some(99));
    assert_eq!(sim.health(plant).unwrap().0, hp + 8);
    assert_eq!(
        sim.counter(house, s.counter("PowerSupply").unwrap()),
        Some((hp + 8) * 200 / 750)
    );
    sim.step(&[request(s, plant, "RepairBuilding")]).unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(plant).unwrap().0, hp + 8);
    sim.step(&[
        Command::AddCounter {
            target: house,
            counter: money,
            delta: -99,
        },
        request(s, plant, "RepairBuilding"),
    ])
    .unwrap();
    for _ in 0..16 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(plant).unwrap().0, hp + 8);
    assert!(!sim.has_tag(ScopeTarget::Entity(plant), s.tag("Repairing").unwrap()));
    assert!(sim.is_alive(yard));
    let e = spawn_template(&mut sim, s, "ENGINEER", PLAYER, 12, 14);
    assert_eq!(
        sim.context_cast(PLAYER, e, plant),
        s.ability("EngineerRepair")
    );
    sim.step(&[request(s, e, "EngineerRepair")]).unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: e.into(),
        cast: sim.cast_sessions(e)[0].id,
        target: AbilityTarget::Entity(plant),
    }])
    .unwrap();
    assert!(sim.is_alive(e));
    for _ in 0..160 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(e));
    assert_eq!(sim.health(plant), Some((750, 750)));
    assert_eq!(
        sim.counter(house, s.counter("PowerSupply").unwrap()),
        Some(200)
    );
}

#[test]
fn skirmish_pack_context_approach_claims_oil_and_cancels_invalid_targets() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for (lost, redirected) in [(false, false), (true, false), (false, true)] {
        let mut sim = flat_skirmish_sim(&compiled, 2);
        let e = spawn_template(&mut sim, s, "ENGINEER", PLAYER, 4, 4);
        let o = spawn_template(&mut sim, s, "CAOILD", HouseId(1), 8, 4);
        assert_eq!(sim.context_cast(PLAYER, e, o), s.ability("CaptureBuilding"));
        sim.step(&[request(s, e, "CaptureBuilding")]).unwrap();
        let cast = sim.cast_sessions(e)[0].id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: e.into(),
            cast,
            target: AbilityTarget::Entity(o),
        }])
        .unwrap();
        assert_eq!(sim.owner(o), Some(HouseId(1)));
        if lost {
            sim.step(&[Command::Despawn { entity: o }]).unwrap();
        }
        if redirected {
            sim.step(&[Command::Move {
                house: PLAYER,
                entities: vec![e],
                target: CellCoord { x: 2, y: 7 },
                append: false,
            }])
            .unwrap();
        }
        for _ in 0..160 {
            sim.step(&[]).unwrap();
        }
        if lost || redirected {
            assert!(sim.is_alive(e));
            if redirected {
                assert_eq!(sim.owner(o), Some(HouseId(1)));
            }
            assert!(sim.cast_sessions(e).is_empty());
        } else {
            assert_eq!(sim.owner(o), Some(PLAYER));
            assert!(!sim.is_alive(e));
        }
    }
}

#[test]
fn skirmish_pack_deployed_infantry_keep_value_and_skip_ranks() {
    let (c, _) = compile_skirmish_pack();
    let s = &c.symbols;
    let mut sim = flat_skirmish_sim(&c, 2);
    let mut soldier = spawn_template(&mut sim, s, "GI", PLAYER, 4, 4);
    let xp = s.counter("CombatXP").unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(soldier),
        counter: xp,
        delta: 1200,
    }])
    .unwrap();
    for (ability, template) in [("GIDeploy", "GI_Deployed"), ("GIUndeploy", "GI")] {
        sim.step(&[request(s, soldier, ability)]).unwrap();
        soldier = sim
            .entities()
            .find(|&id| sim.template(id) == s.template(template))
            .unwrap();
        let subject = ScopeTarget::Entity(soldier);
        assert_eq!(sim.counter(subject, xp), Some(1200));
        assert!(sim.has_tag(subject, s.tag("Elite").unwrap()));
        assert!(!sim.has_tag(subject, s.tag("Veteran").unwrap()));
    }
}

#[test]
fn skirmish_pack_delivery_transfers_only_the_configured_return_leg() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for (mine, cargo, amount, instant) in [
        ("CMIN", "ChronoOre", 20, true),
        ("HARV", "WarOre", 40, false),
    ] {
        let mut sim = flat_skirmish_sim(&compiled, 2);
        spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
        let plant = place_building(&mut sim, s, "GAREFN", PLAYER, 15, 10);
        assert_eq!(sim.is_blueprint_pending(plant), Some(false));
        assert_eq!(
            sim.counter(
                ScopeTarget::Entity(plant),
                s.counter("StandardPrice").unwrap()
            ),
            Some(2000)
        );
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        let free: Vec<_> = sim
            .entities()
            .filter(|&id| sim.template(id) == s.template("CMIN"))
            .map(|entity| Command::Despawn { entity })
            .collect();
        sim.step(&free).unwrap();
        let unit = spawn_template(&mut sim, s, mine, PLAYER, 3, 5);
        let counter = s.counter(cargo).unwrap();
        let target = ScopeTarget::Entity(unit);
        sim.step(&[Command::AddCounter {
            target,
            counter,
            delta: amount,
        }])
        .unwrap();
        for _ in 0..12 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.position(unit) == Some(cell_pos(19, 11)),
            instant,
            "{mine} {:?}",
            sim.position(unit)
        );
        assert_eq!(sim.counter(target, counter), Some(amount));
        for _ in 0..1000 {
            sim.step(&[]).unwrap();
            if sim.counter(target, counter) == Some(0) {
                break;
            }
        }
        assert_eq!(sim.counter(target, counter), Some(0), "{mine}");
    }
}

#[test]
fn skirmish_pack_country_gate_sortie_and_rearm() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for (side, name, other) in [
        (0, "ORCA", "BEAG"),
        (1, "BEAG", "ORCA"),
        (2, "ORCA", "BEAG"),
        (3, "ORCA", "BEAG"),
        (4, "ORCA", "BEAG"),
    ] {
        let mut sim = skirmish_with_side(&compiled, 2, side);
        spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
        place_building(&mut sim, s, "GAPOWR", PLAYER, 10, 15);
        let host = place_building(
            &mut sim,
            s,
            if side == 0 { "AMRADR" } else { "GAAIRC" },
            PLAYER,
            15,
            10,
        );
        assert_eq!(sim.is_blueprint_pending(host), Some(false));
        let money = s.counter("Money").unwrap();
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: money,
            delta: 15000,
        }])
        .unwrap();
        let train = format!("Train{name}");
        sim.step(&[
            request(s, host, &format!("Train{other}")),
            request(s, host, &train),
        ])
        .unwrap();
        assert_eq!(
            sim.observe_production_batch_capacity(PLAYER, host, s.ability(&train).unwrap())
                .unwrap(),
            3
        );
        for _ in 0..770 {
            sim.step(&[]).unwrap();
        }
        let id = sim
            .entities()
            .find(|&id| sim.template(id) == s.template(name))
            .expect("authorized client");
        assert!(
            !sim.entities()
                .any(|id| sim.template(id) == s.template(other))
        );
        let pad = sim.spatial_pose(id).unwrap();
        assert_eq!(pad.position, cell_pos(16, 10));
        assert_eq!(pad.z.to_bits(), 0);
        let payload = s.counter("Payload").unwrap();
        let target = spawn_template(&mut sim, s, "SMCV", HouseId(1), 23, 10);
        let attack = |target| Command::Attack {
            house: PLAYER,
            entities: vec![id],
            target,
        };
        if side == 2 {
            let temporary = spawn_template(&mut sim, s, "ENGINEER", HouseId(1), 21, 11);
            sim.step(&[attack(temporary)]).unwrap();
            for _ in 0..4 {
                sim.step(&[]).unwrap();
            }
            assert!(sim.spatial_pose(id).unwrap().z > pad.z);
            sim.step(&[Command::Despawn { entity: temporary }]).unwrap();
            for _ in 0..80 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.spatial_pose(id), Some(pad));
            assert_eq!(sim.counter(ScopeTarget::Entity(id), payload), Some(1));
        }
        let before = sim.health(target).unwrap().0;
        sim.step(&[attack(target)]).unwrap();
        let supply = |delta| Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("PowerSupply").unwrap(),
            delta,
        };
        if side == 3 {
            sim.step(&[supply(-200)]).unwrap();
        }
        let mut spent = false;
        let mut landed = false;
        let mut aloft = false;
        // Bound the sortie separately from the configured reload clock.
        for _ in 0..420 {
            sim.step(&[]).unwrap();
            let pose = sim.spatial_pose(id).unwrap();
            aloft |= pose.z > pad.z;
            spent |= sim.counter(ScopeTarget::Entity(id), payload) == Some(0);
            landed |= spent && pose == pad;
            if landed {
                break;
            }
        }
        assert!(
            aloft && spent && landed,
            "{name} up={aloft} spent={spent} landed={landed} {:?} {:?}",
            sim.spatial_pose(id),
            sim.weapon_diagnostics()
        );
        assert!(sim.health(target).unwrap().0 < before);
        // The service clock starts after the landing commit.
        for _ in 0..270 {
            sim.step(&[]).unwrap();
            assert_eq!(sim.counter(ScopeTarget::Entity(id), payload), Some(0));
        }
        sim.step(&[]).unwrap();
        if side == 3 {
            assert_eq!(sim.counter(ScopeTarget::Entity(id), payload), Some(0));
            sim.step(&[supply(200)]).unwrap();
            for _ in 0..270 {
                sim.step(&[]).unwrap();
            }
        }
        if side == 4 {
            let aa = spawn_template(&mut sim, s, "HTK", HouseId(1), 19, 11);
            let hp = sim.health(id).unwrap().0;
            let axis = sim.aim_facing(aa).unwrap();
            sim.step(&[Command::Attack {
                house: HouseId(1),
                entities: vec![aa],
                target: id,
            }])
            .unwrap();
            // The mounted axis starts facing away. One ROT step, no instant damage.
            let turned = sim.aim_facing(aa).unwrap().wrapping_sub(axis) as i16;
            assert_eq!(turned.unsigned_abs(), 5 << 8);
            assert_eq!(sim.health(id).unwrap().0, hp);
            // At most a half-turn at ROT 5 plus a range-10 flight at 63.75/64.
            for _ in 0..128_u32.div_ceil(5) + 11 {
                sim.step(&[]).unwrap();
                if sim.health(id).unwrap().0 < hp {
                    break;
                }
            }
            assert!(
                sim.health(id).unwrap().0 < hp,
                "air target must remain attackable on deck"
            );
        }
        assert_eq!(sim.counter(ScopeTarget::Entity(id), payload), Some(1));
    }
}

#[test]
fn skirmish_pack_allied_lethal_hits_never_pay_experience() {
    let (c, _) = compile_skirmish_pack();
    let s = &c.symbols;
    let mut sim = flat_skirmish_sim(&c, 2);
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    let e = spawn_template(&mut sim, s, "GTNK", PLAYER, 10, 10);
    let ally = spawn_template(&mut sim, s, "ENGINEER", HouseId(1), 13, 10);
    for _ in 0..900 {
        if !sim.is_alive(ally) {
            break;
        }
        sim.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![e],
            target: AbilityTarget::Cell(CellCoord { x: 13, y: 10 }),
        }])
        .unwrap();
    }
    assert!(!sim.is_alive(ally));
    assert_eq!(
        sim.counter(ScopeTarget::Entity(e), s.counter("CombatXP").unwrap()),
        Some(0)
    );
}

#[test]
fn skirmish_pack_force_fire_accepts_allied_entities_and_empty_cells_without_automatic_friendly_fire()
 {
    let (c, _) = compile_skirmish_pack();
    let s = &c.symbols;
    for name in ["GI", "E2", "GTNK", "HTNK", "FV", "HTK", "HARV"] {
        for owner in [PLAYER, HouseId(1)] {
            let mut sim = flat_skirmish_sim(&c, 2);
            sim.step(&[Command::SetAlliance {
                house: HouseId(1),
                alliance: 0,
            }])
            .unwrap();
            let shooter = spawn_template(&mut sim, s, name, PLAYER, 10, 10);
            let ally = spawn_template(&mut sim, s, "ENGINEER", owner, 13, 10);
            let hp = sim.health(ally).unwrap().0;
            sim.set_presentation_enabled(true);
            for _ in 0..80 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.health(ally).unwrap().0, hp, "{name} auto fired");
            let force = |target| Command::ForceAttack {
                house: PLAYER,
                entities: vec![shooter],
                target,
            };
            sim.step(&[force(AbilityTarget::Entity(ally))]).unwrap();
            for _ in 0..22 {
                sim.step(&[]).unwrap();
            }
            assert!(
                sim.health(ally).is_none_or(|(now, _)| now < hp),
                "{name} failed on allied object"
            );
            if name == "GI" {
                assert_eq!(
                    sim.health(ally).unwrap().0,
                    hp - 15 - 10,
                    "one hit per cooldown, second hit uses the prone SA factor"
                );
            }
            let mut fired = false;
            let cell = CellCoord { x: 10, y: 13 };
            for n in 0..100 {
                let order = force(AbilityTarget::Cell(cell));
                sim.step(if n == 0 {
                    std::slice::from_ref(&order)
                } else {
                    &[]
                })
                .unwrap();
                fired|=sim.presentation_events().iter().any(|ev|matches!(ev,engine_sim::PresentationEvent::WeaponFired{source,..} if *source==shooter));
            }
            assert!(fired, "{name} never fired at empty ground");
        }
    }
}

#[test]
fn skirmish_pack_crush_credit_uses_victim_value_once() {
    let (c, _) = compile_skirmish_pack();
    let s = &c.symbols;
    let cells = (1..=12)
        .map(|x| {
            (
                CellCoord { x, y: 5 },
                engine_map::TerrainCell {
                    ramp: 0,
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            )
        })
        .collect();
    let mut sim = engine_sim::Sim::try_new_on_map(
        c.rules.clone(),
        (0..2)
            .map(|side| engine_sim::HouseSetup {
                side,
                alliance: side,
            })
            .collect(),
        std::sync::Arc::new(engine_map::StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let mover = spawn_template(&mut sim, s, "GTNK", PLAYER, 4, 5);
    let victim = spawn_template(&mut sim, s, "GI_Deployed", HouseId(1), 5, 5);
    sim.step(&[Command::Move {
        house: PLAYER,
        entities: vec![mover],
        target: CellCoord { x: 8, y: 5 },
        append: false,
    }])
    .unwrap();
    for _ in 0..48 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(victim));
    assert_eq!(
        sim.counter(ScopeTarget::Entity(mover), s.counter("CombatXP").unwrap()),
        Some(200)
    );
}

#[test]
fn skirmish_pack_long_return_waits_for_a_real_bay_and_an_intact_depot() {
    let (c, _) = compile_skirmish_pack();
    let s = &c.symbols;
    let cells = (0..24)
        .flat_map(|y| {
            (0..85).map(move |x| {
                (
                    CellCoord { x, y },
                    engine_map::TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let mut sim = engine_sim::Sim::try_new_on_map(
        c.rules.clone(),
        (0..2)
            .map(|side| engine_sim::HouseSetup {
                side,
                alliance: side,
            })
            .collect(),
        std::sync::Arc::new(engine_map::StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let plant = place_building(&mut sim, s, "GAREFN", PLAYER, 15, 10);
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    let blockers: Vec<_> = sim
        .entities()
        .filter(|&e| sim.template(e) == s.template("CMIN"))
        .map(|entity| Command::Despawn { entity })
        .collect();
    sim.step(&blockers).unwrap();
    let bay = cell_pos(19, 11);
    let a = spawn_template(&mut sim, s, "CMIN", PLAYER, 74, 11);
    let b = spawn_template(&mut sim, s, "CMIN", PLAYER, 75, 12);
    let cargo = s.counter("ChronoOre").unwrap();
    sim.step(&[a, b].map(|e| Command::AddCounter {
        target: ScopeTarget::Entity(e),
        counter: cargo,
        delta: 20,
    }))
    .unwrap();
    let mut landed = None;
    for tick in 0..320 {
        sim.step(&[]).unwrap();
        let at = |id| sim.position(id) == Some(bay);
        assert!(!(at(a) && at(b)));
        if at(a) || at(b) {
            assert!(tick > 30, "bypassed the range limit");
            landed = Some(if at(a) { a } else { b });
            break;
        }
    }
    let first = landed.expect("no vehicle reached the bay");
    assert_eq!(sim.counter(ScopeTarget::Entity(first), cargo), Some(20));
    let money = s.counter("Money").unwrap();
    let house = ScopeTarget::House(PLAYER);
    let balance = sim.counter(house, money);
    sim.step(&[Command::Despawn { entity: plant }]).unwrap();
    for _ in 0..90 {
        sim.step(&[]).unwrap();
    }
    for id in [a, b] {
        assert_eq!(sim.counter(ScopeTarget::Entity(id), cargo), Some(20));
    }
    assert_eq!(sim.counter(house, money), balance);
}

#[test]
fn skirmish_pack_completed_blueprint_reports_the_original_yard_only_on_placement() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    sim.set_presentation_enabled(true);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: s.counter("Money").unwrap(),
        delta: 10_000,
    }])
    .unwrap();
    let yard = spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let _other = spawn_template(&mut sim, s, "GACNST", PLAYER, 24, 24);
    sim.step(&[request(s, yard, "BuildGAPOWR")]).unwrap();
    let mut child = None;
    for _ in 0..600 {
        sim.step(&[]).unwrap();
        assert!(
            !sim.presentation_events()
                .iter()
                .any(|e| matches!(e, engine_sim::PresentationEvent::BlueprintPlaced { .. }))
        );
        child = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("GAPOWR"));
        if child.is_some() {
            break;
        }
    }
    let id = child.unwrap();
    sim.step(&[request(s, id, "PlaceBuilding")]).unwrap();
    let cast = sim.cast_sessions(id)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: engine_sim::AbilityCaster::Entity(id),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 15, y: 10 }),
    }])
    .unwrap();
    assert!(sim.presentation_events().iter().any(|e| matches!(
        e, engine_sim::PresentationEvent::BlueprintPlaced { entity, factory: Some(owner), .. }
        if *owner == yard && *entity == id
    )));
    sim.step(&[request(s, id, "SellBuilding")]).unwrap();
    let sale = s.ability("SellBuilding").unwrap();
    assert!(sim.presentation_events().iter().any(|e| matches!(
        e, engine_sim::PresentationEvent::EntityDestroyed { entity, ability: Some(origin), pose: Some(_), .. }
        if *entity == id && *origin == sale
    )));
}

#[test]
fn skirmish_pack_air_command_is_country_exclusive_even_for_direct_orders() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for side in 0..5 {
        let mut sim = skirmish_with_side(&compiled, 2, side);
        let yard = spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
        place_building(&mut sim, s, "GAPOWR", PLAYER, 10, 15);
        place_building(&mut sim, s, "GAREFN", PLAYER, 15, 10);
        let money = s.counter("Money").unwrap();
        let target = ScopeTarget::House(PLAYER);
        sim.step(&[Command::AddCounter {
            target,
            counter: money,
            delta: 5000,
        }])
        .unwrap();
        for (name, allowed) in [("BuildGAAIRC", side != 0), ("BuildAMRADR", side == 0)] {
            let ability = s.ability(name).unwrap();
            assert_eq!(
                sim.observe_production_admission(PLAYER, yard, ability, &mut 4096)
                    .unwrap(),
                allowed,
                "{side} {name}"
            );
            if !allowed {
                let before = sim.counter(target, money);
                sim.step(&[request(s, yard, name)]).unwrap();
                assert_eq!(sim.counter(target, money), before);
            }
        }
    }
}

#[test]
fn skirmish_pack_cross_technology_requires_an_owned_active_provider() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 0);
    let yard = spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: s.counter("Money").unwrap(),
        delta: 5000,
    }])
    .unwrap();
    let can = |sim: &engine_sim::Sim| {
        sim.observe_production_admission(PLAYER, yard, s.ability("BuildGAPILE").unwrap(), &mut 4096)
            .unwrap()
    };
    let pending = spawn_template(&mut sim, s, "NAPOWR", PLAYER, 18, 18);
    assert_eq!(sim.is_blueprint_pending(pending), Some(true));
    assert!(!can(&sim));
    let provider = place_building(&mut sim, s, "NAPOWR", PLAYER, 15, 10);
    assert!(can(&sim));
    sim.step(&[Command::Despawn { entity: provider }]).unwrap();
    assert!(!can(&sim));
}

#[test]
fn skirmish_pack_replacement_mcv_requires_its_own_depot() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for (side, base, factory, service, order) in [
        (0, "GACNST", "GAWEAP", "GADEPT", "TrainAMCV"),
        (5, "NACNST", "NAWEAP", "NADEPT", "TrainSMCV"),
    ] {
        let mut sim = skirmish_with_side(&compiled, 2, side);
        spawn_template(&mut sim, s, base, PLAYER, 10, 10);
        let plant = place_building(&mut sim, s, factory, PLAYER, 15, 10);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Money").unwrap(),
            delta: 10000,
        }])
        .unwrap();
        let can = |sim: &engine_sim::Sim| {
            sim.observe_production_admission(PLAYER, plant, s.ability(order).unwrap(), &mut 4096)
                .unwrap()
        };
        assert!(!can(&sim));
        let depot = place_building(&mut sim, s, service, PLAYER, 10, 15);
        assert!(can(&sim));
        sim.step(&[Command::Despawn { entity: depot }]).unwrap();
        assert!(!can(&sim));
    }
}

#[test]
fn skirmish_pack_reactor_removes_the_full_output_on_loss() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 5);
    spawn_template(&mut sim, s, "NACNST", PLAYER, 10, 10);
    let reactor = place_building(&mut sim, s, "NANRCT", PLAYER, 15, 10);
    let output = s.counter("PowerSupply").unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(PLAYER), output), Some(2000));
    sim.step(&[request(s, reactor, "SellBuilding")]).unwrap();
    assert!(sim.health(reactor).is_none());
    assert_eq!(sim.active_field_sites(), 0);
    assert_eq!(sim.counter(ScopeTarget::House(PLAYER), output), Some(0));
    let reactor = place_building(&mut sim, s, "NANRCT", PLAYER, 15, 10);
    let hostile = spawn_template(&mut sim, s, "HTNK", HouseId(1), 20, 11);
    sim.step(&[Command::Attack {
        house: HouseId(1),
        entities: vec![hostile],
        target: reactor,
    }])
    .unwrap();
    for _ in 0..2400 {
        if sim.health(reactor).is_none() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let field =
        engine_schema::CellFieldId(named_id(s, engine_schema::RuleKind::CellField, "Radiation"));
    assert_eq!(sim.site_level(CellCoord { x: 17, y: 12 }, field), 500);
    assert_eq!(sim.site_level(CellCoord { x: 15, y: 10 }, field), 0);
    assert!(sim.health(hostile).is_none_or(|(hp, max)| hp < max));
    assert!(sim.health(reactor).is_none());
    assert_eq!(sim.counter(ScopeTarget::House(PLAYER), output), Some(0));
}
