// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
const FOE: HouseId = HouseId(1);

fn shot() -> (Match, Symbols) {
    let paths = overlays::compile_scenario(IniLayer {
        name: "contact-weapons.ini",
        text: include_str!("../../../scenarios/skirmish-pack/testing/contact-weapons.ini"),
    });
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    m.sims[1].set_presentation_enabled(true);
    m.step(&[spawn(&s, PLAYER, "Test_Emitter", 8, 8)]);
    (m, s)
}
fn activate(m: &mut Match, s: &Symbols, ability: &str, target: AbilityTarget) {
    let unit = unit(&m.sims[0], s, "Test_Emitter");
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: unit.into(),
        ability: s.ability(ability).unwrap(),
    }]);
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: unit.into(),
        cast: m.sims[0].cast_sessions(unit)[0].id,
        target,
    }]);
    assert!(m.sims[0].cast_sessions(unit).is_empty());
    assert!(m.sims[0].diagnostics().is_empty());
}
fn witness(s: &Symbols, house: HouseId, x: i32, y: i32) -> Command {
    spawn(s, house, "Test_ContactWitness", x, y)
}
fn all(m: &Match, s: &Symbols, name: &str) -> Vec<EntityId> {
    let template = s.template(name).unwrap();
    m.sims[0]
        .entities()
        .filter(|&e| m.sims[0].template(e) == Some(template))
        .collect()
}
fn hp(m: &Match, id: EntityId) -> i64 {
    m.sims[0].health(id).unwrap().0
}
#[test]
fn rail_contact_stops_at_aim_deduplicates_footprints_and_keeps_friendly_fire() {
    let (mut m, s) = shot();
    m.step(&[
        witness(&s, PLAYER, 9, 8),
        spawn(&s, FOE, "Test_Footprint", 10, 7),
        witness(&s, FOE, 12, 8),
        witness(&s, FOE, 13, 8),
        witness(&s, FOE, 10, 9),
        witness(&s, FOE, 7, 8),
    ]);
    let units = all(&m, &s, "Test_ContactWitness");
    let shooter = unit(&m.sims[0], &s, "Test_Emitter");
    let building = all(&m, &s, "Test_Footprint")[0];
    let health = |m: &Match| units.iter().map(|&id| hp(m, id)).collect::<Vec<_>>();
    activate(
        &mut m,
        &s,
        "Ability_LtRail",
        AbilityTarget::Entity(units[1]),
    );
    assert_eq!(health(&m), [450, 450, 600, 600, 600]);
    assert_eq!(hp(&m, building), 450);
    activate(
        &mut m,
        &s,
        "Ability_MechRailgun",
        AbilityTarget::Cell(CellCoord { x: 13, y: 8 }),
    );
    assert_eq!(health(&m), [250, 250, 400, 600, 600]);
    assert_eq!(hp(&m, building), 250);
    assert_eq!(hp(&m, shooter), 600);
}
#[test]
fn fire_contact_moves_with_the_carrier_and_stops_before_the_visual_tail() {
    let (mut m, s) = shot();
    m.step(&[
        witness(&s, PLAYER, 9, 8),
        witness(&s, FOE, 11, 8),
        witness(&s, FOE, 11, 9),
        witness(&s, FOE, 19, 8),
    ]);
    let units = all(&m, &s, "Test_ContactWitness");
    let shooter = unit(&m.sims[0], &s, "Test_Emitter");
    activate(
        &mut m,
        &s,
        "Ability_FireCarrier",
        AbilityTarget::Cell(CellCoord { x: 12, y: 8 }),
    );
    let carrier = unit(&m.sims[0], &s, "Test_FireStream");
    // Independent ground contacts, exact every-third-tick damage. No collateral cell.
    for age in 1..=110 {
        m.step(&[]);
        let charge = |from: i64| 600 - 12_i64 * ((age - from + 3) / 3).clamp(0, 3);
        assert_eq!(hp(&m, units[0]), charge(3), "friendly at t+{age}");
        assert_eq!(hp(&m, units[1]), charge(21), "enemy at t+{age}");
        if age == 94 {
            let pose = m.sims[0]
                .position(carrier)
                .expect("art continues after damage");
            assert_eq!(pose.cell_floor().x, 19);
        }
    }
    assert!(m.sims[0].diagnostics().is_empty());
    assert_eq!(hp(&m, shooter), 600);
    assert_eq!(hp(&m, units[2]), 600);
    assert_eq!(hp(&m, units[3]), 600);
    assert!(m.sims[0].position(carrier).is_none());
}
