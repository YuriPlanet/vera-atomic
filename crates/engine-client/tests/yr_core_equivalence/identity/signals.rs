// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A detector publishes graphics independently of normal vision and input.
use super::*;
use engine_sim::ObservedIntent;

impl Match {
    fn contacts(&self, observer: HouseId) -> Vec<ObservedIntent> {
        let all = self.sims.each_ref().map(|sim| {
            let hash = sim.state_hash();
            let mut out = Vec::new();
            let mut work = 65536;
            sim.visit_render_entities(|view| {
                if let Some(grant) = view.observed_intent(observer, &mut work).unwrap() {
                    out.push(grant);
                }
            });
            assert_eq!(hash, sim.state_hash());
            out
        });
        assert_eq!(all[0], all[1]);
        assert_eq!(all[1], all[2]);
        all.into_iter().next().unwrap()
    }

    pub(crate) fn warning_at(&self, observer: HouseId, target: Option<CellCoord>) {
        let signals = self.contacts(observer);
        let warnings = signals
            .iter()
            .filter_map(|signal| match signal {
                ObservedIntent::Impact { end } => Some(end.position.cell_floor()),
                ObservedIntent::Orders { .. } => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(warnings, target.as_slice(), "frame {}", self.frame);
    }
}

fn orders(actor: EntityId, x: i32, append: bool) -> Command {
    Command::Move {
        house: BLUE,
        entities: vec![actor],
        target: CellCoord { x, y: 6 },
        append,
    }
}

fn check_line(game: &Match, id: EntityId, x: i32) {
    let contacts = game.contacts(RED);
    let [ObservedIntent::Orders { origin, end, owner }] = contacts.as_slice() else {
        panic!("expected one line at {}: {:?}", game.frame, contacts)
    };
    assert_eq!(*owner, BLUE);
    assert_eq!(Some(origin.position), game.sims[0].position(id));
    assert_eq!(end.position.cell_floor(), CellCoord { x, y: 6 });
}

#[test]
fn only_the_last_order_and_only_the_receiving_house_get_the_grant() {
    let (mut game, s) = session();
    game.step(&[
        spawn(&s, RED, "NAPSIS_OnMap", 9, 5),
        counter(&s, "Power_Supply", 200),
        spawn(&s, BLUE, "AMCV", 30, 6),
        spawn(&s, THIRD, "SMCV", 30, 29),
    ]);
    let sensor = actor(&game, &s, "NAPSIS_OnMap");
    let unit = actor(&game, &s, "AMCV");
    game.step(&[orders(unit, 27, false)]);
    assert!(game.contacts(RED).is_empty());
    game.step(&[orders(unit, 24, true)]);
    check_line(&game, unit, 24);
    assert!(!view(&game, RED, unit).visible);
    assert!(game.contacts(BLUE).is_empty() && game.contacts(THIRD).is_empty());
    assert_eq!(
        game.sims[0].fog_at(RED, CellCoord { x: 24, y: 6 }),
        Some(FogCell::Unexplored)
    );
    game.sims[0].visit_render_entities(|v| {
        if v.entity == unit {
            assert_eq!(
                v.observed_intent(RED, &mut 0),
                Err(engine_sim::VisibilityError::BudgetExceeded)
            );
        }
    });
    game.step(&[orders(unit, 25, true)]);
    assert!(
        game.contacts(RED).is_empty(),
        "earlier covered waypoint leaked"
    );
    game.step(&[orders(unit, 23, false)]);
    check_line(&game, unit, 23);
    request(&mut game, &s, sensor, "Structure_TogglePower");
    assert!(game.contacts(RED).is_empty());
    request(&mut game, &s, sensor, "Structure_TogglePower");
    check_line(&game, unit, 23);
    game.step(&[counter(&s, "Match_GridOutage", 1)]);
    assert!(game.contacts(RED).is_empty());
    game.step(&[counter(&s, "Match_GridOutage", -1)]);
    check_line(&game, unit, 23);
    game.step(&[Command::SetAlliance {
        house: BLUE,
        alliance: 5,
    }]);
    assert!(game.contacts(RED).is_empty());
    game.step(&[Command::SetAlliance {
        house: BLUE,
        alliance: 0,
    }]);
    check_line(&game, unit, 23);
    game.step(&[Command::Despawn { entity: sensor }]);
    assert!(game.contacts(RED).is_empty());
    game.step(&[spawn(&s, RED, "NAPSIS", 9, 5)]);
    assert!(
        game.contacts(RED).is_empty(),
        "unplaced generator granted an order"
    );
}

#[test]
fn a_covered_attack_exposes_neither_the_attacker_nor_a_disguised_mover() {
    let (mut game, s) = session();
    game.step(&[
        spawn(&s, RED, "NAPSIS_OnMap", 9, 5),
        counter(&s, "Power_Supply", 200),
        spawn(&s, BLUE, "HTNK", 28, 6),
        spawn(&s, BLUE, "SPY", 30, 8),
    ]);
    let unit = actor(&game, &s, "HTNK");
    let spy = actor(&game, &s, "SPY");
    game.step(&[
        orders(spy, 20, false),
        Command::ForceAttack {
            house: BLUE,
            entities: vec![unit],
            target: AbilityTarget::Cell(CellCoord { x: 23, y: 6 }),
        },
    ]);
    check_line(&game, unit, 23);
    assert!(!view(&game, RED, unit).visible && !view(&game, RED, spy).visible);
    game.step(&[Command::Stop {
        house: BLUE,
        entities: vec![unit],
    }]);
    assert!(game.contacts(RED).is_empty());
    game.step(&[orders(unit, 21, false)]);
    check_line(&game, unit, 21);
    game.step(&[
        Command::Despawn { entity: unit },
        spawn(&s, BLUE, "HTNK", 28, 6),
    ]);
    assert!(game.contacts(RED).is_empty());
}
