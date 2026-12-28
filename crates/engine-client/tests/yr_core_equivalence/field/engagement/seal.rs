// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ship sabotage is a weapon. A charge on a shipyard is a separate entity cast.
use super::super::super::naval;
use super::*;
use engine_map::{SurfaceCell, SurfaceId, SurfaceNode};
use engine_sim::{ChargePhase, PresentationEvent};

fn coast() -> (Match, Symbols) {
    let paths = inputs();
    let symbols = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(|path| naval::coast_input(0, path).0),
        frame: 1,
    };
    // Capture on just one input. Match::step also verifies both unobserved hashes.
    m.sims[1].set_presentation_enabled(true);
    (m, symbols)
}

fn promote(m: &mut Match, s: &Symbols, shooter: EntityId) {
    m.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(shooter),
        counter: s.counter("Rank_Experience").unwrap(),
        delta: 20_000,
    }]);
    assert!(m.sims[0].has_tag(ScopeTarget::Entity(shooter), s.tag("Rank_Elite").unwrap()));
}

fn preview(m: &Match, s: &Symbols, actor: &str, victim: &str, expected: Option<(&str, bool)>) {
    let shooter = unit(&m.sims[0], s, actor);
    let target = contact(m, s, victim);
    for sim in &m.sims {
        assert_eq!(
            sim.preview_order_weapon(PLAYER, shooter, AbilityTarget::Entity(target), false),
            expected.map(|(name, near)| (s.ability(name).unwrap(), near)),
            "{actor} -> {victim} on frame {}",
            m.frame
        );
    }
}

fn shot(m: &Match, source: EntityId) -> Option<(engine_schema::AbilityId, Option<EntityId>)> {
    let mut shots = m.sims[1]
        .presentation_events()
        .iter()
        .filter_map(|event| match event {
            PresentationEvent::WeaponFired {
                source: who,
                ability,
                target,
                ..
            } if *who == source => Some((*ability, *target)),
            _ => None,
        });
    let first = shots.next();
    assert!(shots.next().is_none(), "two weapons fired together");
    first
}

#[test]
fn seal_primary_and_elite_use_the_real_three_tick_windup_and_shared_reload() {
    for (name, gun, elite, reload) in [
        ("GHOST", "MP5", false, 10),
        ("GHOST", "MP5E", true, 6),
        ("TANY", "DoublePistolsE", true, 3),
    ] {
        let (mut m, s) = coast();
        m.step(&[spawn(&s, PLAYER, name, 20, 12)]);
        let shooter = unit(&m.sims[0], &s, name);
        if elite {
            promote(&mut m, &s, shooter);
        }
        let weapon = s.ability(gun).unwrap();
        let phase = |m: &Match, wanted| {
            m.sims[1].presentation_events().iter().any(|event| {
                matches!(event,PresentationEvent::Charge{source,ability,phase,..}
                if *source==shooter && *ability==weapon && *phase==wanted)
            })
        };
        // Shooter in water, target on land. The targeted shot must still be the primary.
        m.step(&[spawn(&s, OPPONENT, "ENGINEER", 16, 12)]);
        let target = contact(&m, &s, "ENGINEER");
        preview(&m, &s, name, "ENGINEER", Some((gun, true)));
        let health = m.sims[0].health(target).unwrap();
        let begin = |m: &mut Match| {
            for _ in 0..12 {
                if phase(m, ChargePhase::Started) {
                    return;
                }
                assert_eq!(shot(m, shooter), None);
                m.step(&[]);
            }
            panic!("{gun} never began");
        };
        begin(&mut m);
        if !elite {
            m.step(&[]);
            m.step(&[Command::Stop {
                house: PLAYER,
                entities: vec![shooter],
            }]);
            assert!(phase(&m, ChargePhase::Interrupted));
            assert_eq!(shot(&m, shooter), None);
            assert_eq!(m.sims[0].health(target), Some(health));
            assert_eq!(m.sims[0].ability_cooldown_until(shooter, weapon), None);
            m.step(&[Command::Attack {
                house: PLAYER,
                entities: vec![shooter],
                target,
            }]);
            begin(&mut m);
        }
        for _ in 0..3 {
            assert_eq!(m.sims[0].health(target), Some(health));
            assert_eq!(shot(&m, shooter), None);
            m.step(&[]);
        }
        assert!(
            phase(&m, ChargePhase::Ready),
            "{gun} missing ready transition"
        );
        assert_eq!(shot(&m, shooter), Some((weapon, Some(target))));
        assert!(!m.sims[0].is_alive(target));
        for id in [weapon, s.ability("Sapper").unwrap()] {
            assert_eq!(
                m.sims[0].ability_cooldown_until(shooter, id),
                Some(m.sims[0].frame() + reload),
                "{gun}"
            );
        }
    }
}

#[test]
fn seal_pursues_a_ship_from_shore_can_stop_and_keeps_the_contact_clock_through_promotion() {
    let (mut m, s) = coast();
    // AEGIS only fires at air. A longer-range primary must not steal this preview.
    m.step(&[
        spawn(&s, PLAYER, "GHOST", 19, 10),
        spawn(&s, OPPONENT, "AEGIS", 24, 10),
    ]);
    let shooter = unit(&m.sims[0], &s, "GHOST");
    let hull = contact(&m, &s, "AEGIS");
    let sapper = s.ability("Sapper").unwrap();
    preview(&m, &s, "GHOST", "AEGIS", Some(("Sapper", false)));
    let order = || Command::Attack {
        house: PLAYER,
        entities: vec![shooter],
        target: hull,
    };
    let first = m.sims[0].position(shooter).unwrap();
    let initial = m.sims[0].health(hull).unwrap();
    m.step(&[order()]);
    for _ in 0..16 {
        assert_eq!(shot(&m, shooter), None);
        m.step(&[]);
    }
    assert_ne!(m.sims[0].position(shooter), Some(first));
    m.step(&[Command::Stop {
        house: PLAYER,
        entities: vec![shooter],
    }]);
    for _ in 0..36 {
        assert_eq!(shot(&m, shooter), None);
        assert_eq!(m.sims[0].health(hull), Some(initial));
        assert_eq!(m.sims[0].ordered_weapon(PLAYER, shooter), None);
        m.step(&[]);
    }
    assert_eq!(m.sims[0].ability_cooldown_until(shooter, sapper), None);
    m.step(&[order()]);
    for _ in 0..150 {
        if shot(&m, shooter).is_some() {
            break;
        }
        assert_eq!(m.sims[0].health(hull), Some(initial));
        m.step(&[]);
    }
    assert_eq!(shot(&m, shooter), Some((sapper, Some(hull))));
    assert!(!m.sims[0].is_alive(hull));
    assert!(m.sims[0].position(shooter).unwrap().cell_floor().x >= 22);
    let due = m.sims[0].frame() + 100;
    promote(&mut m, &s, shooter);
    for name in ["Sapper", "MP5", "MP5E"] {
        assert_eq!(
            m.sims[0].ability_cooldown_until(shooter, s.ability(name).unwrap()),
            Some(due),
            "{name}"
        );
    }
}

#[test]
fn target_surface_armor_sonar_and_hover_control_selection_not_the_shooters_cell() {
    let (mut m, s) = coast();
    m.step(&[
        spawn(&s, PLAYER, "GHOST", 20, 14),
        spawn(&s, PLAYER, "TANY", 19, 15),
        spawn(&s, OPPONENT, "SMCV", 16, 14),
        spawn(&s, OPPONENT, "LCRF", 23, 12),
        spawn(&s, OPPONENT, "AEGIS", 23, 15),
        spawn(&s, OPPONENT, "DLPH", 23, 16),
        spawn(&s, OPPONENT, "SUB", 23, 17),
    ]);
    for victim in ["SMCV", "LCRF"] {
        preview(&m, &s, "GHOST", victim, Some(("MP5", true)));
        preview(&m, &s, "TANY", victim, Some(("Sapper", false)));
    }
    for actor in ["GHOST", "TANY"] {
        preview(&m, &s, actor, "AEGIS", Some(("Sapper", false)));
        for victim in ["DLPH", "SUB"] {
            preview(&m, &s, actor, victim, None);
        }
    }
    m.step(&[spawn(&s, PLAYER, "DEST", 27, 16)]);
    for victim in ["DLPH", "SUB"] {
        let target = contact(&m, &s, victim);
        let access = m.sims[0]
            .visibility_access(PLAYER, target, &mut 2048)
            .unwrap();
        assert!(access.visible && access.identified, "{victim}");
        preview(&m, &s, "TANY", victim, Some(("Sapper", false)));
    }
    preview(&m, &s, "GHOST", "DLPH", Some(("MP5", true)));
    preview(&m, &s, "GHOST", "SUB", Some(("Sapper", false)));
}

#[test]
fn vehicle_on_the_deck_uses_its_own_land_type_above_an_identified_ship() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let base = TerrainCell {
        ramp: 0,
        edges: 15,
        height: 0,
        blocked: false,
        land_type: engine_schema::LandType::Water as u8,
    };
    let deck = TerrainCell {
        height: 4,
        land_type: engine_schema::LandType::Clear as u8,
        ..base
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..32)
                .flat_map(|x| {
                    (0..24).map(move |y| (CellCoord { x, y }, if x < 13 { deck } else { base }))
                })
                .collect(),
        )
        .unwrap()
        .with_topology(
            (13..=18)
                .map(|x| SurfaceCell {
                    node: SurfaceNode {
                        cell: CellCoord { x, y: 12 },
                        surface: SurfaceId(7),
                    },
                    terrain: deck,
                })
                .collect(),
            Vec::new(),
        )
        .unwrap(),
    );
    let mut m = Match {
        sims: paths.map(|path| {
            Sim::try_new_on_map(
                path.rules,
                vec![
                    HouseSetup {
                        side: 0,
                        alliance: 0,
                    },
                    HouseSetup {
                        side: 1,
                        alliance: 1,
                    },
                ],
                map.clone(),
            )
            .unwrap()
        }),
        frame: 0,
    };
    // Fire from shore so the source itself is not on or beneath the bridge.
    let Command::Spawn {
        house,
        template,
        position,
    } = spawn(&s, OPPONENT, "SMCV", 16, 12)
    else {
        unreachable!()
    };
    m.step(&[
        spawn(&s, PLAYER, "GHOST", 12, 12),
        Command::SpawnOnSurface {
            house,
            template,
            position,
            surface_id: 7,
        },
        spawn(&s, OPPONENT, "AEGIS", 16, 12),
    ]);
    let truck = contact(&m, &s, "SMCV");
    let hull = contact(&m, &s, "AEGIS");
    assert_eq!(m.sims[0].spatial_pose(truck).unwrap().surface_id, 7);
    assert_eq!(m.sims[0].spatial_pose(hull).unwrap().surface_id, 0);
    preview(&m, &s, "GHOST", "SMCV", Some(("MP5", true)));
    preview(&m, &s, "GHOST", "AEGIS", Some(("Sapper", false)));
}

#[test]
fn shore_facility_uses_the_separate_twenty_seven_tick_charge() {
    // The repairable and combat tags appear on placement. A shipyard
    // injected as initial scenery does not exercise that activation path.
    let (mut m, s) = coast();
    m.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]);
    let mcv = unit(&m.sims[0], &s, "AMCV");
    m.step(&[command(&s, mcv, "AMCV_Deploy")]);
    for (site, x) in [("GAPOWR", 15), ("GAYARD", 20)] {
        m.step(&[spawn(&s, PLAYER, site, 2, 2)]);
        let id = unit(&m.sims[0], &s, site);
        m.step(&[command(&s, id, "Ability_PlaceBuilding")]);
        m.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: id.into(),
            cast: m.sims[0].cast_sessions(id)[0].id,
            target: AbilityTarget::Cell(CellCoord { x, y: 10 }),
        }]);
        assert_eq!(m.sims[0].is_blueprint_pending(id), Some(false), "{site}");
    }
    m.step(&[spawn(&s, PLAYER, "GHOST", 25, 11)]);
    let friendly = unit(&m.sims[0], &s, "GHOST");
    let yard = unit(&m.sims[0], &s, "GAYARD");
    let ability = s.ability("Ability_PlantC4").unwrap();
    let armed = s.tag("Specialist_C4Armed").unwrap();
    let sapper = s.ability("Sapper").unwrap();
    assert_eq!(m.sims[0].context_cast(PLAYER, friendly, yard), None);
    m.step(&[Command::Despawn { entity: friendly }]);
    m.step(&[spawn(&s, OPPONENT, "GHOST", 25, 11)]);
    let shooter = contact(&m, &s, "GHOST");
    assert_eq!(
        m.sims[0].context_cast(OPPONENT, shooter, yard),
        Some(ability)
    );
    m.step(&[Command::RequestAbility {
        house: OPPONENT,
        caster: shooter.into(),
        ability,
    }]);
    m.step(&[Command::SelectAbilityTarget {
        house: OPPONENT,
        caster: shooter.into(),
        cast: m.sims[0].cast_sessions(shooter)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(yard),
    }]);
    let no_contact_weapon = |m: &Match| {
        assert!(shot(m, shooter).is_none_or(|(weapon, _)| weapon != sapper));
    };
    for _ in 0..80 {
        no_contact_weapon(&m);
        if m.sims[0].has_tag(ScopeTarget::Entity(yard), armed) {
            break;
        }
        m.step(&[]);
    }
    assert!(m.sims[0].has_tag(ScopeTarget::Entity(yard), armed));
    for _ in 0..27 {
        assert!(m.sims[0].is_alive(yard));
        no_contact_weapon(&m);
        m.step(&[]);
    }
    no_contact_weapon(&m);
    assert!(!m.sims[0].is_alive(yard));
    assert!(m.sims[0].is_alive(shooter));
}
