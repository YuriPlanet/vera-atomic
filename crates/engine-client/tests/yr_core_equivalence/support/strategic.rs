// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn strategic_site(sim: &mut Sim, s: &Symbols, id: &str) -> EntityId {
    let (mcv, deploy, yard, lab) = match id {
        "YAPPET" => ("PCV", "PCV_Deploy", "YACNST", "YATECH"),
        "GAWEAT" => ("AMCV", "AMCV_Deploy", "GACNST", "GATECH"),
        "NAMISL" => ("SMCV", "SMCV_Deploy", "NACNST", "NATECH"),
        _ => unreachable!(),
    };
    sim.step(&[spawn(s, PLAYER, mcv, 11, 11)]).unwrap();
    request(sim, s, unit(sim, s, mcv), deploy);
    let factory = unit(sim, s, yard);
    let build = format!("{id}_Build");
    request(sim, s, factory, &build);
    assert!(sim.production_queue(factory).is_empty());
    sim.step(&[
        spawn(s, PLAYER, lab, 2, 2),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Supply").unwrap(),
            delta: 500,
        },
    ])
    .unwrap();
    place(sim, s, unit(sim, s, lab), 15, 10);
    let before = funds(sim, s);
    let site = order(sim, s, factory, &build, id);
    assert_eq!(before - funds(sim, s), 5000);
    place(sim, s, site, 10, 15);
    let stock = format!("{id}_Charge");
    tick(sim, 8999);
    assert_eq!(unit_charge(sim, s, site, &stock), 1);
    tick(sim, 1);
    assert_eq!(unit_charge(sim, s, site, &stock), 2);
    site
}

fn charged_strike(side: u32, name: &str) -> (Match, Symbols, EntityId) {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let sims = inputs.map(|input| {
        let (mut sim, symbols) = match_with(input, side, 10000, &[]);
        strategic_site(&mut sim, &symbols, name);
        sim
    });
    let mut m = Match { sims, frame: 0 };
    m.check();
    for (sim, workers) in m.sims.iter_mut().zip([1, 4, 8]) {
        assert!(sim.set_simulation_workers(workers));
        sim.set_presentation_enabled(workers == 4);
    }
    let site = unit(&m.sims[0], &s, name);
    (m, s, site)
}

fn fire(m: &mut Match, s: &Symbols, caster: engine_sim::AbilityCaster, ability: &str) {
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster,
        ability: s.ability(ability).unwrap(),
    }]);
    let sim = &m.sims[0];
    let cast = sim
        .cast_sessions(caster)
        .first()
        .unwrap_or_else(|| panic!("{:?}", sim.diagnostics()))
        .id;
    m.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster,
        cast,
        attempt: 0,
        stage: 0,
        target: AbilityTarget::Cell(CellCoord { x: 28, y: 22 }),
    }]);
}

#[test]
fn dominator_claims_survivors_after_damage_but_not_the_outer_ring() {
    let (mut m, s, site) = charged_strike(9, "YAPPET");
    m.step(&[
        spawn(&s, HouseId(1), "AMCV", 28, 22),
        spawn(&s, HouseId(1), "SMCV", 30, 22),
    ]);
    let enemy = |name: &str| {
        m.sims[0]
            .entities()
            .find(|&e| m.sims[0].template(e) == s.template(name))
            .unwrap()
    };
    let near = enemy("AMCV");
    let far = enemy("SMCV");
    fire(&mut m, &s, site.into(), "PsychicDominatorSpecial");
    assert_eq!(
        unit_charge(&m.sims[0], &s, site, "YAPPET_Charge"),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    assert!(m.sims[0].has_tag(
        ScopeTarget::Global,
        s.tag("Superweapon_PsychicBusy").unwrap()
    ));
    m.until(m.frame + 12);
    assert_eq!(m.sims[0].owner(near), Some(HouseId(1)));
    m.step(&[]);
    assert_eq!(
        m.sims[0].owner(near),
        Some(PLAYER),
        "{:?}",
        m.sims[0].diagnostics()
    );
    assert_eq!(m.sims[0].owner(far), Some(HouseId(1)));
    m.until(m.frame + 47);
    assert!(!m.sims[0].has_tag(
        ScopeTarget::Global,
        s.tag("Superweapon_PsychicBusy").unwrap()
    ));
    assert!(find(&m.sims[0], &s, "Superweapon_DominatorRing").is_empty());
}

#[test]
fn weather_has_separate_warning_activity_and_cloud_drain() {
    let (mut m, s, site) = charged_strike(0, "GAWEAT");
    m.step(&[spawn(&s, PLAYER, "AMCV", 28, 22)]);
    let target = unit(&m.sims[0], &s, "AMCV");
    let hp = m.sims[0].health(target).unwrap().0;
    fire(&mut m, &s, site.into(), "LightningStormSpecial");
    assert_eq!(
        unit_charge(&m.sims[0], &s, site, "GAWEAT_Charge"),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    let tag = |world: &Sim, name: &str| world.has_tag(ScopeTarget::Global, s.tag(name).unwrap());
    assert!(tag(&m.sims[0], "Superweapon_WeatherBusy"));
    m.until(m.frame + 249);
    assert!(find(&m.sims[0], &s, "Superweapon_StormCloud").is_empty());
    assert!(!tag(&m.sims[0], "Superweapon_RadarBlackout"));
    m.step(&[]);
    assert!(
        tag(&m.sims[0], "Superweapon_RadarBlackout"),
        "{:?}",
        m.sims[0].diagnostics()
    );
    let mut first = Vec::new();
    for dt in 250..431 {
        if first.len() < 6 {
            for e in find(&m.sims[0], &s, "Superweapon_StormCloud") {
                if !first.iter().any(|&(id, _, _)| id == e) {
                    first.push((e, dt, m.sims[0].position(e).unwrap().cell_floor()));
                }
            }
        }
        if dt > 250 && dt % 5 == 0 {
            let cells: Vec<_> = find(&m.sims[0], &s, "Superweapon_StormCloud")
                .into_iter()
                .map(|id| m.sims[0].position(id).unwrap().cell_floor())
                .collect();
            let center = CellCoord { x: 28, y: 22 };
            let expected = (dt / 10 - 25).min(6);
            assert_eq!(
                cells.iter().filter(|&&p| p == center).count() as u64,
                expected
            );
            for (i, a) in cells.iter().enumerate() {
                for b in &cells[..i] {
                    if *a != center || *b != center {
                        assert!(
                            a.x.abs_diff(b.x) + a.y.abs_diff(b.y) >= 3,
                            "{dt}: {cells:?}"
                        );
                    }
                }
            }
        }
        if dt == 279 {
            assert_eq!(m.sims[0].health(target).unwrap().0, hp);
        }
        if dt == 285 {
            let pulse = s.template("Superweapon_StormBolt").unwrap();
            for (idx, sim) in m.sims.iter().enumerate() {
                let emitted=sim.presentation_events().iter().filter(|e|matches!(e,engine_sim::PresentationEvent::Emitted{template,..} if *template==pulse)).count();
                assert_eq!(emitted, usize::from(idx == 1));
            }
        }
        if dt == 290 {
            assert!(
                m.sims[0].health(target).is_none_or(|(v, _)| v <= hp - 250),
                "{:?} {:?}",
                first,
                m.sims[0].diagnostics()
            );
        }
        m.step(&[]);
    }
    assert_eq!(
        first
            .iter()
            .map(|(_, dt, c)| (*dt, c.x, c.y))
            .collect::<Vec<_>>(),
        [
            (255, 26, 27),
            (260, 24, 17),
            (260, 28, 22),
            (265, 32, 24),
            (270, 28, 22),
            (270, 29, 27)
        ]
    );
    assert!(!tag(&m.sims[0], "Superweapon_RadarBlackout"));
    assert!(tag(&m.sims[0], "Superweapon_WeatherBusy"));
    m.until(m.frame + 59);
    assert!(!tag(&m.sims[0], "Superweapon_WeatherBusy"));
    for name in [
        "Superweapon_StormOrigin",
        "Superweapon_StormCloud",
        "Superweapon_StormBolt",
    ] {
        assert!(find(&m.sims[0], &s, name).is_empty());
    }
}

#[test]
fn silo_launch_survives_loss_of_its_source_and_hits_once() {
    let (mut m, s, site) = charged_strike(5, "NAMISL");
    let enemy = HouseId(1);
    m.step(&[
        spawn(&s, PLAYER, "AMCV", 28, 22),
        spawn(&s, enemy, "NAPSIS_OnMap", 16, 22),
        Command::AddCounter {
            target: ScopeTarget::House(enemy),
            counter: s.counter("Power_Supply").unwrap(),
            delta: 200,
        },
    ]);
    let goal = Some(CellCoord { x: 28, y: 22 });
    m.warning_at(enemy, None);
    let target = unit(&m.sims[0], &s, "AMCV");
    let hp = m.sims[0].health(target).unwrap().0;
    fire(&mut m, &s, site.into(), "NukeSpecial");
    assert!(m.sims[0].broadcast_activations(enemy).next().is_none());
    for viewer in [PLAYER, enemy] {
        assert!(
            m.sims[1]
                .broadcast_activations(viewer)
                .eq([s.ability("NukeSpecial").unwrap()])
        );
    }
    assert!(
        m.sims[1]
            .broadcast_activations(HouseId(31))
            .next()
            .is_none()
    );
    assert_eq!(find(&m.sims[0], &s, "Superweapon_NukeTargetSiren").len(), 1);
    assert_eq!(
        unit_charge(&m.sims[0], &s, site, "NAMISL_Charge"),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    let ascent = unit(&m.sims[0], &s, "Superweapon_NuclearAscent");
    m.warning_at(enemy, goal);
    m.warning_at(PLAYER, None);
    let origin = m.sims[0].position(ascent).unwrap();
    let silo = m.sims[0].position(site).unwrap();
    assert_eq!(origin.x.to_bits() - silo.x.to_bits(), 375 << 24);
    assert_eq!(origin.y.to_bits() - silo.y.to_bits(), 375 << 24);
    m.step(&[Command::Despawn { entity: site }]);
    assert!(m.sims[1].broadcast_activations(enemy).next().is_none());
    m.warning_at(enemy, goal);
    let power = |delta| Command::AddCounter {
        target: ScopeTarget::House(enemy),
        counter: s.counter("Match_GridOutage").unwrap(),
        delta,
    };
    m.step(&[power(1)]);
    m.warning_at(enemy, None);
    m.step(&[power(-1)]);
    m.warning_at(enemy, goal);
    m.until(m.frame + 185);
    assert_eq!(m.sims[0].position(ascent), Some(origin));
    assert!(m.sims[0].projectile_altitude(ascent).unwrap() > SimFixed::from_int(75));
    assert!(find(&m.sims[0], &s, "Superweapon_NuclearPayload").is_empty());
    m.until(m.frame + 2);
    assert!(
        m.sims[0].position(ascent).is_none(),
        "{:?}",
        m.sims[0].diagnostics()
    );
    let missile = unit(&m.sims[0], &s, "Superweapon_NuclearPayload");
    m.warning_at(enemy, goal);
    let aim = m.sims[0].position(target).unwrap().cell_floor();
    assert_eq!(m.sims[0].position(missile).unwrap().cell_floor(), aim);
    assert!(m.sims[0].projectile_altitude(missile).unwrap() >= SimFixed::from_int(78));
    m.until(m.frame + 810);
    m.warning_at(enemy, goal);
    assert_eq!(m.sims[0].position(missile).unwrap().cell_floor(), aim);
    assert_eq!(m.sims[0].health(target).unwrap().0, hp);
    m.until(m.frame + 2);
    assert!(
        m.sims[0].position(missile).is_none(),
        "{:?}",
        m.sims[0].diagnostics()
    );
    assert_eq!(
        find(&m.sims[0], &s, "Superweapon_NukeBall").len(),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    m.warning_at(enemy, None);
    assert_eq!(find(&m.sims[0], &s, "Superweapon_NuclearFlash").len(), 1);
    assert!(find(&m.sims[0], &s, "Superweapon_NuclearMushroom").is_empty());
    assert_eq!(m.sims[0].health(target).unwrap().0, hp);
    let mut burst = None;
    for _ in 0..25 {
        m.step(&[]);
        if !find(&m.sims[0], &s, "Superweapon_NuclearMushroom").is_empty() {
            burst = Some(m.frame);
            break;
        }
    }
    let burst = burst.expect("nuke burst after NUKEBALL");
    assert!(find(&m.sims[0], &s, "Superweapon_NukeBall").is_empty());
    assert_eq!(
        find(&m.sims[0], &s, "Superweapon_NuclearFlash").len(),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    assert_eq!(
        find(&m.sims[0], &s, "Superweapon_NuclearMushroom").len(),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    assert_eq!(
        m.sims[0].counter(
            ScopeTarget::Global,
            s.counter("Superweapon_FlashCount").unwrap()
        ),
        Some(1)
    );
    assert_eq!(
        m.sims[0].counter(
            ScopeTarget::Global,
            s.counter("Superweapon_NukeFlashPhase").unwrap()
        ),
        Some(21)
    );
    assert!(m.sims[0].health(target).is_none_or(|(v, _)| v <= hp - 600));
    let field = engine_schema::CellFieldId(
        s.iter()
            .find(|i| i.kind == RuleKind::CellField && i.name == "Field_Radiation")
            .unwrap()
            .id,
    );
    {
        let world = &m.sims[0];
        assert_eq!(world.active_field_sites(), 1);
        assert_eq!(world.field_level(aim, field), 500);
        let edge = CellCoord {
            x: aim.x + 10,
            ..aim
        };
        let outside = CellCoord {
            x: aim.x + 11,
            ..aim
        };
        assert!((1..500).contains(&world.field_level(edge, field)));
        assert_eq!(world.field_level(outside, field), 0);
    }
    m.until(burst + 24);
    assert_eq!(
        find(&m.sims[0], &s, "Superweapon_NuclearFlash").len(),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    m.until(burst + 25);
    assert!(find(&m.sims[0], &s, "Superweapon_NuclearFlash").is_empty());
    assert_eq!(
        m.sims[0].counter(
            ScopeTarget::Global,
            s.counter("Superweapon_FlashCount").unwrap()
        ),
        Some(0)
    );
    assert_eq!(
        m.sims[0].counter(
            ScopeTarget::Global,
            s.counter("Superweapon_NukeFlashPhase").unwrap()
        ),
        Some(0)
    );
    assert_eq!(
        find(&m.sims[0], &s, "Superweapon_NuclearMushroom").len(),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    m.until(burst + 77);
    assert_eq!(
        find(&m.sims[0], &s, "Superweapon_NuclearMushroom").len(),
        1,
        "{:?}",
        m.sims[0].diagnostics()
    );
    m.until(burst + 78);
    assert!(find(&m.sims[0], &s, "Superweapon_NuclearMushroom").is_empty());
    m.until(burst + 91);
    assert_eq!(m.sims[0].field_level(aim, field), 400);
    m.until(burst + 500);
    assert_eq!(m.sims[0].active_field_sites(), 0);
    assert_eq!(m.sims[0].field_level(aim, field), 0);
}

#[test]
fn nuke_clears_every_faction_wall_in_the_blast_and_spares_far_walls() {
    let (mut m, s, site) = charged_strike(5, "NAMISL");
    m.step(&[spawn(&s, PLAYER, "AMCV", 15, 15)]);
    let target = unit(&m.sims[0], &s, "AMCV");
    let aim = m.sims[0].position(target).unwrap().cell_floor();
    let place_wall = |m: &mut Match, name: &str, cell: CellCoord| -> EntityId {
        m.step(&[spawn(&s, PLAYER, name, cell.x, cell.y)]);
        let id = find(&m.sims[0], &s, name)
            .into_iter()
            .find(|&e| m.sims[0].position(e).unwrap().cell_floor() == cell)
            .unwrap_or_else(|| panic!("missing {name} at {cell:?}"));
        m.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: id.into(),
            ability: s.ability("Ability_PlaceBuilding").unwrap(),
        }]);
        m.place(id);
        assert_eq!(
            m.sims[0].is_blueprint_pending(id),
            Some(false),
            "{name} at {cell:?}: {:?}",
            m.sims[0].diagnostics()
        );
        id
    };
    let allied = place_wall(
        &mut m,
        "GAWALL",
        CellCoord {
            x: aim.x - 2,
            ..aim
        },
    );
    let soviet = place_wall(
        &mut m,
        "NAWALL",
        CellCoord {
            x: aim.x,
            y: aim.y - 2,
        },
    );
    let yuri = place_wall(
        &mut m,
        "GAFWLL",
        CellCoord {
            x: aim.x + 2,
            ..aim
        },
    );
    let far = place_wall(
        &mut m,
        "GAWALL",
        CellCoord {
            x: aim.x - 11,
            ..aim
        },
    );
    for &wall in &[allied, soviet, yuri, far] {
        assert_eq!(m.sims[0].health(wall), Some((300, 300)));
        assert!(m.sims[0].has_tag(ScopeTarget::Entity(wall), s.tag("Combat_Unit").unwrap()));
    }
    assert!(m.sims[0].has_tag(ScopeTarget::Entity(allied), s.tag("GAWALL").unwrap()));
    assert!(m.sims[0].has_tag(ScopeTarget::Entity(soviet), s.tag("NAWALL").unwrap()));
    assert!(m.sims[0].has_tag(ScopeTarget::Entity(yuri), s.tag("GAFWLL").unwrap()));
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: site.into(),
        ability: s.ability("NukeSpecial").unwrap(),
    }]);
    let cast = m.sims[0]
        .cast_sessions(site)
        .first()
        .unwrap_or_else(|| panic!("{:?}", m.sims[0].diagnostics()))
        .id;
    m.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster: site.into(),
        cast,
        attempt: 0,
        stage: 0,
        target: AbilityTarget::Cell(aim),
    }]);
    m.step(&[Command::Despawn { entity: site }]);
    m.until(m.frame + 187);
    m.until(m.frame + 2);
    let missile = unit(&m.sims[0], &s, "Superweapon_NuclearPayload");
    m.until(m.frame + 810);
    m.until(m.frame + 2);
    assert!(
        m.sims[0].position(missile).is_none(),
        "{:?}",
        m.sims[0].diagnostics()
    );
    assert_eq!(find(&m.sims[0], &s, "Superweapon_NukeBall").len(), 1);
    assert_eq!(find(&m.sims[0], &s, "Superweapon_NuclearFlash").len(), 1);
    assert!(find(&m.sims[0], &s, "Superweapon_NuclearMushroom").is_empty());
    for &wall in &[allied, soviet, yuri] {
        assert_eq!(
            m.sims[0].health(wall),
            Some((300, 300)),
            "wall {wall:?} damaged before NUKEBALL ended"
        );
    }
    for _ in 0..25 {
        m.step(&[]);
        if find(&m.sims[0], &s, "Superweapon_NukeBall").is_empty() {
            break;
        }
    }
    assert_eq!(find(&m.sims[0], &s, "Superweapon_NukeBall").len(), 0);
    assert_eq!(find(&m.sims[0], &s, "Superweapon_NuclearFlash").len(), 1);
    assert_eq!(find(&m.sims[0], &s, "Superweapon_NuclearMushroom").len(), 1);
    // Retail NUKE is WallAbsoluteDestroyer: the 8% Concrete blast hit alone
    // (at most 48) leaves a 300 HP wall standing, so removal is absolute.
    for &wall in &[allied, soviet, yuri] {
        assert!(
            m.sims[0].health(wall).is_none(),
            "wall {wall:?} survived: {:?} {:?}",
            m.sims[0].health(wall),
            m.sims[0].diagnostics()
        );
    }
    assert_eq!(m.sims[0].health(far), Some((300, 300)));
}
