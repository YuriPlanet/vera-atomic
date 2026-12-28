// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::PresentationEvent;

const ENEMY: HouseId = HouseId(1);
static RULES: LazyLock<[Compilation; 3]> = LazyLock::new(|| {
    overlays::compile_scenario(IniLayer {
        name: "testing/weapon-terrain.ini",
        text: include_str!("../../scenarios/skirmish-pack/testing/weapon-terrain.ini"),
    })
});

fn terrain(left: i16, right: i16, edge: i32) -> (Match, Symbols) {
    let cells = (0..12)
        .flat_map(|y| {
            (0..24).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        height: if x < edge { left } else { right },
                        land_type: 0,
                        ramp: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut game = Match {
        frame: 0,
        sims: RULES.clone().map(|p| {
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
    };
    game.sims[0].set_presentation_enabled(true);
    (game, RULES[0].symbols.clone())
}

fn adjust(s: &Symbols, id: EntityId, name: &str, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter: s.counter(name).unwrap(),
        delta,
    }
}

fn drive(unit_name: &str, left: i16, right: i16, wounded: bool) -> i64 {
    let (mut game, s) = terrain(left, right, 5);
    game.step(&[spawn(&s, PLAYER, unit_name, 4, 6)]);
    let mover = unit(&game.sims[0], &s, unit_name);
    let (_, hp) = game.sims[0].health(mover).unwrap();
    if wounded {
        game.step(&[adjust(&s, mover, "Test_Wound", hp / 2)]);
        assert_eq!(game.sims[0].health(mover), Some((hp / 2, hp)));
    }
    game.step(&[Command::Move {
        house: PLAYER,
        entities: vec![mover],
        target: CellCoord { x: 12, y: 6 },
        append: false,
    }]);
    let mut samples = Vec::new();
    while samples.len() < 3 && game.frame < 80 {
        let x = game.sims[0].position(mover).unwrap().x.to_bits();
        game.step(&[]);
        let dx = game.sims[0].position(mover).unwrap().x.to_bits() - x;
        if dx > 0 {
            samples.push(dx);
        }
    }
    assert_eq!(samples.len(), 3, "{unit_name} {left}->{right}");
    assert!(samples.iter().all(|&dx| dx == samples[0]), "{samples:?}");
    samples[0]
}

#[test]
fn downhill_drive_is_independent_of_the_half_health_modifier() {
    for name in ["HTNK", "FV"] {
        let normal = drive(name, 0, 0, false);
        for hurt in [false, true] {
            let flat = drive(name, 0, 0, hurt);
            let up = drive(name, 0, 1, hurt);
            let down = drive(name, 1, 0, hurt);
            assert_eq!(up, flat);
            assert!(
                (flat * 5 - normal * if hurt { 4 } else { 5 }).abs() <= 5,
                "{name} {hurt} flat {flat}"
            );
            assert!(
                (down * 5 - flat * 6).abs() <= 6,
                "{name} {hurt} flat {flat} down {down}"
            );
        }
    }
}

fn duel(height: i16, name: &str, range: i32) -> (Match, Symbols, EntityId, EntityId) {
    let (mut game, s) = terrain(height, 0, 8);
    game.step(&[spawn(&s, PLAYER, name, 4, 6)]);
    let shooter = unit(&game.sims[0], &s, name);
    // Match subcell offsets. The first infantry slot is displaced from the
    // cell center, so using a full-cell victim would test a longer range.
    let victim = if name == "E1" { "E1" } else { "AMCV" };
    game.step(&[spawn(&s, ENEMY, victim, 4 + range, 6)]);
    let target = game.sims[0]
        .entities()
        .find(|&e| game.sims[0].owner(e) == Some(ENEMY))
        .unwrap();
    (game, s, shooter, target)
}

#[test]
fn rhino_activation_and_automatic_fire_share_steps_and_cap() {
    for (height, range, inside) in [(3, 7, false), (4, 7, true), (8, 7, true), (8, 8, false)] {
        let (mut game, s, shooter, target) = duel(height, "HTNK", range);
        let sim = &game.sims[0];
        assert_eq!(
            sim.preview_order_weapon(PLAYER, shooter, AbilityTarget::Entity(target), false),
            Some((s.ability("120mm").unwrap(), inside)),
            "{height} levels, {range} cells"
        );
        let point = engine_sim::SurfaceTarget {
            node: engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell: CellCoord { x: 11, y: 6 },
            },
            position: Position {
                x: SimFixed::from_bits(11i64 << 32),
                y: SimFixed::from_bits((6i64 << 32) + (1 << 31)),
            },
        };
        assert_eq!(
            sim.preview_order_weapon(PLAYER, shooter, AbilityTarget::Surface(point), true),
            Some((s.ability("120mm").unwrap(), height >= 4)),
            "{height} levels, 6.5 cells"
        );
        let mut shots = 0;
        for _ in 0..32 {
            shots += game.sims[0]
                .presentation_events()
                .iter()
                .filter(|event| {
                    matches!(event, PresentationEvent::ProjectileLaunched { source, .. } if *source == shooter)
                })
                .count();
            game.step(&[]);
        }
        assert_eq!(shots, usize::from(inside), "{height} levels, {range} cells");
    }
}

#[test]
fn direct_fire_uses_slant_geometry_and_guided_fire_keeps_its_range_gate() {
    for (name, height, range, inside) in [
        ("E1", 0, 5, false),
        ("E1", 2, 5, false),
        ("E1", 3, 5, true),
        ("E1", 4, 5, true),
        ("FV", 4, 6, true),
        ("FV", 4, 7, false),
        ("V3", 4, 4, false),
        ("V3", 4, 5, true),
        ("V3", 8, 4, true),
    ] {
        let (mut game, s, shooter, target) = duel(height, name, range);
        game.step(&[spawn(&s, PLAYER, "AMCV", 4 + range, 9)]);
        let sim = &game.sims[0];
        let source = sim.position(shooter).unwrap();
        let dest = sim.position(target).unwrap();
        assert_eq!(source.y, dest.y);
        assert_eq!(
            dest.x.to_bits() - source.x.to_bits(),
            i64::from(range) << 32
        );
        let preview =
            sim.preview_order_weapon(PLAYER, shooter, AbilityTarget::Entity(target), false);
        assert_eq!(
            preview.is_some_and(|(_, near)| near),
            inside,
            "{name} {height} levels, {range} cells {preview:?} {:?} {:?}",
            sim.spatial_pose(shooter),
            sim.spatial_pose(target)
        );
        if name == "E1" {
            for _ in 0..25 {
                game.step(&[]);
            }
            assert_eq!(
                game.sims[0]
                    .health(target)
                    .is_some_and(|(hp, max)| hp < max),
                inside,
                "{name} {height} levels"
            );
        }
    }
}

#[test]
fn flak_track_ground_bonus_does_not_extend_its_air_weapon() {
    for height in [0, 8] {
        for range in [10, 11] {
            let (mut game, s) = terrain(height, 0, 8);
            game.step(&[
                spawn(&s, PLAYER, "HTK", 4, 6),
                spawn(&s, PLAYER, "AMCV", 4 + range, 9),
            ]);
            let shooter = unit(&game.sims[0], &s, "HTK");
            game.step(&[spawn(&s, ENEMY, "JUMPJET", 4 + range, 6)]);
            let target = game.sims[0]
                .entities()
                .find(|&id| game.sims[0].owner(id) == Some(ENEMY))
                .unwrap();
            let sim = &game.sims[0];
            assert_eq!(
                sim.spatial_pose(target).unwrap().layer,
                engine_sim::Layer::Air
            );
            assert_eq!(
                sim.preview_order_weapon(PLAYER, shooter, AbilityTarget::Entity(target), false),
                Some((s.ability("FlakTrackAAGun").unwrap(), range == 10)),
                "{height} levels, {range} cells"
            );
        }
    }
}

#[test]
fn manual_order_stops_before_the_original_flat_range() {
    for (height, stationary) in [(3, false), (4, true), (8, true)] {
        let (mut game, _, actor, target) = duel(height, "HTNK", 7);
        let start = game.sims[0].position(actor);
        game.step(&[Command::Attack {
            house: PLAYER,
            entities: vec![actor],
            target,
        }]);
        for _ in 0..80 {
            if game.sims[0].health(target).unwrap().0 < 1000 {
                break;
            }
            game.step(&[]);
        }
        assert!(game.sims[0].health(target).unwrap().0 < 1000, "{height}");
        assert_eq!(
            game.sims[0].position(actor) == start,
            stationary,
            "{height}"
        );
    }
}

#[test]
fn rocket_damage_ignores_an_independent_platform_boost_and_clips_to_remaining_hp() {
    for (name, x, to, elite, hurt, expected) in [
        ("V3", 3, 15, false, 0, &[139][..]),
        ("DRED", 25, 10, true, 200, &[479, 321][..]),
        ("BSUB", 25, 10, true, 0, &[199, 199][..]),
    ] {
        let s = RULES[0].symbols.clone();
        let mut game = Match {
            sims: RULES.clone().map(|p| naval::coast_input(5, p).0),
            frame: 1,
        };
        game.sims[0].set_presentation_enabled(true);
        game.step(&[
            spawn(&s, PLAYER, name, x, 12),
            spawn(&s, ENEMY, "AMCV", to, 12),
        ]);
        let host = unit(&game.sims[0], &s, name);
        let victim = game.sims[0]
            .entities()
            .find(|&e| game.sims[0].owner(e) == Some(ENEMY))
            .unwrap();
        let mut prep = vec![adjust(&s, host, "Test_Boost", 1)];
        if elite {
            prep.push(adjust(&s, host, "Rank_Experience", 20000));
        }
        if hurt > 0 {
            prep.push(adjust(&s, victim, "Test_Wound", hurt));
        }
        game.step(&prep);
        game.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(CellCoord { x: to, y: 12 }),
        }]);
        let mut hits = Vec::new();
        for _ in 0..400 {
            game.step(&[]);
            for event in game.sims[0].presentation_events() {
                if let &PresentationEvent::DamageApplied {
                    entity,
                    previous,
                    current,
                    ..
                } = event
                    && entity == victim
                {
                    hits.push(previous - current);
                }
            }
            if hits.len() >= expected.len() {
                break;
            }
        }
        assert_eq!(hits, expected, "{name}");
    }
}
