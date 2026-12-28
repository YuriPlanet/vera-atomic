// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const ENEMY: HouseId = HouseId(1);
const ALLY: HouseId = HouseId(2);
const GOAL: CellCoord = CellCoord { x: 4, y: 2 };

fn lane(mover: &str, target: &str, house: HouseId) -> (Match, Symbols, EntityId, EntityId) {
    static PATHS: LazyLock<[Compilation; 3]> = LazyLock::new(|| {
        overlays::compile_scenario(IniLayer {
            name: "testing/protection.ini",
            text: include_str!("../../scenarios/skirmish-pack/testing/protection.ini"),
        })
    });
    let s = PATHS[0].symbols.clone();
    // The dead end prevents pre-scatter from changing an encounter into a miss.
    let cells = (0..5)
        .flat_map(|y| {
            (0..9).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        height: 0,
                        land_type: 0,
                        ramp: 0,
                        edges: 15,
                        blocked: y != 2 || x > GOAL.x,
                    },
                )
            })
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut game = Match {
        frame: 0,
        sims: PATHS.clone().map(|c| {
            Sim::try_new_on_map(
                c.rules,
                vec![
                    HouseSetup {
                        side: 0,
                        alliance: 0,
                    },
                    HouseSetup {
                        side: 1,
                        alliance: 1,
                    },
                    HouseSetup {
                        side: 1,
                        alliance: 0,
                    },
                ],
                map.clone(),
            )
            .unwrap()
        }),
    };
    game.sims[0].set_presentation_enabled(true);
    game.step(&[spawn(&s, PLAYER, mover, 1, 2)]);
    let actor = unit(&game.sims[0], &s, mover);
    game.step(&[spawn(&s, house, target, GOAL.x, GOAL.y)]);
    let victim = game.sims[0]
        .entities()
        .find(|&id| game.sims[0].owner(id) == Some(house))
        .unwrap();
    (game, s, actor, victim)
}

fn advance(game: &mut Match, mover: EntityId) {
    game.step(&[Command::Move {
        house: PLAYER,
        entities: vec![mover],
        target: GOAL,
        append: false,
    }]);
}

fn xp(game: &Match, s: &Symbols, mover: EntityId) -> i64 {
    game.sims[0]
        .counter(
            ScopeTarget::Entity(mover),
            s.counter("Rank_Experience").unwrap(),
        )
        .unwrap()
}

fn check_one_removal(game: &mut Match, mover: EntityId, victim: EntityId, until: usize) {
    let mut contacts = 0;
    while game.frame < until {
        game.step(&[]);
        for event in game.sims[0].presentation_events() {
            if let engine_sim::PresentationEvent::EntityDestroyed {
                entity,
                contact_source,
                ..
            } = event
                && *entity == victim
            {
                assert_eq!(*contact_source, Some(mover));
                contacts += 1;
            }
        }
    }
    assert_eq!(contacts, 1);
}

#[test]
fn curtain_preserves_life_lease_and_credit_until_a_fresh_contact() {
    let (mut game, s, mover, victim) = lane("HTNK", "E1", ENEMY);
    game.step(&[
        spawn(&s, ENEMY, "Test_SendCurtain", GOAL.x, GOAL.y),
        spawn(&s, PLAYER, "Test_SendCurtain", 1, 2),
    ]);
    let start = game.frame;
    let life = game.sims[0].health(victim);
    advance(&mut game, mover);
    while game.frame < start + 749 {
        game.step(&[]);
        let sim = &game.sims[0];
        assert_eq!(sim.health(victim), life, "frame {}", game.frame);
        assert_ne!(sim.position(mover).unwrap().cell_floor(), GOAL);
        assert_eq!(xp(&game, &s, mover), 0);
    }
    game.step(&[]);
    advance(&mut game, mover);
    game.until(start + 850);
    assert!(!game.sims[0].is_alive(victim));
    assert_eq!(game.sims[0].position(mover).unwrap().cell_floor(), GOAL);
    assert_eq!(xp(&game, &s, mover), 200);
}

#[test]
fn ordinary_contact_removes_one_enemy_and_earns_its_value_once() {
    let (mut game, s, mover, victim) = lane("HTNK", "E1", ENEMY);
    advance(&mut game, mover);
    check_one_removal(&mut game, mover, victim, 100);
    assert!(!game.sims[0].is_alive(victim));
    assert_eq!(game.sims[0].position(mover).unwrap().cell_floor(), GOAL);
    assert_eq!(xp(&game, &s, mover), 200);
}

#[test]
fn fortress_and_tank_at_same_xy_on_separate_surfaces_do_not_touch() {
    let paths = overlays::compile_scenario(IniLayer {
        name: "testing/bridge-watch.ini",
        text: include_str!("../../scenarios/skirmish-pack/testing/bridge-watch.ini"),
    });
    let s = paths[0].symbols.clone();
    let mut game = Match {
        frame: 0,
        sims: paths.map(new_match),
    };
    let goal = CellCoord { x: 24, y: 6 };
    let Command::Spawn { position, .. } = spawn(&s, ENEMY, "HTNK", goal.x, goal.y) else {
        unreachable!()
    };
    game.step(&[
        spawn(&s, PLAYER, "BFRT", 21, 6),
        Command::SpawnOnSurface {
            house: ENEMY,
            template: s.template("HTNK").unwrap(),
            position,
            surface_id: 7,
        },
    ]);
    let mover = unit(&game.sims[0], &s, "BFRT");
    let other = game.sims[0]
        .entities()
        .find(|&id| game.sims[0].template(id) == s.template("HTNK"))
        .unwrap();
    game.step(&[Command::Move {
        house: PLAYER,
        entities: vec![mover],
        target: goal,
        append: false,
    }]);
    game.until(100);
    for (id, surface) in [(mover, 0), (other, 7)] {
        let pose = game.sims[0].spatial_pose(id).unwrap();
        assert_eq!(pose.position.cell_floor(), goal);
        assert_eq!(pose.surface_id, surface);
    }
    assert_eq!(xp(&game, &s, mover), 0);
}

#[test]
fn fortress_crosses_an_enemy_tank_only_on_a_move_order() {
    let (mut game, s, mover, victim) = lane("BFRT", "HTNK", ENEMY);
    let initial = game.sims[0].position(mover);
    game.until(10);
    assert_eq!(game.sims[0].position(mover), initial);
    assert!(game.sims[0].is_alive(victim));
    advance(&mut game, mover);
    check_one_removal(&mut game, mover, victim, 110);
    assert!(!game.sims[0].is_alive(victim));
    assert_eq!(game.sims[0].position(mover).unwrap().cell_floor(), GOAL);
    assert_eq!(xp(&game, &s, mover), 900);
}

#[test]
fn fortress_respects_allies_resistance_and_curtain() {
    for (victim, house, shield) in [
        ("HTNK", ALLY, false),
        ("BFRT", ENEMY, false),
        ("AMCV", ENEMY, false),
        ("HTNK", ENEMY, true),
    ] {
        let (mut game, s, mover, other) = lane("BFRT", victim, house);
        if shield {
            game.step(&[spawn(&s, ENEMY, "Test_SendCurtain", GOAL.x, GOAL.y)]);
        }
        advance(&mut game, mover);
        game.until(90);
        assert!(game.sims[0].is_alive(other), "{victim}");
        assert_ne!(
            game.sims[0].position(mover).unwrap().cell_floor(),
            GOAL,
            "{victim}"
        );
        assert_eq!(xp(&game, &s, mover), 0);
    }
}
