// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn admitted(sim: &Sim, s: &Symbols, actor: EntityId, id: &str) -> bool {
    sim.observe_ability_admission(PLAYER, actor, s.ability(id).unwrap(), &mut 4096)
        .unwrap()
}

#[test]
fn iron_protects_living_and_vehicle_with_one_deadline_across_deployment() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 5, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let vehicle = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, vehicle, "SMCV_Deploy");
        sim.step(&[
            spawn(&s, PLAYER, "NAIRON", 2, 2),
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("Power_Supply").unwrap(),
                delta: 200,
            },
        ])
        .unwrap();
        let device = unit(&sim, &s, "NAIRON");
        place(&mut sim, &s, device, 15, 10);
        tick(&mut sim, 4500);
        sim.step(&[
            spawn(&s, PLAYER, "E1", 28, 22),
            spawn(&s, PLAYER, "HTNK", 29, 22),
            spawn(&s, PLAYER, "MTNK", 26, 22),
        ])
        .unwrap();
        let tank = unit(&sim, &s, "HTNK");
        let attacker = unit(&sim, &s, "MTNK");
        let gi = unit(&sim, &s, "E1");
        let life = sim.health(gi);
        let status = engine_schema::StatusId(
            s.iter()
                .find(|x| x.kind == RuleKind::Status && x.name == "State_IronCurtain")
                .unwrap()
                .id,
        );
        super::support::dispatch(&mut sim, &s, device, "IronCurtainSpecial");
        let frame = sim.frame();
        let remaining = |sim: &Sim, e| sim.observe_status_remaining(e, status);
        assert_eq!(remaining(&sim, gi), Some((750, 750)));
        assert_eq!(remaining(&sim, tank), Some((750, 750)));
        assert_eq!(remaining(&sim, attacker), None);
        assert_eq!(sim.health(gi), life);
        tick(&mut sim, 4);
        request(&mut sim, &s, gi, "E1_Deploy");
        let deployed = unit(&sim, &s, "E1_FormDeployed");
        assert_eq!(remaining(&sim, deployed), Some((745, 750)));
        tick(&mut sim, 10);
        request(&mut sim, &s, deployed, "E1_Undeploy");
        let gi = unit(&sim, &s, "E1");
        assert_eq!(remaining(&sim, gi), Some((734, 750)));
        let shoot = Command::ForceAttack {
            house: PLAYER,
            entities: vec![attacker],
            target: AbilityTarget::Entity(gi),
        };
        sim.step(std::slice::from_ref(&shoot)).unwrap();
        while sim.frame() < frame + 749 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(gi), life);
        assert_eq!(remaining(&sim, gi), Some((1, 750)));
        tick(&mut sim, 1);
        assert_eq!(remaining(&sim, gi), None);
        assert_eq!(remaining(&sim, tank), None);
        sim.step(&[shoot]).unwrap();
        tick(&mut sim, 140);
        assert_ne!(sim.health(gi), life, "{:?}", sim.diagnostics());
    }
}

#[test]
fn installed_basic_plant_gates_new_construction_even_with_reactor_power() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 0, 10000, &[]);
        sim.step(&[
            spawn(&s, PLAYER, "GACNST", 10, 10),
            spawn(&s, PLAYER, "NANRCT", 2, 2),
        ])
        .unwrap();
        let yard = unit(&sim, &s, "GACNST");
        let reactor = unit(&sim, &s, "NANRCT");
        place(&mut sim, &s, reactor, 15, 10);
        let power = |sim: &Sim| {
            sim.counter(
                ScopeTarget::House(PLAYER),
                s.counter("Power_Supply").unwrap(),
            )
            .unwrap()
        };
        assert_eq!(power(&sim), 2000);
        let cash = funds(&sim, &s);
        let ability = "GAPILE_Build";
        assert!(!admitted(&sim, &s, yard, ability));
        request(&mut sim, &s, yard, ability);
        assert!(sim.production_queue(yard).is_empty());
        assert_eq!(funds(&sim, &s), cash);
        let rival = HouseId(1);
        sim.step(&[spawn(&s, rival, "NACNST", 41, 30)]).unwrap();
        for plant in ["NAPOWR", "GAPOWR", "YAPOWR"] {
            sim.step(&[spawn(&s, PLAYER, plant, 2, 2)]).unwrap();
            let id = unit(&sim, &s, plant);
            assert!(!admitted(&sim, &s, yard, ability));
            place(&mut sim, &s, id, 10, 15);
            assert!(admitted(&sim, &s, yard, ability));
            room::enter(&mut sim, &s, rival, id, (9, 15));
            assert_eq!(sim.owner(id), Some(rival));
            assert!(!admitted(&sim, &s, yard, ability));
            assert_eq!(power(&sim), 2000);
            room::enter(&mut sim, &s, PLAYER, id, (9, 15));
            assert_eq!(sim.owner(id), Some(PLAYER));
            assert!(admitted(&sim, &s, yard, ability));
            // A trusted Despawn skips gameplay hooks. Sell through the real ability
            // to settle power before testing the next plant on the same footprint.
            request(&mut sim, &s, id, "Structure_Sell");
            assert!(!sim.is_alive(id));
            assert_eq!(power(&sim), 2000, "{plant}");
            assert!(!admitted(&sim, &s, yard, ability));
        }
    }
}

#[test]
fn refinery_requirement_survives_pack_unpack_and_is_lost_with_the_last_provider() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 9, 15000, &[(20, 12, "TileResource_OreField")]);
        sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
        let vehicle = unit(&sim, &s, "PCV");
        request(&mut sim, &s, vehicle, "PCV_Deploy");
        let yard = unit(&sim, &s, "YACNST");
        build(&mut sim, &s, yard, "YAPOWR", 15, 10);
        build(&mut sim, &s, yard, "YABRCK", 10, 15);
        let ready = |sim: &Sim| admitted(sim, &s, yard, "YAWEAP_Build");
        assert!(!ready(&sim));
        let hub = build(&mut sim, &s, yard, "YAREFN", 17, 13);
        assert!(ready(&sim));
        request(&mut sim, &s, hub, "Ability_PackHub");
        let car = unit(&sim, &s, "SMIN");
        assert!(ready(&sim));
        request(&mut sim, &s, car, "Ability_UnpackHub");
        let restored = unit(&sim, &s, "YAREFN");
        assert!(ready(&sim));
        sim.step(&[Command::Despawn { entity: restored }]).unwrap();
        assert!(!ready(&sim));
    }
}

#[test]
fn tank_secondary_does_not_add_an_infantry_charge_to_a_powerless_coil() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 5, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "NACNST", 11, 11)]).unwrap();
        sim.step(&[spawn(&s, PLAYER, "TESLA", 2, 2)]).unwrap();
        let tower = unit(&sim, &s, "TESLA");
        place(&mut sim, &s, tower, 10, 15);
        sim.step(&[
            spawn(&s, PLAYER, "TTNK", 9, 15),
            spawn(&s, PLAYER, "SHK", 9, 16),
        ])
        .unwrap();
        tick(&mut sim, 30);
        assert_eq!(sim.contributors(tower), Some(1));
        let source = unit(&sim, &s, "SHK");
        sim.step(&[spawn(&s, PLAYER, "SHK", 10, 16)]).unwrap();
        tick(&mut sim, 30);
        assert_eq!(sim.contributors(tower), Some(2));
        sim.step(&[Command::Despawn { entity: source }]).unwrap();
        tick(&mut sim, 30);
        assert_eq!(sim.contributors(tower), Some(1));
    }
}

#[test]
fn default_pack_cannot_grant_the_separate_test_delivery() {
    const TEST: &str = "TestDeliverSpecial";
    for entry in [
        "rules.ini",
        "sidebar.ini",
        "hotkeys.ini",
        "skirmish.ini",
        "ui-layout.ini",
    ] {
        let sources = RuleSources::read(&pack().join(entry)).unwrap();
        for layer in sources.layers() {
            assert!(
                !layer.name.replace('\\', "/").contains("testing/"),
                "{}",
                layer.name
            );
            assert!(
                !layer.text.lines().any(|line| line
                    .split(';')
                    .next()
                    .unwrap()
                    .to_ascii_lowercase()
                    .contains(&TEST.to_ascii_lowercase())),
                "{}",
                layer.name
            );
        }
    }
    // Even an indirect enqueue in a referencing module cannot compile.
    let source = RuleSources::read(&pack().join("rules.ini")).unwrap();
    let mut layers = source.layers().collect::<Vec<_>>();
    layers.push(IniLayer{name:"invalid-grant.ini",text:"[Event:ForbiddenGrant]\nGlobal=yes\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,TestDeliverSpecial)\n"});
    let errors = compile_layers(&layers).err().unwrap();
    assert!(
        errors.iter().any(|e| e.message.contains(TEST)),
        "{errors:?}"
    );
    // Equality of the full rule bytes also covers private symbols stripped
    // from the runtime package. A forged ID past the table grants nothing.
    for input in inputs() {
        assert!(
            !input
                .symbols
                .iter()
                .any(|symbol| symbol.name.eq_ignore_ascii_case(TEST))
        );
        let missing = engine_schema::AbilityId(input.rules.abilities.len() as u32);
        let (mut sim, s) = match_with(input, 0, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "GACNST", 10, 10)]).unwrap();
        let yard = unit(&sim, &s, "GACNST");
        let cash = funds(&sim, &s);
        for caster in [yard.into(), engine_sim::AbilityCaster::House(PLAYER)] {
            sim.step(&[Command::RequestAbility {
                house: PLAYER,
                caster,
                ability: missing,
            }])
            .unwrap();
            assert!(sim.cast_sessions(caster).is_empty());
            assert!(sim.production_queue(yard).is_empty());
            assert_eq!(funds(&sim, &s), cash);
            assert_eq!(sim.entities().count(), 1);
        }
    }
}
