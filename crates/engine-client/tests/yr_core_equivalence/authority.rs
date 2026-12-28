// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Public sight, hidden requests, target access and interruption at the real facility.
use super::*;
use engine_sim::FogCell;

const RIVAL: HouseId = HouseId(1);

fn scenario() -> (Match, Symbols) {
    static PATHS: std::sync::OnceLock<[Compilation; 3]> = std::sync::OnceLock::new();
    let paths = PATHS
        .get_or_init(|| {
            overlays::compile_scenario(IniLayer {
                name: "testing/protection.ini",
                text: include_str!("../../scenarios/skirmish-pack/testing/protection.ini"),
            })
        })
        .clone();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    m.sims[0].set_presentation_enabled(true);
    m.step(&[
        spawn(&s, PLAYER, "AMCV", 11, 11),
        spawn(&s, RIVAL, "PCV", 29, 29),
    ]);
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: unit(&m.sims[0], &s, "AMCV").into(),
        ability: s.ability("AMCV_Deploy").unwrap(),
    }]);
    (m, s)
}

fn build_here(m: &mut Match, s: &Symbols, template: &str) -> EntityId {
    m.step(&[spawn(s, PLAYER, template, 15, 10)]);
    let site = unit(&m.sims[0], s, template);
    assert!(m.sims[0].site_announcements(RIVAL).next().is_none());
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: site.into(),
        ability: s.ability("Ability_PlaceBuilding").unwrap(),
    }]);
    m.place(site);
    assert_eq!(m.sims[0].is_blueprint_pending(site), Some(false));
    site
}

fn actor(sim: &Sim, s: &Symbols, name: &str) -> EntityId {
    sim.entities()
        .find(|&id| sim.template(id) == s.template(name) && sim.owner(id) == Some(RIVAL))
        .unwrap()
}

fn preview(
    m: &Match,
    s: &Symbols,
    name: &str,
    target: EntityId,
) -> Option<engine_schema::AbilityId> {
    let sim = &m.sims[0];
    sim.preview_order_weapon(
        RIVAL,
        actor(sim, s, name),
        AbilityTarget::Entity(target),
        false,
    )
    .map(|a| a.0)
}

fn protection(m: &Match, s: &Symbols, site: EntityId, n: &str) -> Option<u64> {
    let id = s
        .iter()
        .find(|x| x.kind == RuleKind::Status && x.name == n)
        .unwrap()
        .id;
    m.sims[0]
        .observe_status_remaining(site, engine_schema::StatusId(id))
        .map(|p| p.0)
}

#[test]
fn two_grants_replace_duration_and_exclude_intrusion_sabotage_and_control() {
    let (mut m, s) = scenario();
    let site = build_here(&mut m, &s, "GAWEAP");
    assert!(m.sims[0].site_announcements(RIVAL).next().is_none());
    let action = |m: &Match, name| m.sims[0].context_cast(RIVAL, actor(&m.sims[0], &s, name), site);
    let check = |m: &Match, open: bool| {
        for (name, ability) in [
            ("ENGINEER", "Engineer_Capture"),
            ("SPY", "Ability_Infiltrate"),
            ("GHOST", "Ability_PlantC4"),
        ] {
            assert_eq!(
                action(m, name),
                if open { s.ability(ability) } else { None },
                "{name} at tick {}",
                m.frame
            );
        }
        for name in ["YURIPR", "CLEG"] {
            assert_eq!(
                preview(m, &s, name, site).is_some(),
                open,
                "{name} at tick {}",
                m.frame
            );
        }
    };
    m.step(&[spawn(&s, PLAYER, "Test_SendCurtain", 15, 10)]);
    assert_eq!(protection(&m, &s, site, "State_IronCurtain"), Some(750));
    m.until(m.frame + 150);
    m.step(&[spawn(&s, PLAYER, "Test_SendBarrier", 15, 10)]);
    assert_eq!(protection(&m, &s, site, "State_IronCurtain"), None);
    assert_eq!(protection(&m, &s, site, "State_ForceShield"), Some(500));
    m.until(m.frame + 498);
    m.step(&[
        spawn(&s, RIVAL, "ENGINEER", 20, 10),
        spawn(&s, RIVAL, "SPY", 20, 11),
        spawn(&s, RIVAL, "GHOST", 20, 12),
        spawn(&s, RIVAL, "CLEG", 20, 13),
        spawn(&s, RIVAL, "YURIPR", 20, 14),
    ]);
    check(&m, false);
    m.step(&[]);
    check(&m, true);
    m.step(&[spawn(&s, PLAYER, "Test_SendBarrier", 15, 10)]);
    m.step(&[spawn(&s, PLAYER, "Test_SendCurtain", 15, 10)]);
    assert_eq!(protection(&m, &s, site, "State_IronCurtain"), Some(750));
    assert_eq!(protection(&m, &s, site, "State_ForceShield"), None);
    check(&m, false);
}

#[test]
fn manual_control_respects_default_immunity_and_satellite_can_be_captured() {
    for name in ["GAOREP", "NAINDP", "NACLON", "GASPYSAT", "GAWEAP"] {
        let (mut m, s) = scenario();
        let site = build_here(&mut m, &s, name);
        m.step(&[
            spawn(&s, RIVAL, "YURIPR", 18, 9),
            spawn(&s, RIVAL, "ENGINEER", 20, 10),
        ]);
        assert_eq!(
            preview(&m, &s, "YURIPR", site).is_some(),
            name == "GAWEAP",
            "{name}"
        );
        let engineer = actor(&m.sims[0], &s, "ENGINEER");
        let entry = m.sims[0].context_cast(RIVAL, engineer, site);
        let capture = s.ability("Engineer_Capture").unwrap();
        assert_eq!(
            entry == Some(capture),
            matches!(name, "GASPYSAT" | "GAWEAP"),
            "{name}"
        );
        if name == "GASPYSAT" {
            m.step(&[Command::RequestAbility {
                house: RIVAL,
                caster: engineer.into(),
                ability: capture,
            }]);
            m.step(&[Command::SelectAbilityTarget {
                house: RIVAL,
                caster: engineer.into(),
                cast: m.sims[0].cast_sessions(engineer)[0].id,
                attempt: 0,
                stage: 0,
                target: AbilityTarget::Entity(site),
            }]);
            m.until(m.frame + 120);
            assert_eq!(m.sims[0].owner(site), Some(RIVAL));
            assert_eq!(m.sims[0].owner(engineer), None);
        }
    }
}

#[test]
fn public_site_alert_is_one_frame_and_visibility_follows_real_source() {
    let here = CellCoord { x: 15, y: 10 };
    for name in ["NAIRON", "GACSPH", "GAWEAT", "YAPPET", "YAGNTC", "NAMISL"] {
        let (mut m, s) = scenario();
        let viewer = HouseId(2);
        m.step(&[Command::SetAlliance {
            house: viewer,
            alliance: 0,
        }]);
        assert_eq!(m.sims[0].fog_at(RIVAL, here), Some(FogCell::Unexplored));
        let site = build_here(&mut m, &s, name);
        let sim = &m.sims[0];
        assert_eq!(sim.fog_at(RIVAL, here), Some(FogCell::Visible), "{name}");
        assert!(sim.site_announcements(PLAYER).next().is_none());
        assert!(sim.site_announcements(HouseId(31)).next().is_none());
        assert!(m.sims[1].site_announcements(RIVAL).next().is_none());
        for (player, allied) in [(RIVAL, false), (viewer, true)] {
            let mut visible = sim.site_announcements(player);
            let event = visible.next().unwrap();
            assert_eq!(event.allied, allied);
            assert_eq!(event.template, s.template(name).unwrap());
            assert_eq!(event.position.cell_floor(), here);
            assert!(visible.next().is_none());
        }
        m.step(&[]);
        assert!(m.sims[0].site_announcements(RIVAL).next().is_none());
        m.step(&[Command::Despawn { entity: site }]);
        assert_eq!(m.sims[0].fog_at(RIVAL, here), Some(FogCell::Visible));
    }
}

fn coast() -> (Match, Symbols) {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    (
        Match {
            sims: paths.map(|c| naval::coast_input(9, c).0),
            frame: 1,
        },
        s,
    )
}

#[test]
fn shore_weapon_needs_a_surfaced_contact_instead_of_permanent_hull_identity() {
    let (mut m, s) = coast();
    m.step(&[
        spawn(&s, PLAYER, "BSUB", 22, 12),
        spawn(&s, RIVAL, "HTNK", 18, 12),
    ]);
    let sub = unit(&m.sims[0], &s, "BSUB");
    assert!(preview(&m, &s, "HTNK", sub).is_none());
    m.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![sub],
        target: AbilityTarget::Cell(CellCoord { x: 10, y: 12 }),
    }]);
    assert!(!find(&m.sims[0], &s, "CMISL_Projectile").is_empty());
    assert_eq!(preview(&m, &s, "HTNK", sub), s.ability("120mm"));
    m.until(m.frame + 55);
    assert!(m.sims[0].is_alive(sub));
    assert!(preview(&m, &s, "HTNK", sub).is_none());
}

#[test]
fn area_claim_uses_the_live_layer_even_if_no_one_detects_the_hull() {
    let (mut m, s) = coast();
    m.step(&[spawn(&s, PLAYER, "Superweapon_DominatorOrigin", 20, 12)]);
    // Isolate the claim on the tick after the blast. Entries in the blast
    // are covered by the real charged strike in support::strategic.
    m.until(m.frame + 12);
    let units = [
        ("SUB", 20, 11),
        ("BSUB", 21, 11),
        ("DLPH", 20, 13),
        ("SQD", 21, 13),
        ("SHAD", 19, 11),
        ("HIND", 19, 12),
        ("JUMPJET", 19, 13),
    ];
    m.step(&units.map(|(name, x, y)| spawn(&s, RIVAL, name, x, y)));
    for (name, _, _) in units {
        let sim = &m.sims[0];
        let id = sim
            .entities()
            .find(|&id| sim.template(id) == s.template(name))
            .unwrap_or_else(|| panic!("missing {name}"));
        let expected = if matches!(name, "SQD" | "JUMPJET") {
            RIVAL
        } else {
            PLAYER
        };
        assert_eq!(
            sim.owner(id),
            Some(expected),
            "{name} {:?} {:?}",
            sim.spatial_pose(id),
            sim.diagnostics()
        );
    }
}
