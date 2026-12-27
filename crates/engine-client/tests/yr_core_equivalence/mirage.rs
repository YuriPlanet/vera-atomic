// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{AbilityId, ActorSelector, EffectOp, ValueInput};
use engine_sim::{FogCell, PresentationEvent};

const PLAYER: HouseId = HouseId(0);
const ENEMY: HouseId = HouseId(1);

fn engagement(xp: i64) -> (Match, Symbols, EntityId) {
    let paths = inputs();
    let symbols = paths[0].symbols.clone();
    let mut game = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    game.sims[0].set_presentation_enabled(true);
    game.step(&[spawn(&symbols, PLAYER, "MGTK", 8, 8)]);
    let tank = game.sims[0].entities().next().unwrap();
    if xp != 0 {
        game.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(tank),
            counter: symbols.counter("Rank_Experience").unwrap(),
            delta: xp,
        }]);
    }
    (game, symbols, tank)
}

fn shots(sim: &Sim, tank: EntityId) -> Vec<AbilityId> {
    sim.presentation_events()
        .iter()
        .filter_map(|event| match event {
            PresentationEvent::WeaponFired {
                source, ability, ..
            } if *source == tank => Some(*ability),
            PresentationEvent::ProjectileLaunched { source, .. } if *source == tank => {
                panic!("InvisibleLow must resolve directly")
            }
            _ => None,
        })
        .collect()
}

#[test]
fn mirage_ground_shots_use_ranked_range_damage_and_rearm_at_the_exact_boundary() {
    for (xp, name, radius, base_delay, base_damage, damage, interval) in [
        (0, "MirageGun", 7, 70, 100, 100, 70),
        (3_000, "MirageGun", 7, 70, 100, 110, 70),
        (6_000, "MirageGunE", 9, 80, 150, 165, 48),
    ] {
        let (mut game, s, tank) = engagement(xp);
        let weapon = s.ability(name).unwrap();
        let rules = &inputs()[0].rules;
        let def = &rules.abilities[weapon.0 as usize];
        assert_eq!(def.cooldown.frames(), base_delay);
        assert_eq!(def.cooldown.key(weapon), s.ability("MirageGun").unwrap());
        let EffectOp::Ref(hit) = def.effects[0] else {
            panic!("expected YRApplyHit direct damage");
        };
        let warhead = s
            .iter()
            .find(|r| r.kind == RuleKind::Warhead && r.name == "MirageWH")
            .unwrap();
        assert_eq!(
            rules.effects[hit.0 as usize].op,
            Some(EffectOp::DealDamage(
                ActorSelector::Target,
                ValueInput::Integer(base_damage),
                Some(engine_schema::WarheadId(warhead.id)),
                None
            ))
        );
        let area = &rules.search_areas[def.search_area.unwrap().0 as usize];
        assert_eq!(area.radius, i64::from(radius) << 32);

        // A friendly scout keeps the out-of-range target visible even at ten cells.
        let outside = 8 + radius + 1;
        game.step(&[
            spawn(&s, PLAYER, "AMCV", outside, 12),
            spawn(&s, ENEMY, "SMCV", outside, 8),
            spawn(&s, ENEMY, "JUMPJET", 8, 2),
        ]);
        for _ in 0..5 {
            let sim = &game.sims[0];
            assert_eq!(
                sim.fog_at(PLAYER, CellCoord { x: outside, y: 8 }),
                Some(FogCell::Visible)
            );
            assert!(
                shots(sim, tank).is_empty(),
                "{name} acquired air or distant target"
            );
            game.step(&[]);
        }

        game.step(&[spawn(&s, ENEMY, "PCV", 8 + radius, 8)]);
        let target = game.sims[0]
            .entities()
            .find(|&e| game.sims[0].template(e) == s.template("PCV"))
            .unwrap();
        let mut fire = Vec::new();
        for _ in 0..interval + 8 {
            let sim = &game.sims[0];
            let volley = shots(sim, tank);
            if !volley.is_empty() {
                assert_eq!(volley, [weapon]);
                fire.push(game.frame);
            }
            assert_eq!(
                sim.health(target),
                Some((1_000 - damage * fire.len() as i64, 1_000)),
                "{name} XP {xp} at frame {}",
                game.frame
            );
            game.step(&[]);
        }
        assert_eq!(fire.len(), 2, "XP {xp}: {fire:?}");
        assert_eq!(fire[1] - fire[0], interval, "XP {xp}");
    }
}

#[test]
fn mirage_killing_shot_switches_weapon_without_resetting_the_active_clock() {
    let (mut game, s, tank) = engagement(5_500);
    let primary = s.ability("MirageGun").unwrap();
    let elite = s.ability("MirageGunE").unwrap();
    let actor = ScopeTarget::Entity(tank);
    assert!(game.sims[0].has_tag(actor, s.tag("Rank_Veteran").unwrap()));
    game.step(&[
        spawn(&s, ENEMY, "SENGINEER", 12, 8),
        spawn(&s, ENEMY, "SMCV", 17, 8),
    ]);
    for _ in 0..8 {
        if !shots(&game.sims[0], tank).is_empty() {
            break;
        }
        game.step(&[]);
    }
    let sim = &game.sims[0];
    assert_eq!(shots(sim, tank), [primary]);
    assert_eq!(
        sim.counter(actor, s.counter("Rank_Experience").unwrap()),
        Some(6_000)
    );
    assert!(sim.has_tag(actor, s.tag("Rank_Elite").unwrap()));
    assert!(!sim.has_tag(actor, s.tag("Rank_Veteran").unwrap()));
    let due = sim.ability_cooldown_until(tank, primary).unwrap();
    assert_eq!(sim.ability_cooldown_until(tank, elite), Some(due));
    let target = sim
        .entities()
        .find(|&e| sim.template(e) == s.template("SMCV"))
        .unwrap();
    for _ in 1..70 {
        game.step(&[]);
        assert!(shots(&game.sims[0], tank).is_empty());
        assert_eq!(game.sims[0].health(target), Some((1_000, 1_000)));
    }
    game.step(&[]);
    assert_eq!(shots(&game.sims[0], tank), [elite]);
    assert_eq!(game.sims[0].health(target), Some((835, 1_000)));
}

#[test]
fn mirage_both_public_weapons_resolve_retail_muzzles_and_reports_after_strip() {
    use engine_client::{
        ini::read_bundle, presentation::audio::AudioConfig, visuals::VisualConfig,
    };
    use engine_render_proto::{
        Handle, Layer,
        fx::{Cue, CueKind, Point, Pose},
    };
    let [_, _, stripped] = inputs();
    let s = &stripped.symbols;
    let ini = |name: &str| read_bundle(&pack().join(name), 1024 * 1024).unwrap();
    let visuals =
        VisualConfig::compile("visuals.ini", &ini("visuals.ini"), &stripped.rules, s).unwrap();
    let audio = AudioConfig::compile("audio.ini", &ini("audio.ini"), s).unwrap();
    let pose = Pose {
        position: Point { x: 0, y: 0, z: 0 },
        layer: Layer::Ground,
        surface_id: 0,
    };
    for name in ["MirageGun", "MirageGunE"] {
        let cue = Cue {
            frame: 1,
            sequence: 0,
            kind: CueKind::WeaponFired {
                burst_index: 0,
                port: None,
                source: Handle(1),
                source_template: s.template("MGTK").unwrap().0,
                ability: s.ability(name).unwrap().0,
                source_pose: pose,
                facing: 0,
                target: None,
                aim: pose,
            },
        };
        assert_eq!(
            visuals.muzzle(&cue.kind),
            Some(Point {
                x: 130 << 24,
                y: 0,
                z: 80 << 24
            })
        );
        let sounds = audio.triggers(&[cue]);
        assert_eq!(sounds.len(), 1, "{name}");
        assert_eq!(audio.sound(sounds[0].sound).unwrap().asset, "vmiratta");
    }
}
