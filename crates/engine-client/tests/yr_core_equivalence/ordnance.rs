// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Standard combat effects exercised by actual commands on all three rule inputs.

use super::*;
use engine_map::{SurfaceCell, SurfaceId, SurfaceNode, SurfaceSection};

#[path = "ordnance/visibility.rs"]
mod visibility;

const OTHER: HouseId = HouseId(1);

fn scenario() -> (Match, Symbols) {
    let paths = inputs();
    let symbols = paths[0].symbols.clone();
    (
        Match {
            sims: paths.map(new_match),
            frame: 0,
        },
        symbols,
    )
}

fn actor(m: &Match, s: &Symbols, name: &str) -> EntityId {
    m.sims[0]
        .entities()
        .find(|&id| m.sims[0].template(id) == s.template(name))
        .unwrap_or_else(|| panic!("missing {name} at frame {}", m.frame))
}

fn plant(m: &mut Match, s: &Symbols, caster: EntityId, target: EntityId) {
    let ability = s.ability("IVAN_Bomber").unwrap();
    assert_eq!(
        m.sims[0].context_cast(PLAYER, caster, target),
        Some(ability)
    );
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability,
    }]);
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: caster.into(),
        cast: m.sims[0].cast_sessions(caster)[0].id,
        target: AbilityTarget::Entity(target),
    }]);
    for _ in 0..80 {
        if armed(&m.sims[0], s, target) {
            assert_eq!(m.sims[0].context_cast(PLAYER, caster, target), None);
            return;
        }
        m.step(&[]);
    }
    panic!("no bomb attached: {:?}", m.sims[0].diagnostics());
}

fn armed(sim: &Sim, s: &Symbols, target: EntityId) -> bool {
    sim.has_tag(
        ScopeTarget::Entity(target),
        s.tag("Match_IvanBomb").unwrap(),
    )
}

#[test]
fn planted_charge_is_centered_on_the_footprint_and_survives_its_planter() {
    let (mut m, s) = scenario();
    m.step(&[
        spawn(&s, PLAYER, "IVAN", 10, 12),
        spawn(&s, OTHER, "NACNST", 11, 11),
        spawn(&s, OTHER, "AMCV", 11, 10),
    ]);
    let bomber = actor(&m, &s, "IVAN");
    let yard = actor(&m, &s, "NACNST");
    let witness = actor(&m, &s, "AMCV");
    plant(&mut m, &s, bomber, yard);
    let start = m.frame;
    let status = engine_schema::StatusId(
        s.iter()
            .find(|s| s.kind == engine_schema::RuleKind::Status && s.name == "State_IvanBomb")
            .unwrap()
            .id,
    );
    for sim in &m.sims {
        assert_eq!(sim.observe_status_cycle(yard, status), Some((450, 450)));
        let origin = sim.position(yard).unwrap();
        let center = sim.footprint_center_position(yard).unwrap();
        assert_eq!(center.x.to_bits() - origin.x.to_bits(), 3i64 << 31);
        assert_eq!(center.y.to_bits() - origin.y.to_bits(), 3i64 << 31);
    }
    m.step(&[Command::Despawn { entity: bomber }]);
    m.until(start + 449);
    let hp = |m: &Match, id| m.sims[0].health(id).unwrap().0;
    assert_eq!(hp(&m, yard), 1000);
    assert!(armed(&m.sims[0], &s, yard));
    assert_eq!(m.sims[0].observe_status_cycle(yard, status), Some((1, 450)));
    m.step(&[]);
    assert!(!armed(&m.sims[0], &s, yard));
    assert_eq!(m.sims[0].observe_status_cycle(yard, status), None);
    let after = hp(&m, yard);
    assert!(after < 1000, "the building itself must receive the blast");
    assert_eq!(
        hp(&m, witness),
        1000,
        "a neighbor of the top-left corner is outside the centered blast"
    );
    m.until(m.frame + 451);
    assert_eq!(hp(&m, yard), after);
    assert!(m.sims[0].diagnostics().is_empty());
}

#[test]
fn destroying_a_charged_target_detonates_early_and_recycling_does_not_repeat_it() {
    for premature in [false, true] {
        let (mut m, s) = scenario();
        m.step(&[
            spawn(&s, PLAYER, "IVAN", 10, 11),
            spawn(&s, OTHER, "ENGINEER", 11, 11),
            spawn(&s, OTHER, "AMCV", 12, 11),
        ]);
        let charge = actor(&m, &s, "IVAN");
        let target = actor(&m, &s, "ENGINEER");
        let witness = actor(&m, &s, "AMCV");
        plant(&mut m, &s, charge, target);
        let position = |id| m.sims[0].position(id).unwrap();
        let (a, b) = (position(target), position(witness));
        let dx = i128::from(a.x.to_bits() - b.x.to_bits());
        let dy = i128::from(a.y.to_bits() - b.y.to_bits());
        // Infantry occupy subcells. Sample the actual separation used by the blast.
        let dist = (dx * dx + dy * dy).isqrt();
        let damage = (450 * ((1_i128 << 32) - dist / 2)) >> 32;
        let fuse = m.frame + 450;
        m.step(&[Command::Despawn { entity: charge }]);
        if premature {
            m.step(&[spawn(&s, PLAYER, "SNIPE", 7, 11)]);
            for _ in 0..75 {
                if !m.sims[0].is_alive(target) {
                    break;
                }
                m.step(&[]);
            }
            assert!(m.frame < fuse);
        } else {
            m.until(fuse - 1);
            assert_eq!(m.sims[0].health(witness).unwrap().0, 1000);
            m.step(&[]);
        }
        assert!(!m.sims[0].is_alive(target));
        let remaining = m.sims[0].health(witness).unwrap().0;
        assert_eq!(remaining, 1000 - damage as i64, "premature={premature}");
        m.step(&[spawn(&s, OTHER, "ENGINEER", 11, 11)]);
        if premature {
            m.step(&[Command::Despawn {
                entity: actor(&m, &s, "SNIPE"),
            }]);
        }
        let successor = actor(&m, &s, "ENGINEER");
        assert_ne!(target, successor);
        assert!(!armed(&m.sims[0], &s, successor));
        m.until(m.frame + 460);
        assert_eq!(m.sims[0].health(witness).unwrap().0, remaining);
    }
}

#[test]
fn a_hut_charge_disconnects_only_its_live_span_without_destroying_the_hut() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let cell = |x, y| CellCoord { x, y };
    let node = |x, id| SurfaceNode {
        cell: cell(x, 10),
        surface: SurfaceId(id),
    };
    let terrain = TerrainCell {
        height: 0,
        land_type: 0,
        ramp: 0,
        edges: 15,
        blocked: false,
    };
    let site = cell(7, 9);
    let map = StaticMap::from_cells(
        (0..22)
            .flat_map(|x| (0..21).map(move |y| (cell(x, y), terrain)))
            .collect(),
    )
    .unwrap()
    .with_topology(
        vec![10, 15]
            .into_iter()
            .enumerate()
            .flat_map(|(i, x)| {
                (9..12).map(move |y| SurfaceCell {
                    node: SurfaceNode {
                        cell: cell(x, y),
                        surface: SurfaceId((i + 1) as u16),
                    },
                    terrain: TerrainCell {
                        height: 4,
                        ..terrain
                    },
                })
            })
            .collect(),
        vec![],
    )
    .unwrap()
    .with_sections(
        vec![10, 15]
            .into_iter()
            .enumerate()
            .map(|(i, x)| SurfaceSection {
                surface: SurfaceId((i + 1) as u16),
                first: cell(x, 9),
                last: cell(x, 11),
                enabled: true,
            })
            .collect(),
        vec![(site, SurfaceId(1))],
    )
    .unwrap();
    let map = Arc::new(map);
    let mut m = Match {
        sims: paths.map(|p| {
            Sim::try_new_on_map(
                p.rules,
                vec![
                    HouseSetup {
                        side: 5,
                        alliance: 0,
                    },
                    HouseSetup {
                        side: 0,
                        alliance: 1,
                    },
                ],
                map.clone(),
            )
            .unwrap()
        }),
        frame: 0,
    };
    m.step(&[
        spawn(&s, PLAYER, "IVAN", 6, 9),
        spawn(&s, OTHER, "CABHUT", site.x, site.y),
    ]);
    let hut = actor(&m, &s, "CABHUT");
    let bomber = actor(&m, &s, "IVAN");
    plant(&mut m, &s, bomber, hut);
    m.until(m.frame + 449);
    assert!(m.sims[0].surface_enabled(node(10, 1)));
    m.step(&[]);
    assert!(!m.sims[0].surface_enabled(node(10, 1)));
    assert!(m.sims[0].surface_enabled(node(15, 2)));
    assert_eq!(m.sims[0].health(hut), Some((2000, 2000)));
    assert!(!armed(&m.sims[0], &s, hut));
    assert!(!m.sims[0].is_alive(bomber));
    m.step(&[spawn(&s, PLAYER, "IVAN", 6, 9)]);
    let second = actor(&m, &s, "IVAN");
    plant(&mut m, &s, second, hut);
    m.until(m.frame + 450);
    assert!(!m.sims[0].surface_enabled(node(10, 1)));
    assert!(m.sims[0].surface_enabled(node(15, 2)));
    assert_eq!(m.sims[0].health(hut), Some((2000, 2000)));
    assert!(!armed(&m.sims[0], &s, hut));
    assert!(
        m.sims[0].diagnostics().is_empty(),
        "{:?}",
        m.sims[0].diagnostics()
    );
}

#[test]
fn airborne_death_delivers_only_the_selected_weapon_once_after_the_fall() {
    for (airframe, expected, x) in [
        ("SCHP", 6, 12),
        ("DISK", 6, 12),
        ("ZEP", 65, 12),
        ("SHAD", 0, 12),
        ("HIND", 0, 12),
        ("BPLN", 6, 12),
        ("SPYP", 6, 12),
        ("PDPLANE", 30, 11),
    ] {
        let (mut m, s) = repairs::coast(&[
            (airframe, PLAYER, 11, 11, Some(1)),
            ("YTNK", PLAYER, 6, 11, None),
        ]);
        m.sims[0].set_presentation_enabled(airframe == "DISK");
        let target = unit(&m.sims[0], &s, airframe);
        let gun = unit(&m.sims[0], &s, "YTNK");
        m.until(140);
        if m.sims[0].spatial_pose(target).unwrap().z.to_bits() == 0 {
            m.step(&[Command::Move {
                house: PLAYER,
                entities: vec![target],
                target: CellCoord { x: 1, y: 11 },
                append: false,
            }]);
            m.until(m.frame + 5);
        }
        let air = m.sims[0].spatial_pose(target).unwrap();
        assert!(air.z.to_bits() > 0, "{airframe} is grounded");
        m.step(&[spawn(&s, PLAYER, "AMCV", x, 11)]);
        let witness = unit(&m.sims[0], &s, "AMCV");
        m.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![gun],
            target: AbilityTarget::Entity(target),
        }]);
        for _ in 0..200 {
            if !m.sims[0].is_alive(target) {
                break;
            }
            m.step(&[]);
        }
        assert!(
            !m.sims[0].is_alive(target),
            "{airframe} survives the test shot: {:?}",
            m.sims[0].health(target)
        );
        let hp = |m: &Match| m.sims[0].health(witness).unwrap().0;
        assert_eq!(hp(&m), 1000, "{airframe} should not explode in midair");
        let death = m.frame;
        if airframe == "DISK" {
            let mut landings = vec![];
            while m.frame < death + 90 {
                m.step(&[]);
                for event in m.sims[0].presentation_events() {
                    if let engine_sim::PresentationEvent::ProjectileArrived { template, .. } = event
                        && Some(*template) == s.template("Disc_Wreck")
                    {
                        landings.push(m.frame - death);
                    }
                }
            }
            assert_eq!(landings, [50]);
        } else {
            m.until(death + 90);
        }
        assert_eq!(
            1000 - hp(&m),
            expected,
            "{airframe} {:?} {:?}",
            m.sims[0].diagnostics(),
            m.sims[0].ability_diagnostics()
        );
        m.until(death + 200);
        assert_eq!(1000 - hp(&m), expected);
    }
}

#[test]
fn opportunity_fire_keeps_the_route_live_and_picks_the_correct_round() {
    let (mut m, s) = scenario();
    m.step(&[spawn(&s, PLAYER, "APOC", 5, 10)]);
    let tank = unit(&m.sims[0], &s, "APOC");
    m.step(&[
        Command::Move {
            house: PLAYER,
            entities: vec![tank],
            target: CellCoord { x: 24, y: 10 },
            append: false,
        },
        spawn(&s, OTHER, "AMCV", 13, 13),
    ]);
    let witness = actor(&m, &s, "AMCV");
    let mut fired = false;
    for _ in 0..550 {
        m.step(&[]);
        let sim = &m.sims[0];
        let x = sim.position(tank).unwrap().x.to_bits() >> 32;
        if sim
            .entities()
            .any(|id| sim.template(id) == s.template("120mmx_Projectile"))
        {
            assert!((6..24).contains(&x));
            fired = true;
        }
        assert!(
            !sim.entities()
                .any(|id| sim.template(id) == s.template("MammothTusk_Projectile"))
        );
    }
    assert!(fired);
    assert!(m.sims[0].health(witness).unwrap().0 < 1000);
    assert_eq!(m.sims[0].position(tank).unwrap().x.to_bits() >> 32, 24);
}

#[test]
fn losing_a_wall_does_not_relay_damage_to_the_touching_wall() {
    let (mut m, s) = repairs::coast(&[
        ("HTNK", PLAYER, 5, 11, None),
        ("GAWALL_OnMap", PLAYER, 10, 11, Some(1)),
        ("NAWALL_OnMap", PLAYER, 10, 12, None),
    ]);
    let gun = unit(&m.sims[0], &s, "HTNK");
    let wall = unit(&m.sims[0], &s, "GAWALL_OnMap");
    let next = unit(&m.sims[0], &s, "NAWALL_OnMap");
    let before = m.sims[0].health(next).unwrap();
    m.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![gun],
        target: AbilityTarget::Cell(CellCoord { x: 10, y: 11 }),
    }]);
    m.until(120);
    assert!(
        !m.sims[0].is_alive(wall),
        "wall {:?} diagnostics {:?} ability {:?}",
        m.sims[0].health(wall),
        m.sims[0].diagnostics(),
        m.sims[0].ability_diagnostics()
    );
    assert_eq!(m.sims[0].health(next), Some(before));
}

#[test]
fn a_parked_airframe_hit_on_the_deck_has_no_fall_or_secondary_blast() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(|c| match_with(c, 0, 10000, &[]).0),
        frame: 1,
    };
    let use_ability = |caster: EntityId, name: &str| Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    };
    m.step(&[spawn(&s, PLAYER, "GACNST", 10, 10)]);
    for (name, x, y) in [("GAPOWR", 10, 15), ("AMRADR", 15, 10)] {
        m.step(&[spawn(&s, PLAYER, name, x, y)]);
        let b = unit(&m.sims[0], &s, name);
        m.step(&[use_ability(b, "Ability_PlaceBuilding")]);
        m.place(b);
    }
    let host = unit(&m.sims[0], &s, "AMRADR");
    m.step(&[use_ability(host, "ORCA_Train")]);
    m.until(m.frame + 770);
    let parked = unit(&m.sims[0], &s, "ORCA");
    assert_eq!(m.sims[0].spatial_pose(parked).unwrap().z.to_bits(), 0);
    let hp = m.sims[0].health(host).unwrap();
    m.step(&[spawn(&s, PLAYER, "YTNK", 16, 6)]);
    let gun = unit(&m.sims[0], &s, "YTNK");
    m.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![gun],
        target: AbilityTarget::Entity(parked),
    }]);
    for _ in 0..360 {
        if !m.sims[0].is_alive(parked) {
            break;
        }
        m.step(&[]);
    }
    assert!(!m.sims[0].is_alive(parked));
    assert!(find(&m.sims[0], &s, "Maverick_Wreck").is_empty());
    m.until(m.frame + 5);
    assert_eq!(m.sims[0].health(host), Some(hp));
}

#[test]
fn a_flyby_falls_at_its_last_airborne_position_and_reuses_primary_damage() {
    for (airframe, payload, expected) in [
        ("ORCA", "Maverick_Wreck", 150),
        ("BEAG", "Maverick2_Wreck", 200),
        ("ASW", "ASWBomb_Wreck", 50),
        ("HORNET", "HornetBomb_Wreck", 40),
    ] {
        let (mut m, s) = repairs::coast(&[
            (airframe, PLAYER, 3, 11, Some(1)),
            ("YTNK", PLAYER, 11, 13, None),
        ]);
        let target = unit(&m.sims[0], &s, airframe);
        let gun = unit(&m.sims[0], &s, "YTNK");
        m.until(54);
        let attack = Command::ForceAttack {
            house: PLAYER,
            entities: vec![gun],
            target: AbilityTarget::Entity(target),
        };
        let mut last = m.sims[0].spatial_pose(target).unwrap();
        m.step(&[attack]);
        for _ in 0..80 {
            let Some(pose) = m.sims[0].spatial_pose(target) else {
                break;
            };
            last = pose;
            m.step(&[]);
        }
        assert!(
            !m.sims[0].is_alive(target),
            "{airframe} did not take the shot"
        );
        let shell = unit(&m.sims[0], &s, payload);
        assert_eq!(find(&m.sims[0], &s, payload).len(), 1);
        let aim = m.sims[0].spatial_pose(shell).unwrap();
        assert_eq!(aim.position.y, last.position.y);
        assert!((aim.position.x.to_bits() - last.position.x.to_bits()).abs() < 1 << 30);
        assert!(aim.z.to_bits() > 0);
        let site = aim.position.cell_floor();
        m.step(&[spawn(&s, PLAYER, "AMCV", site.x, site.y)]);
        let witness = unit(&m.sims[0], &s, "AMCV");
        for _ in 0..90 {
            if !m.sims[0].is_alive(shell) {
                break;
            }
            assert_eq!(m.sims[0].position(shell), Some(aim.position));
            assert_eq!(m.sims[0].health(witness), Some((1000, 1000)));
            m.step(&[]);
        }
        assert!(!m.sims[0].is_alive(shell));
        let center = m.sims[0].position(witness).unwrap();
        let separation = (center.x.to_bits() - aim.position.x.to_bits()).abs();
        let damage = if airframe == "ASW" {
            // APSplash falls to 80 percent at half a cell.
            ((50_i64 << 32) - 20 * separation) >> 32
        } else {
            expected
        };
        assert_eq!(
            m.sims[0].health(witness),
            Some((1000 - damage, 1000)),
            "{airframe}"
        );
    }
}

#[test]
fn gas_respects_the_warhead_relation_then_guards_locally_against_aircraft_on_the_same_team() {
    let (mut m, s) = scenario();
    let teammate = HouseId(2);
    m.step(&[
        Command::SetAlliance {
            house: teammate,
            alliance: 5,
        },
        spawn(&s, PLAYER, "CAOS", 12, 12),
        spawn(&s, PLAYER, "HTNK", 10, 12),
        spawn(&s, OTHER, "APOC", 14, 12),
        spawn(&s, teammate, "SMCV", 28, 12),
    ]);
    let drone = actor(&m, &s, "CAOS");
    let friendly = actor(&m, &s, "HTNK");
    let gun = actor(&m, &s, "APOC");
    let spot = m.sims[0].position(gun).unwrap();
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: drone.into(),
        ability: s.ability("ChaosAttack").unwrap(),
    }]);
    let controllable = |m: &Match, owner, id| {
        m.sims[0]
            .visibility_access(owner, id, &mut 4096)
            .unwrap()
            .controllable
    };
    assert!(controllable(&m, PLAYER, friendly));
    assert!(!controllable(&m, OTHER, gun));
    m.step(&[
        Command::Despawn { entity: drone },
        Command::Despawn { entity: friendly },
    ]);
    m.until(90);
    assert_eq!(
        m.sims[0].position(gun),
        Some(spot),
        "do not hunt the distant ally"
    );
    m.step(&[spawn(&s, teammate, "ZEP", 18, 12)]);
    let aircraft = actor(&m, &s, "ZEP");
    let initial = m.sims[0].health(aircraft).unwrap().0;
    m.until(245);
    assert!(m.sims[0].health(aircraft).unwrap().0 < initial);
    assert_eq!(m.sims[0].position(gun), Some(spot));
    m.until(305);
    assert!(controllable(&m, OTHER, gun));
}
