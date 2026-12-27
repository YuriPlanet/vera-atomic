// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One damage source, identical before/after boundary checks on all three inputs.
use super::*;
use engine_schema::ModifierKind::MoveSpeed;

const NORMAL: i64 = 1 << 32;
const HURT: i64 = NORMAL * 4 / 5;

#[test]
fn drive_ship_and_prone_rates_follow_committed_health_and_stack_with_rank() {
    let inputs = overlays::compile_scenario(IniLayer {
        name: "testing/pace.ini",
        text: concat!(
            include_str!("../../scenarios/skirmish-pack/testing/boarding-contact.ini"),
            "\n",
            include_str!("../../scenarios/skirmish-pack/testing/pace.ini")
        ),
    });
    let s = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(|input| naval::coast_input(0, input).0),
        frame: 1,
    };
    m.sims[1].set_presentation_enabled(true);
    m.step(&[
        spawn(&s, PLAYER, "HTNK", 4, 3),
        spawn(&s, PLAYER, "DEST", 28, 4),
        spawn(&s, PLAYER, "CMIN", 8, 7),
        spawn(&s, PLAYER, "ZEP", 12, 11),
        spawn(&s, PLAYER, "LCRF", 31, 12),
        spawn(&s, PLAYER, "IVAN", 2, 20),
        spawn(&s, PLAYER, "YURI", 4, 20),
        spawn(&s, PLAYER, "YURIPR", 6, 20),
        spawn(&s, PLAYER, "FLAKT", 8, 20),
        spawn(&s, PLAYER, "DESO", 10, 20),
    ]);
    let vehicles = ["HTNK", "DEST", "CMIN", "ZEP", "LCRF"];
    let infantry = ["IVAN", "YURI", "YURIPR", "FLAKT", "DESO"];
    let id = |m: &Match, name| unit(&m.sims[0], &s, name);
    let impact = |m: &Match, name, delta| Command::AddCounter {
        target: ScopeTarget::Entity(id(m, name)),
        counter: s.counter("Test_ContactRound").unwrap(),
        delta,
    };
    let speed = |m: &Match, name| m.sims[0].modifier_factor(id(m, name), MoveSpeed).unwrap();
    let mut commands = Vec::new();
    let mut cross = Vec::new();
    for name in vehicles {
        let (hp, full) = m.sims[0].health(id(&m, name)).unwrap();
        assert_eq!(hp, full);
        let hit = full / 2 - 1;
        commands.push(impact(&m, name, hit));
        cross.push(impact(&m, name, 1 - hit));
    }
    for name in infantry {
        assert_eq!(speed(&m, name), NORMAL);
        commands.push(impact(&m, name, 1));
    }
    m.step(&commands);
    for name in vehicles {
        let (hp, full) = m.sims[0].health(id(&m, name)).unwrap();
        assert_eq!(hp, full / 2 + 1, "{name}");
        assert_eq!(speed(&m, name), NORMAL, "{name}");
    }
    for name in infantry {
        let prone = !matches!(name, "FLAKT" | "DESO");
        assert_eq!(
            m.sims[0].has_tag(
                ScopeTarget::Entity(id(&m, name)),
                s.tag("Rank_Prone").unwrap()
            ),
            prone,
            "{name}"
        );
        assert_eq!(speed(&m, name), if prone { HURT } else { NORMAL }, "{name}");
    }
    m.step(&cross);
    // One snapshot per status-validation phase. A later damage root is visible next frame.
    m.step(&[]);
    for name in vehicles {
        let (hp, full) = m.sims[0].health(id(&m, name)).unwrap();
        assert_eq!(hp, full / 2, "{name}");
        assert_eq!(
            speed(&m, name),
            if matches!(name, "ZEP" | "LCRF") {
                NORMAL
            } else {
                HURT
            },
            "{name}"
        );
    }
    let tank = id(&m, "HTNK");
    let current = m.sims[0]
        .counter(
            ScopeTarget::Entity(tank),
            s.counter("Economy_StandardPrice").unwrap(),
        )
        .unwrap();
    m.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(tank),
        counter: s.counter("Rank_Experience").unwrap(),
        delta: 3 * current,
    }]);
    let stacked = (i128::from(HURT) * i128::from(NORMAL * 6 / 5)) >> 32;
    assert_eq!(i128::from(speed(&m, "HTNK")), stacked);
    m.until(65);
    for name in infantry {
        assert_eq!(speed(&m, name), NORMAL, "{name}");
    }
}
