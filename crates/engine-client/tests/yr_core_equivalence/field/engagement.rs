// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[path = "engagement/seal.rs"]
mod seal;

const OPPONENT: HouseId = HouseId(1);

fn delegated() -> [Compilation; 3] {
    static PATHS: std::sync::OnceLock<[Compilation; 3]> = std::sync::OnceLock::new();
    PATHS
        .get_or_init(|| {
            overlays::compile_scenario(IniLayer {
                name: "testing/auto-deploy.ini",
                text: include_str!("../../../scenarios/skirmish-pack/testing/auto-deploy.ini"),
            })
        })
        .clone()
}

fn command(s: &Symbols, caster: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    }
}

fn embark(game: &mut Match, s: &Symbols, unit: EntityId, host: EntityId) {
    assert_eq!(
        game.sims[0].context_cast(PLAYER, unit, host),
        s.ability("Ability_EmbarkCarrier")
    );
    game.step(&[command(s, unit, "Ability_EmbarkCarrier")]);
    game.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: unit.into(),
        cast: game.sims[0].cast_sessions(unit)[0].id,
        target: AbilityTarget::Entity(host),
    }]);
    game.until(game.frame + 4);
    assert!(game.sims[0].spatial_pose(unit).is_none());
}

#[test]
fn ordinary_fire_preserves_a_player_controlled_rifle_and_its_deploy_order() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    m.step(&[
        spawn(&s, PLAYER, "E1", 10, 10),
        spawn(&s, OPPONENT, "SMCV", 13, 10),
    ]);
    let rifle = unit(&m.sims[0], &s, "E1");
    let target = m.sims[0]
        .entities()
        .find(|&id| m.sims[0].template(id) == s.template("SMCV"))
        .unwrap();
    m.until(36);
    let (hp, max) = m.sims[0].health(target).unwrap();
    assert!(hp < max);
    assert_eq!(m.sims[0].template(rifle), s.template("E1"));
    m.step(&[command(&s, rifle, "E1_Deploy")]);
    m.until(41);
    assert!(!m.sims[0].is_alive(rifle));
    assert_eq!(find(&m.sims[0], &s, "E1_FormDeployed").len(), 1);
}

#[test]
fn committed_engagement_deploys_stationary_gunners_once_then_uses_the_secondary() {
    let paths = delegated();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    m.step(&[
        spawn(&s, PLAYER, "GGI", 10, 10),
        spawn(&s, PLAYER, "E1", 10, 23),
        spawn(&s, OPPONENT, "SMCV", 13, 10),
        spawn(&s, OPPONENT, "AMCV", 13, 23),
    ]);
    let target = |name: &str| {
        m.sims[0]
            .entities()
            .find(|&e| m.sims[0].template(e) == s.template(name))
            .unwrap()
    };
    let victims = [target("SMCV"), target("AMCV")];
    m.until(5);
    let deployed = ["GGI_FormDeployed", "E1_FormDeployed"].map(|name| unit(&m.sims[0], &s, name));
    let initial = victims.map(|v| {
        let (hp, max) = m.sims[0].health(v).unwrap();
        assert!(hp < max);
        hp
    });
    let mut rocket = false;
    for _ in 0..60 {
        m.step(&[]);
        rocket |= !find(&m.sims[0], &s, "MissileLauncher_Projectile").is_empty();
    }
    assert!(rocket);
    for i in 0..2 {
        assert!(m.sims[0].health(victims[i]).unwrap().0 < initial[i]);
        assert_eq!(m.sims[0].owner(deployed[i]), Some(PLAYER));
    }
    assert!(
        m.sims[0].diagnostics().is_empty(),
        "{:?}",
        m.sims[0].diagnostics()
    );
}

#[test]
fn an_unreachable_threat_and_forced_friendly_or_ground_shots_never_request_deployment() {
    let paths = delegated();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    m.step(&[
        spawn(&s, PLAYER, "E1", 8, 10),
        spawn(&s, PLAYER, "AMCV", 10, 10),
        spawn(&s, OPPONENT, "SMCV", 13, 10),
    ]);
    let rifle = unit(&m.sims[0], &s, "E1");
    let gun = s.ability("E1_Primary").unwrap();
    let friend = unit(&m.sims[0], &s, "AMCV");
    let hp = m.sims[0].health(friend).unwrap();
    m.until(15);
    assert_eq!(m.sims[0].ability_cooldown_until(rifle, gun), None);
    for target in [
        AbilityTarget::Entity(friend),
        AbilityTarget::Cell(CellCoord { x: 9, y: 12 }),
    ] {
        let before = m.sims[0].ability_cooldown_until(rifle, gun);
        m.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![rifle],
            target,
        }]);
        m.until(m.frame + 24);
        assert!(m.sims[0].ability_cooldown_until(rifle, gun) > before);
        assert_eq!(m.sims[0].owner(rifle), Some(PLAYER));
    }
    assert!(m.sims[0].health(friend).unwrap().0 < hp.0);
    assert!(find(&m.sims[0], &s, "E1_FormDeployed").is_empty());
}

#[test]
fn firing_from_a_port_and_marching_past_an_enemy_do_not_trigger_a_form_change() {
    let (mut m, s) = super::super::repairs::coast_for(
        delegated(),
        &[
            ("NABNKR", PLAYER, 6, 9, None),
            ("E1", PLAYER, 5, 9, None),
            ("GGI", PLAYER, 6, 22, None),
        ],
        &[0, 0],
    );
    let bunker = unit(&m.sims[0], &s, "NABNKR");
    let crew = unit(&m.sims[0], &s, "E1");
    let walking = unit(&m.sims[0], &s, "GGI");
    embark(&mut m, &s, crew, bunker);
    m.step(&[
        Command::SetAlliance {
            house: OPPONENT,
            alliance: 1,
        },
        Command::Move {
            house: PLAYER,
            entities: vec![walking],
            target: CellCoord { x: 17, y: 22 },
            append: false,
        },
        spawn(&s, OPPONENT, "AMCV", 10, 9),
        spawn(&s, OPPONENT, "SMCV", 10, 23),
    ]);
    let target = m.sims[0]
        .entities()
        .find(|&e| m.sims[0].template(e) == s.template("AMCV"))
        .unwrap();
    for _ in 0..610 {
        if m.sims[0]
            .position(walking)
            .is_some_and(|p| p.cell_floor() == CellCoord { x: 17, y: 22 })
        {
            break;
        }
        m.step(&[]);
    }
    assert_eq!(
        m.sims[0].position(walking).unwrap().cell_floor(),
        CellCoord { x: 17, y: 22 }
    );
    let (hp, max) = m.sims[0].health(target).unwrap();
    assert!(hp < max);
    assert_eq!(m.sims[0].container_slots(bunker).count(), 1);
    assert_eq!(m.sims[0].owner(crew), Some(PLAYER));
    assert!(find(&m.sims[0], &s, "E1_FormDeployed").is_empty());
}

#[test]
fn unloading_offshore_retains_a_land_passenger_until_the_carrier_reaches_shore() {
    let (mut m, s) = super::super::repairs::coast(&[
        ("LCRF", PLAYER, 19, 16, None),
        ("E1", PLAYER, 18, 16, None),
        ("GHOST", PLAYER, 20, 16, None),
    ]);
    let host = unit(&m.sims[0], &s, "LCRF");
    let land = unit(&m.sims[0], &s, "E1");
    let swimmer = unit(&m.sims[0], &s, "GHOST");
    embark(&mut m, &s, land, host);
    embark(&mut m, &s, swimmer, host);
    for x in [33, 18] {
        let target = CellCoord { x, y: 16 };
        m.step(&[Command::Move {
            house: PLAYER,
            entities: vec![host],
            target,
            append: false,
        }]);
        m.until(m.frame + 400);
        assert_eq!(m.sims[0].position(host).unwrap().cell_floor(), target);
        m.step(&[command(&s, host, "Ability_ExitCarrier")]);
        m.until(m.frame + 4);
        let sim = &m.sims[0];
        assert!(sim.position(swimmer).unwrap().cell_floor().x >= 20);
        assert_eq!(sim.container_slots(host).count(), usize::from(x >= 20));
        assert_eq!(sim.spatial_pose(land).is_none(), x >= 20);
        if x < 20 {
            assert!(sim.position(land).unwrap().cell_floor().x < 20);
        }
    }
}

#[test]
fn swimmers_board_and_unload_in_open_water_with_each_transport() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(|input| super::super::naval::coast_input(0, input).0),
        frame: 0,
    };
    for (craft, y) in [("LCRF", 10), ("SAPC", 26), ("YHVR", 42)] {
        m.step(&[
            spawn(&s, PLAYER, craft, 30, y),
            spawn(&s, PLAYER, "GHOST", 29, y),
            spawn(&s, PLAYER, "TANY", 31, y),
        ]);
        let host = unit(&m.sims[0], &s, craft);
        let riders = ["GHOST", "TANY"].map(|name| unit(&m.sims[0], &s, name));
        for rider in riders {
            embark(&mut m, &s, rider, host);
        }
        assert_eq!(m.sims[0].container_templates(host).count(), 2);
        m.step(&[command(&s, host, "Ability_ExitCarrier")]);
        m.until(m.frame + 8);
        assert_eq!(m.sims[0].container_templates(host).count(), 0, "{craft}");
        for rider in riders {
            let p = m.sims[0].spatial_pose(rider).unwrap();
            assert!(p.position.cell_floor().x >= 20);
            assert_eq!(p.surface_id, 0);
            m.step(&[Command::Despawn { entity: rider }]);
        }
    }
}

fn demolition_field() -> (Match, Symbols) {
    let paths = inputs();
    let symbols = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    m.sims[1].set_presentation_enabled(true);
    (m, symbols)
}

fn contact(m: &Match, s: &Symbols, name: &str) -> EntityId {
    m.sims[0]
        .entities()
        .find(|&e| {
            m.sims[0].owner(e) == Some(OPPONENT) && m.sims[0].template(e) == s.template(name)
        })
        .unwrap_or_else(|| panic!("missing {name} at {}", m.frame))
}

#[test]
fn tanya_pursues_a_vehicle_and_commits_one_shared_weapon_clock() {
    let (mut m, s) = demolition_field();
    m.step(&[
        spawn(&s, PLAYER, "TANY", 10, 10),
        spawn(&s, OPPONENT, "AMCV", 14, 10),
        spawn(&s, OPPONENT, "SMCV", 25, 24),
    ]);
    let shooter = unit(&m.sims[0], &s, "TANY");
    let truck = contact(&m, &s, "AMCV");
    let initial = m.sims[0].position(shooter);
    let price = m.sims[0]
        .counter(
            ScopeTarget::Entity(truck),
            s.counter("Economy_StandardPrice").unwrap(),
        )
        .unwrap();
    let sapper = s.ability("Sapper").unwrap();
    let pistols = s.ability("DoublePistols").unwrap();
    let attack = |target| Command::Attack {
        house: PLAYER,
        entities: vec![shooter],
        target,
    };
    // The rifle's longer reach must not hide the anti-vehicle cursor.
    assert_eq!(
        m.sims[0].preview_order_weapon(PLAYER, shooter, AbilityTarget::Entity(truck), false),
        Some((sapper, false))
    );
    assert_eq!(m.sims[0].ability_cooldown_until(shooter, pistols), None);
    m.step(&[attack(truck)]);
    for _ in 0..180 {
        if !m.sims[0].is_alive(truck) {
            break;
        }
        m.step(&[]);
    }
    assert!(!m.sims[0].is_alive(truck));
    assert!(m.sims[1].presentation_events().iter().any(|event| matches!(
        event,engine_sim::PresentationEvent::WeaponFired{source,ability,target:Some(target),..} if *source==shooter && *ability==sapper && *target==truck
    )));
    assert_ne!(initial, m.sims[0].position(shooter));
    assert!(price > 0);
    assert_eq!(
        m.sims[0].counter(
            ScopeTarget::Entity(shooter),
            s.counter("Rank_Experience").unwrap()
        ),
        Some(price)
    );
    let due = m.sims[0].frame() + 100;
    for id in [sapper, pistols] {
        assert_eq!(m.sims[0].ability_cooldown_until(shooter, id), Some(due));
    }
    m.step(&[spawn(&s, OPPONENT, "ENGINEER", 15, 12)]);
    let infantry = contact(&m, &s, "ENGINEER");
    m.step(&[attack(infantry)]);
    // The shared lock ends before the pistol's three-stage firing action.
    let shot = due + 3;
    while m.sims[0].frame() < shot {
        assert!(m.sims[0].is_alive(infantry));
        m.step(&[]);
    }
    assert!(!m.sims[0].is_alive(infantry));
    assert_eq!(
        m.sims[0].ability_cooldown_until(shooter, sapper),
        Some(shot + 5)
    );
}

#[test]
fn ivan_carries_one_death_payload_even_when_a_second_technician_armed_him() {
    for (kind, plant) in [
        ("IVAN", false),
        ("IVAN", true),
        ("CIVAN", false),
        ("CIVAN", true),
    ] {
        let (mut m, s) = demolition_field();
        m.step(&[
            spawn(&s, PLAYER, "AMCV", 12, 11),
            spawn(&s, OPPONENT, kind, 11, 11),
            spawn(&s, OPPONENT, "SMCV", 25, 24),
        ]);
        let victim = contact(&m, &s, kind);
        let witness = unit(&m.sims[0], &s, "AMCV");
        if plant {
            m.step(&[spawn(&s, PLAYER, "IVAN", 10, 11)]);
            let ally = unit(&m.sims[0], &s, "IVAN");
            m.step(&[command(&s, ally, "IVAN_Bomber")]);
            m.step(&[Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house: PLAYER,
                caster: ally.into(),
                cast: m.sims[0].cast_sessions(ally)[0].id,
                target: AbilityTarget::Entity(victim),
            }]);
            let armed = |m: &Match| {
                m.sims[0].has_tag(
                    ScopeTarget::Entity(victim),
                    s.tag("Match_IvanBomb").unwrap(),
                )
            };
            for _ in 0..80 {
                if armed(&m) {
                    break;
                }
                m.step(&[]);
            }
            assert!(armed(&m));
            // A trusted cleanup command must not trigger a live death payload.
            m.step(&[Command::Despawn { entity: ally }]);
            assert!(m.sims[0].is_alive(victim));
        }
        let a = m.sims[0].position(victim).unwrap();
        let b = m.sims[0].position(witness).unwrap();
        let dx = i128::from(a.x.to_bits() - b.x.to_bits());
        let dy = i128::from(a.y.to_bits() - b.y.to_bits());
        let distance = (dx * dx + dy * dy).isqrt();
        let expected = if plant || kind == "IVAN" {
            (450 * ((1_i128 << 32) - distance / 2)) >> 32
        } else {
            0
        };
        m.step(&[spawn(&s, PLAYER, "SNIPE", 7, 11)]);
        for _ in 0..75 {
            if !m.sims[0].is_alive(victim) {
                break;
            }
            m.step(&[]);
        }
        assert!(!m.sims[0].is_alive(victim));
        let remaining = 1000 - expected as i64;
        assert_eq!(
            m.sims[0].health(witness).unwrap().0,
            remaining,
            "{kind}, planted={plant}"
        );
        m.step(&[
            Command::Despawn {
                entity: unit(&m.sims[0], &s, "SNIPE"),
            },
            spawn(&s, OPPONENT, "ENGINEER", 11, 11),
        ]);
        let replacement = contact(&m, &s, "ENGINEER");
        assert_ne!(replacement, victim);
        m.until(m.frame + 451);
        assert!(m.sims[0].is_alive(replacement));
        assert_eq!(m.sims[0].health(witness).unwrap().0, remaining);
    }
}
