// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn drain_contact_stops_after_disengagement_and_transfers_only_real_cash() {
    for input in inputs() {
        let (mut sim, s) = setup(input);
        let plant = site(&mut sim, &s, "NAPOWR", 15, 15);
        let refinery = site(&mut sim, &s, "NAREFN", 10, 15);
        let fly = |sim: &mut Sim, host, x| {
            sim.step(&[spawn(&s, AGENT, "DISK", x, 15)]).unwrap();
            let disk = sim
                .entities()
                .find(|&id| sim.template(id) == s.template("DISK"))
                .unwrap();
            sim.step(&[Command::ForceAttack {
                house: AGENT,
                entities: vec![disk],
                target: AbilityTarget::Entity(host),
            }])
            .unwrap();
            disk
        };
        let disk = fly(&mut sim, plant, 15);
        tick(&mut sim, 12);
        let tapped = |sim: &Sim| {
            sim.has_tag(
                ScopeTarget::Entity(plant),
                s.tag("Weapon_TappedPlant").unwrap(),
            )
        };
        assert!(
            tapped(&sim),
            "contact={} {:?}",
            unit_charge(&sim, &s, plant, "Weapon_DrainContact"),
            sim.diagnostics()
        );
        request(&mut sim, &s, plant, "Structure_Sell");
        assert_eq!(sim.owner(plant), Some(PLAYER));
        sim.step(&[Command::Despawn { entity: disk }]).unwrap();
        tick(&mut sim, 3);
        assert!(!tapped(&sim));
        while !sim.frame().is_multiple_of(30) {
            tick(&mut sim, 1);
        }
        let initial = funds(&sim, &s);
        let other = charge(&sim, &s, AGENT, "Economy_Credits");
        let disk = fly(&mut sim, refinery, 10);
        tick(&mut sim, 27);
        assert_eq!(initial, funds(&sim, &s));
        tick(&mut sim, 1);
        assert_eq!(initial - funds(&sim, &s), 30);
        assert_eq!(charge(&sim, &s, AGENT, "Economy_Credits") - other, 30);
        tick(&mut sim, 30);
        assert_eq!(initial - funds(&sim, &s), 60);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Economy_Credits").unwrap(),
            delta: 7 - funds(&sim, &s),
        }])
        .unwrap();
        tick(&mut sim, 29);
        assert_eq!(funds(&sim, &s), 0);
        assert_eq!(charge(&sim, &s, AGENT, "Economy_Credits") - other, 67);
        sim.step(&[
            Command::Despawn { entity: disk },
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("Economy_Credits").unwrap(),
                delta: 99,
            },
        ])
        .unwrap();
        tick(&mut sim, 31);
        assert_eq!(funds(&sim, &s), 99);
    }
}

#[test]
fn designated_aircraft_ingress_attack_and_leave() {
    let mut baseline = None;
    for (input, workers) in inputs().into_iter().zip([1, 4, 8]) {
        let (mut sim, s) = setup(input);
        let plant = site(&mut sim, &s, "NAPOWR", 15, 15);
        sim.step(&[spawn(&s, AGENT, "BORIS", 22, 15)]).unwrap();
        let marker = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("BORIS"))
            .unwrap();
        sim.step(&[Command::ForceAttack {
            house: AGENT,
            entities: vec![marker],
            target: AbilityTarget::Entity(plant),
        }])
        .unwrap();
        let count = |sim: &Sim, name: &str| {
            sim.entities()
                .filter(|&id| sim.template(id) == s.template(name))
                .count()
        };
        tick(&mut sim, 25);
        assert_eq!(count(&sim, "BPLN"), 2, "{:?}", sim.diagnostics());
        assert!(sim.set_simulation_workers(workers));
        sim.set_presentation_enabled(workers == 4);
        let mut stream = Vec::new();
        let mut rounds = 0;
        for _ in 0..400 {
            assert!(count(&sim, "BPLN") <= 2);
            rounds = rounds.max(count(&sim, "Mig_Projectile"));
            stream.push(sim.state_hash());
            tick(&mut sim, 1);
        }
        assert_eq!(&stream, baseline.get_or_insert_with(|| stream.clone()));
        assert!(rounds > 0, "{:?}", sim.diagnostics());
        assert_eq!(sim.owner(plant), None);
        assert_eq!(count(&sim, "BPLN"), 0);
        assert_eq!(unit_charge(&sim, &s, marker, "Weapon_StrikeCredit"), 0);
        tick(&mut sim, 100);
        assert_eq!(unit_charge(&sim, &s, marker, "Weapon_StrikeCredit"), 1);
    }
}

fn visit(sim: &mut Sim, s: &Symbols, guest: EntityId, port: EntityId) {
    assert_eq!(
        sim.context_cast(PLAYER, guest, port),
        s.ability("Ability_SeekService")
    );
    request(sim, s, guest, "Ability_SeekService");
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: guest.into(),
        cast: sim.cast_sessions(guest)[0].id,
        target: AbilityTarget::Entity(port),
    }])
    .unwrap();
}

#[test]
fn captured_outpost_repairs_one_affordable_vehicle_per_pulse() {
    for input in inputs() {
        let (mut sim, s) = match_with_houses(input, 0, 100, &[], true);
        let neutral = HouseId(2);
        sim.step(&[spawn(&s, neutral, "Terrain_NeutralMarker", 2, 2)])
            .unwrap();
        sim.step(&[
            spawn(&s, neutral, "CAOUTP", 10, 10),
            spawn(&s, PLAYER, "HTNK", 9, 11),
            spawn(&s, AGENT, "HTNK", 5, 11),
        ])
        .unwrap();
        let post = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("CAOUTP"))
            .unwrap();
        let tank = unit(&sim, &s, "HTNK");
        let foe = sim
            .entities()
            .find(|&id| sim.owner(id) == Some(AGENT) && sim.template(id) == s.template("HTNK"))
            .unwrap();
        for _ in 0..50 {
            tick(&mut sim, 1);
            if sim.health(tank).unwrap().0 < 400 {
                break;
            }
        }
        sim.step(&[Command::Despawn { entity: foe }]).unwrap();
        tick(&mut sim, 20);
        capture(&mut sim, &s, PLAYER, post, 10);
        let hp = sim.health(tank).unwrap().0;
        assert!(hp <= 384, "hp={hp}");
        let before = funds(&sim, &s);
        // Merely standing next to a captured repair site must not spend money.
        tick(&mut sim, 30);
        assert_eq!(sim.health(tank).unwrap().0, hp);
        assert_eq!(funds(&sim, &s), before);
        visit(&mut sim, &s, tank, post);
        for _ in 0..330 {
            if sim.cast_sessions(tank).is_empty() {
                break;
            }
            assert_eq!(funds(&sim, &s), before);
            tick(&mut sim, 1);
        }
        assert_eq!(
            sim.position(tank).unwrap().cell_floor(),
            CellCoord { x: 13, y: 11 },
            "{:?} {:?}",
            sim.cast_sessions(tank),
            sim.ability_diagnostics()
        );
        tick(&mut sim, 3);
        assert_eq!(sim.health(tank).unwrap().0, hp);
        tick(&mut sim, 1);
        assert_eq!(
            sim.health(tank).unwrap().0,
            hp + 8,
            "cash {before} -> {} {:?}",
            funds(&sim, &s),
            sim.diagnostics()
        );
        assert_eq!(before - funds(&sim, &s), 2);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Economy_Credits").unwrap(),
            delta: 1 - funds(&sim, &s),
        }])
        .unwrap();
        tick(&mut sim, 28);
        assert_eq!(sim.health(tank).unwrap().0, hp + 8);
        assert_eq!(funds(&sim, &s), 1);
        assert_eq!(
            sim.position(tank).unwrap().cell_floor(),
            CellCoord { x: 13, y: 11 }
        );
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Economy_Credits").unwrap(),
            delta: 1,
        }])
        .unwrap();
        assert_eq!(sim.health(tank).unwrap().0, (hp + 16).min(400));
        assert_eq!(funds(&sim, &s), 0);
        tick(&mut sim, 15);
        assert_eq!(sim.health(tank).unwrap().0, (hp + 16).min(400));
        assert_eq!(funds(&sim, &s), 0);
    }
}

#[test]
fn elite_air_team_aborts_a_lost_designation_without_retargeting() {
    let paths = inputs();
    let xp = paths[0].symbols.counter("Rank_Experience").unwrap();
    for input in paths {
        let (mut sim, s) = setup(input);
        let plant = site(&mut sim, &s, "NAPOWR", 15, 15);
        sim.step(&[spawn(&s, AGENT, "BORIS", 22, 15)]).unwrap();
        let marker = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("BORIS"))
            .unwrap();
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(marker),
            counter: xp,
            delta: 10000,
        }])
        .unwrap();
        assert!(sim.has_tag(ScopeTarget::Entity(marker), s.tag("Rank_Elite").unwrap()));
        sim.step(&[Command::ForceAttack {
            house: AGENT,
            entities: vec![marker],
            target: AbilityTarget::Entity(plant),
        }])
        .unwrap();
        tick(&mut sim, 30);
        let planes = |sim: &Sim| {
            sim.entities()
                .filter(|&id| sim.template(id) == s.template("BPLN"))
                .count()
        };
        assert_eq!(planes(&sim), 4);
        sim.step(&[Command::Despawn { entity: plant }]).unwrap();
        let replacement = site(&mut sim, &s, "NAPOWR", 15, 15);
        let hp = sim.health(replacement);
        for _ in 0..440 {
            if planes(&sim) == 0 {
                break;
            }
            tick(&mut sim, 1);
            assert!(
                !sim.entities()
                    .any(|id| sim.template(id) == s.template("Mig_Projectile"))
            );
        }
        assert_eq!(planes(&sim), 0);
        assert_eq!(sim.health(replacement), hp);
        tick(&mut sim, 48);
        assert_eq!(unit_charge(&sim, &s, marker, "Weapon_StrikeCredit"), 0);
        tick(&mut sim, 4);
        assert_eq!(unit_charge(&sim, &s, marker, "Weapon_StrikeCredit"), 1);
    }
}

#[test]
fn boris_multi_source_strike_recharges_only_for_its_own_lost_team() {
    for input in inputs() {
        let (mut sim, s) = setup(input);
        let plant_a = site(&mut sim, &s, "NAPOWR", 15, 15);
        let before_b: Vec<EntityId> = sim.entities().collect();
        sim.step(&[spawn(&s, PLAYER, "GACNST", 26, 24)]).unwrap();
        let plant_b = sim.entities().find(|e| !before_b.contains(e)).unwrap();
        assert_eq!(sim.is_blueprint_pending(plant_b), Some(false));
        sim.step(&[spawn(&s, AGENT, "BORIS", 22, 15)]).unwrap();
        sim.step(&[spawn(&s, AGENT, "BORIS", 22, 24)]).unwrap();
        let find_boris = |sim: &Sim, x: i32, y: i32| {
            sim.entities()
                .find(|&e| {
                    sim.owner(e) == Some(AGENT)
                        && sim.template(e) == s.template("BORIS")
                        && sim.position(e).is_some_and(|p| {
                            let c = p.cell_floor();
                            c.x == x && c.y == y
                        })
                })
                .unwrap()
        };
        let ba = find_boris(&sim, 22, 15);
        let bb = find_boris(&sim, 22, 24);
        sim.step(&[Command::ForceAttack {
            house: AGENT,
            entities: vec![ba],
            target: AbilityTarget::Entity(plant_a),
        }])
        .unwrap();
        let planes = |sim: &Sim| {
            sim.entities()
                .filter(|&e| sim.template(e) == s.template("BPLN"))
                .collect::<Vec<_>>()
        };
        for _ in 0..40 {
            if planes(&sim).len() >= 2 {
                break;
            }
            tick(&mut sim, 1);
        }
        let team_a: std::collections::BTreeSet<EntityId> = planes(&sim).into_iter().collect();
        assert_eq!(team_a.len(), 2, "{:?}", sim.diagnostics());
        tick(&mut sim, 15);
        sim.step(&[Command::ForceAttack {
            house: AGENT,
            entities: vec![bb],
            target: AbilityTarget::Entity(plant_b),
        }])
        .unwrap();
        for _ in 0..150 {
            if planes(&sim).iter().filter(|e| !team_a.contains(e)).count() >= 2 {
                break;
            }
            tick(&mut sim, 1);
        }
        let team_b: Vec<EntityId> = planes(&sim)
            .into_iter()
            .filter(|e| !team_a.contains(e))
            .collect();
        assert_eq!(team_b.len(), 2, "{:?}", sim.diagnostics());
        assert_eq!(unit_charge(&sim, &s, ba, "Weapon_StrikeCredit"), 0);
        assert_eq!(unit_charge(&sim, &s, bb, "Weapon_StrikeCredit"), 0);
        // Simulate BORIS A's whole team shot down in combat while B's team is airborne.
        let cmds: Vec<Command> = team_a
            .iter()
            .map(|&e| Command::Despawn { entity: e })
            .collect();
        sim.step(&cmds).unwrap();
        let mut ready_offset = None;
        for step in 1..=120 {
            tick(&mut sim, 1);
            if unit_charge(&sim, &s, ba, "Weapon_StrikeCredit") == 1 {
                ready_offset = Some(step);
                break;
            }
        }
        let b_still_flying = team_b.iter().any(|&e| sim.position(e).is_some());
        assert!(
            ready_offset.is_some_and(|off| (98..=105).contains(&off)) && b_still_flying,
            "BORIS A must recharge ~100 frames after its own team loss independently of B's live team: ready_offset={ready_offset:?} b_still_flying={b_still_flying} diag={:?}",
            sim.diagnostics()
        );
        assert_eq!(unit_charge(&sim, &s, bb, "Weapon_StrikeCredit"), 0);
    }
}
