// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn defuse_requires_a_current_detector_not_just_an_owned_target() {
    for mode in [None, Some(engine_schema::FogMode::ShroudAndFog)] {
        let paths = inputs();
        let s = paths[0].symbols.clone();
        let m = Match {
            sims: paths.map(|input| new_match_with_fog(input, mode)),
            frame: 0,
        };
        exercise_defuse(m, s);
    }
}

#[test]
fn explored_ground_authorizes_new_targets_only_under_classic_shroud() {
    for mode in [None, Some(engine_schema::FogMode::ShroudAndFog)] {
        let paths = inputs();
        let s = paths[0].symbols.clone();
        let mut m = Match {
            sims: paths.map(|input| new_match_with_fog(input, mode)),
            frame: 0,
        };
        m.step(&[
            spawn(&s, PLAYER, "AMCV", 19, 12),
            spawn(&s, PLAYER, "SMCV", 3, 2),
            spawn(&s, PLAYER, "MTNK", 2, 2),
        ]);
        let scout = actor(&m, &s, "AMCV");
        let shooter = actor(&m, &s, "MTNK");
        m.step(&[Command::Despawn { entity: scout }]);
        m.step(&[spawn(&s, OTHER, "HTNK", 19, 12)]);
        let target = actor(&m, &s, "HTNK");
        for sim in &m.sims {
            let exposed = mode.is_none();
            assert_eq!(sim.visible_to(PLAYER, target, &mut 1000), Ok(exposed));
            assert_eq!(
                sim.manual_attack_permitted(PLAYER, shooter, target, &mut 1000),
                Ok(exposed)
            );
            assert_eq!(sim.visible_to(HouseId(2), target, &mut 1000), Ok(false));
        }
        m.step(&[spawn(&s, PLAYER, "AMCV", 18, 12)]);
        for sim in &m.sims {
            assert_eq!(sim.visible_to(PLAYER, target, &mut 1000), Ok(true));
        }
    }
}

fn exercise_defuse(mut m: Match, s: Symbols) {
    m.step(&[
        spawn(&s, PLAYER, "IVAN", 10, 12),
        spawn(&s, PLAYER, "AMCV", 7, 12),
        spawn(&s, OTHER, "NACNST", 11, 11),
        spawn(&s, OTHER, "ENGINEER", 21, 12),
    ]);
    let bomber = actor(&m, &s, "IVAN");
    let yard = actor(&m, &s, "NACNST");
    let technician = actor(&m, &s, "ENGINEER");
    plant(&mut m, &s, bomber, yard);
    let defuse = s.ability("Engineer_Defuse").unwrap();
    let mark = engine_schema::StatusId(
        s.iter()
            .find(|entry| entry.kind == RuleKind::Status && entry.name == "State_IvanBomb")
            .unwrap()
            .id,
    );
    let third = HouseId(2);
    let observed = |sim: &Sim, house| sim.status_visible_to(Some(house), yard, mark);
    let request = Command::RequestAbility {
        house: OTHER,
        caster: technician.into(),
        ability: defuse,
    };
    let select = |m: &Match| Command::SelectAbilityTarget {
        house: OTHER,
        caster: technician.into(),
        cast: m.sims[0].cast_sessions(technician)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(yard),
    };
    for sim in &m.sims {
        assert_ne!(sim.context_cast(OTHER, technician, yard), Some(defuse));
        assert!(observed(sim, PLAYER));
        assert!(!observed(sim, OTHER));
    }
    m.step(&[
        Command::Despawn { entity: bomber },
        spawn(&s, third, "YENGINEER", 12, 10),
    ]);
    let outsider = actor(&m, &s, "YENGINEER");
    for sim in &m.sims {
        assert!(
            observed(sim, PLAYER),
            "grant survives removal with continuing sight"
        );
        assert!(observed(sim, third));
        assert_ne!(sim.context_cast(third, outsider, yard), Some(defuse));
    }
    m.step(&[Command::SetAlliance {
        house: third,
        alliance: 5,
    }]);
    for sim in &m.sims {
        assert!(observed(sim, third));
        assert!(
            !observed(sim, OTHER),
            "allied technicians cannot disclose the timer"
        );
        assert_ne!(sim.context_cast(third, outsider, yard), Some(defuse));
    }
    let start = m.sims[0].position(technician);
    m.step(std::slice::from_ref(&request));
    m.step(&[select(&m)]);
    m.until(m.frame + 6);
    assert!(m.sims[0].cast_sessions(technician).is_empty());
    assert_eq!(m.sims[0].position(technician), start);
    assert!(armed(&m.sims[0], &s, yard));
    m.step(&[spawn(&s, OTHER, "SENGINEER", 14, 10)]);
    let witness = actor(&m, &s, "SENGINEER");
    for sim in &m.sims {
        assert!(observed(sim, OTHER));
        assert_eq!(sim.context_cast(OTHER, technician, yard), Some(defuse));
    }
    m.step(&[request]);
    m.step(&[select(&m)]);
    assert!(!m.sims[0].cast_sessions(technician).is_empty());
    m.step(&[Command::Despawn { entity: witness }]);
    m.until(m.frame + 80);
    for sim in &m.sims {
        assert!(sim.cast_sessions(technician).is_empty());
        assert!(
            armed(sim, &s, yard),
            "removing the detector cancels the stale approach"
        );
    }
}
