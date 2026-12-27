// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Real pack commands, observed through each house, with stripped and mounted replay parity.

use super::*;
#[path = "identity/signals.rs"]
mod signals;
use engine_sim::{FogCell, ObservedIdentity, PresentationEvent, VisibilityAccess};

const BLUE: HouseId = HouseId(0);
const RED: HouseId = HouseId(1);
const THIRD: HouseId = HouseId(2);

fn session() -> (Match, Symbols) {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let sims = paths.map(new_match);
    let mut game = Match {
        frame: sims[0].frame() as usize,
        sims,
    };
    game.sims[0].set_presentation_enabled(true);
    (game, s)
}

fn actor(game: &Match, s: &Symbols, name: &str) -> EntityId {
    let template = s.template(name).unwrap();
    game.sims[0]
        .entities()
        .find(|&id| game.sims[0].template(id) == Some(template))
        .unwrap_or_else(|| panic!("{name} missing at frame {}", game.frame))
}

fn view(game: &Match, house: HouseId, id: EntityId) -> VisibilityAccess {
    let mut views = game
        .sims
        .iter()
        .map(|sim| sim.visibility_access(house, id, &mut 8192).unwrap());
    let result = views.next().unwrap();
    assert!(
        views.all(|v| v == result),
        "differing permissions at frame {}",
        game.frame
    );
    result
}

fn face(s: &Symbols, name: &str, owner: HouseId) -> Option<ObservedIdentity> {
    Some(ObservedIdentity {
        template: s.template(name).unwrap(),
        owner: Some(owner),
    })
}

fn request(game: &mut Match, s: &Symbols, id: EntityId, name: &str) {
    game.step(&[Command::RequestAbility {
        house: game.sims[0].owner(id).unwrap(),
        caster: id.into(),
        ability: s.ability(name).unwrap(),
    }]);
}

fn select(game: &mut Match, id: EntityId, target: AbilityTarget) {
    game.step(&[Command::SelectAbilityTarget {
        house: game.sims[0].owner(id).unwrap(),
        caster: id.into(),
        cast: game.sims[0].cast_sessions(id)[0].id,
        stage: 0,
        attempt: 0,
        target,
    }]);
}

fn disguise(game: &mut Match, s: &Symbols, id: EntityId, target: EntityId) {
    request(game, s, id, "MakeupKit");
    select(game, id, AbilityTarget::Entity(target));
}

#[test]
fn initial_uniform_uses_the_owner_side_and_never_grants_control() {
    for (spy_house, viewer, form) in [(BLUE, RED, "E1"), (RED, THIRD, "E2"), (THIRD, BLUE, "INIT")]
    {
        let (mut game, s) = session();
        game.step(&[
            spawn(&s, spy_house, "SPY", 8, 8),
            spawn(&s, viewer, "AMCV", 10, 8),
        ]);
        let spy = actor(&game, &s, "SPY");
        let enemy = view(&game, viewer, spy);
        assert_eq!(enemy.appearance, face(&s, form, spy_house));
        assert!(enemy.auto_attack && enemy.visible && !enemy.identified && !enemy.controllable);
        let owner = view(&game, spy_house, spy);
        assert_eq!(owner.appearance, face(&s, "SPY", spy_house));
        assert!(owner.identified && owner.controllable);
        assert_eq!(game.sims[0].template(spy), s.template("SPY"));
    }
}

#[test]
fn copy_is_immediate_costs_no_hit_points_and_outlives_the_sampled_handle() {
    let (mut game, s) = session();
    game.step(&[
        spawn(&s, BLUE, "SPY", 8, 8),
        spawn(&s, RED, "SENGINEER", 15, 8),
        spawn(&s, RED, "SMCV", 10, 8),
        spawn(&s, THIRD, "PCV", 8, 11),
        spawn(&s, BLUE, "ENGINEER", 8, 6),
        spawn(&s, THIRD, "YENGINEER", 30, 30),
    ]);
    let spy = actor(&game, &s, "SPY");
    let soldier = actor(&game, &s, "SENGINEER");
    let kit = s.ability("MakeupKit").unwrap();
    for name in ["SMCV", "ENGINEER", "YENGINEER"] {
        assert_eq!(
            game.sims[0].context_cast(BLUE, spy, actor(&game, &s, name)),
            None,
            "{name}"
        );
    }
    assert_eq!(game.sims[0].context_cast(BLUE, spy, soldier), Some(kit));
    let before = (game.sims[0].position(spy), game.sims[0].health(soldier));
    disguise(&mut game, &s, spy, soldier);
    assert_eq!(
        before,
        (game.sims[0].position(spy), game.sims[0].health(soldier))
    );
    let changed = s.tag("Disguise_UniformChanged").unwrap();
    assert!(game.sims[0].has_tag(ScopeTarget::Entity(spy), changed));
    assert!(game.sims[0].cast_sessions(spy).is_empty());
    let uniform = face(&s, "SENGINEER", RED);
    let same_team = view(&game, RED, spy);
    assert_eq!(same_team.appearance, uniform);
    assert!(
        same_team.visible
            && !same_team.auto_attack
            && !same_team.identified
            && !same_team.controllable
    );
    let hostile = view(&game, THIRD, spy);
    assert_eq!(hostile.appearance, uniform);
    assert!(hostile.auto_attack && !hostile.controllable);
    let due = game.sims[0].ability_cooldown_until(spy, kit).unwrap();
    assert_eq!(due, game.frame as u64 + 100);
    game.step(&[Command::Despawn { entity: soldier }]);
    assert!(!game.sims[0].has_tag(ScopeTarget::Entity(spy), changed));
    game.step(&[spawn(&s, THIRD, "YENGINEER", 12, 8)]);
    let replacement = game.sims[0]
        .entities()
        .find(|&id| {
            game.sims[0].template(id) == s.template("YENGINEER")
                && game.sims[0].position(id).unwrap().cell_floor().x == 12
        })
        .unwrap();
    assert_ne!(replacement, soldier);
    game.until(due as usize - 1);
    assert_eq!(view(&game, RED, spy).appearance, uniform);
    assert_eq!(game.sims[0].context_cast(BLUE, spy, replacement), None);
    game.step(&[]);
    assert_eq!(game.sims[0].context_cast(BLUE, spy, replacement), Some(kit));
    disguise(&mut game, &s, spy, replacement);
    assert_eq!(
        view(&game, RED, spy).appearance,
        face(&s, "YENGINEER", THIRD)
    );
    assert!(view(&game, RED, spy).auto_attack);
    assert!(!view(&game, THIRD, spy).auto_attack);
}

#[test]
fn copying_a_second_spy_checks_and_samples_the_current_uniform() {
    for (house, uniform) in [(BLUE, "ENGINEER"), (THIRD, "YENGINEER")] {
        let (mut game, s) = session();
        game.step(&[
            spawn(&s, BLUE, "SPY", 8, 8),
            spawn(&s, RED, "SPY", 11, 8),
            spawn(&s, house, uniform, 10, 10),
        ]);
        let [first, second] = [BLUE, RED].map(|owner| {
            let sim = &game.sims[0];
            sim.entities()
                .find(|&id| sim.template(id) == s.template("SPY") && sim.owner(id) == Some(owner))
                .unwrap()
        });
        let soldier = actor(&game, &s, uniform);
        disguise(&mut game, &s, second, soldier);
        assert_eq!(
            view(&game, BLUE, second).appearance,
            face(&s, uniform, house)
        );
        let context = game.sims[0].context_cast(BLUE, first, second);
        if house == BLUE {
            // A friendly uniform must not offer an enemy-only command.
            assert_eq!(context, None);
        } else {
            assert_eq!(context, s.ability("MakeupKit"));
            disguise(&mut game, &s, first, second);
            let copy = view(&game, THIRD, first);
            assert_eq!(copy.appearance, face(&s, uniform, THIRD));
            assert!(!copy.auto_attack && !copy.controllable);
            game.step(&[Command::SetAlliance {
                house: RED,
                alliance: 0,
            }]);
            let allied = view(&game, RED, first);
            assert_eq!(allied.appearance, face(&s, "SPY", BLUE));
            assert!(allied.identified && !allied.controllable);
        }
    }
}

#[test]
fn qualified_controllers_can_take_a_spy_and_transfer_reissues_a_default_uniform() {
    for kind in ["YAPSYT", "PTROOP", "YURI"] {
        let (mut game, s) = session();
        game.step(&[
            spawn(&s, BLUE, "SPY", 8, 8),
            spawn(&s, RED, "SENGINEER", 11, 8),
            spawn(&s, THIRD, "PCV", 8, 13),
        ]);
        let spy = actor(&game, &s, "SPY");
        let uniform = actor(&game, &s, "SENGINEER");
        disguise(&mut game, &s, spy, uniform);
        assert!(!view(&game, RED, spy).auto_attack);
        if kind == "YAPSYT" {
            game.step(&[
                spawn(&s, RED, "YACNST", 4, 4),
                counter(&s, "Power_Supply", 200),
            ]);
        }
        game.step(&[spawn(&s, RED, kind, 8, 5)]);
        let controller = actor(&game, &s, kind);
        if kind == "YAPSYT" {
            request(&mut game, &s, controller, "Ability_PlaceBuilding");
            select(
                &mut game,
                controller,
                AbilityTarget::Cell(CellCoord { x: 8, y: 5 }),
            );
        }
        for _ in 0..20 {
            if game.sims[0].owner_bound(spy) {
                break;
            }
            game.step(&[]);
        }
        assert_eq!(game.sims[0].owner(spy), Some(RED), "{kind}");
        assert!(game.sims[0].owner_bound(spy));
        assert_eq!(view(&game, THIRD, spy).appearance, face(&s, "E2", RED));
        // Use an actual combat loss / grid failure, not an administrative
        // scenario removal, so owner changes are published by the event bucket.
        if kind == "YAPSYT" {
            game.step(&[counter(&s, "Match_GridOutage", 1)]);
        } else {
            game.step(&[spawn(&s, BLUE, "SNIPE", 8, 3)]);
        }
        for _ in 0..20 {
            if !game.sims[0].owner_bound(spy) {
                break;
            }
            game.step(&[]);
        }
        assert_eq!(
            game.sims[0].is_alive(controller),
            kind == "YAPSYT",
            "{kind}"
        );
        assert_eq!(game.sims[0].owner(spy), Some(BLUE), "{kind}");
        assert!(!game.sims[0].owner_bound(spy));
        assert_eq!(
            view(&game, THIRD, spy).appearance,
            face(&s, "E1", BLUE),
            "{kind}"
        );
    }
}

#[test]
fn failed_copy_cannot_emit_a_tag_edge_or_start_the_clock() {
    for (name, x) in [("SMCV", 12), ("SENGINEER", 24)] {
        let (mut game, s) = session();
        game.step(&[
            spawn(&s, BLUE, "SPY", 8, 8),
            spawn(&s, RED, "AMCV", 9, 10),
            spawn(&s, RED, name, x, 8),
        ]);
        let spy = actor(&game, &s, "SPY");
        let invalid = actor(&game, &s, name);
        let kit = s.ability("MakeupKit").unwrap();
        let before = game.sims[0].ability_cooldown_until(spy, kit);
        disguise(&mut game, &s, spy, invalid);
        assert_eq!(view(&game, RED, spy).appearance, face(&s, "E1", BLUE));
        assert_eq!(game.sims[0].ability_cooldown_until(spy, kit), before);
        assert!(!game.sims[0].has_tag(
            ScopeTarget::Entity(spy),
            s.tag("Disguise_UniformChanged").unwrap()
        ));
    }
}

#[test]
fn personal_identification_lets_dogs_attack_without_revealing_to_riflemen() {
    for dog in ["ADOG", "DOG", "YADOG", "YDOG"] {
        let (mut game, s) = session();
        game.step(&[
            spawn(&s, BLUE, "SPY", 8, 8),
            spawn(&s, RED, "SENGINEER", 12, 8),
        ]);
        let spy = actor(&game, &s, "SPY");
        let sample = actor(&game, &s, "SENGINEER");
        disguise(&mut game, &s, spy, sample);
        game.step(&[spawn(&s, RED, "E2", 8, 10)]);
        game.until(12);
        assert_eq!(game.sims[0].health(spy), Some((100, 100)));
        game.step(&[spawn(&s, RED, dog, 9, 8)]);
        let attacker = actor(&game, &s, dog);
        let mut shots = Vec::new();
        for _ in 0..10 {
            let observed = view(&game, RED, spy);
            assert_eq!(observed.appearance, face(&s, "SENGINEER", RED));
            assert!(!observed.auto_attack);
            for e in game.sims[0].presentation_events() {
                if let PresentationEvent::WeaponFired { source, .. } = e {
                    shots.push(*source);
                }
            }
            game.step(&[]);
        }
        assert_eq!(shots, [attacker], "{dog}");
        assert!(game.sims[0].health(spy).unwrap().0 < 100);
    }
}

fn counter(s: &Symbols, name: &str, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::House(RED),
        counter: s.counter(name).unwrap(),
        delta,
    }
}

#[test]
fn installed_sensor_gates_identity_by_power_and_never_grants_free_vision() {
    for name in ["NAPSIS_OnMap", "NAPSIS"] {
        let (mut game, s) = session();
        game.step(&[
            spawn(&s, RED, "YACNST", 5, 5),
            spawn(
                &s,
                RED,
                name,
                if name == "NAPSIS" { 2 } else { 9 },
                if name == "NAPSIS" { 2 } else { 5 },
            ),
            counter(&s, "Power_Supply", 200),
            spawn(&s, BLUE, "SPY", 24, 6),
        ]);
        let sensor = actor(&game, &s, name);
        let spy = actor(&game, &s, "SPY");
        if name == "NAPSIS" {
            request(&mut game, &s, sensor, "Ability_PlaceBuilding");
            select(
                &mut game,
                sensor,
                AbilityTarget::Cell(CellCoord { x: 9, y: 5 }),
            );
            assert_eq!(game.sims[0].is_blueprint_pending(sensor), Some(false));
        }
        game.until(31);
        assert_eq!(
            game.sims[0].fog_at(RED, CellCoord { x: 24, y: 6 }),
            Some(FogCell::Unexplored)
        );
        assert_eq!(view(&game, RED, spy).appearance, None);
        game.step(&[
            spawn(&s, RED, "SMCV", 24, 9),
            spawn(&s, THIRD, "PCV", 23, 8),
        ]);
        assert!(view(&game, RED, spy).identified, "{name}");
        assert!(!view(&game, THIRD, spy).identified);
        game.step(&[spawn(&s, BLUE, "SPY", 25, 6)]);
        let edge = game.sims[0]
            .entities()
            .find(|&id| game.sims[0].template(id) == s.template("SPY") && id != spy)
            .unwrap();
        assert!(
            !view(&game, RED, edge).identified,
            "radius is strictly below fifteen"
        );
        for expected in [false, true] {
            request(&mut game, &s, sensor, "Structure_TogglePower");
            game.step(&[]);
            assert_eq!(view(&game, RED, spy).identified, expected);
        }
        for delta in [1, -1] {
            game.step(&[counter(&s, "Match_GridOutage", delta)]);
            assert_eq!(view(&game, RED, spy).identified, delta < 0);
        }
        game.step(&[spawn(&s, RED, "NAPSIS_OnMap", 12, 8)]);
        game.step(&[Command::Despawn { entity: sensor }]);
        assert!(view(&game, RED, spy).identified && view(&game, RED, edge).identified);
        game.step(&[Command::Despawn {
            entity: actor(&game, &s, "NAPSIS_OnMap"),
        }]);
        assert!(!view(&game, RED, spy).identified && !view(&game, RED, edge).identified);
    }
}

fn camouflage(game: &Match, s: &Symbols, tank: EntityId) {
    let observer = view(game, RED, tank);
    assert!(!observer.identified && !observer.auto_attack && observer.manual_attack);
    let face = observer.appearance.unwrap();
    assert_eq!(face.owner, None);
    assert!(
        ["TREE01", "TREE02", "TREE03", "TREE04"]
            .into_iter()
            .any(|name| s.template(name) == Some(face.template))
    );
    assert_eq!(game.sims[0].template(tank), s.template("MGTK"));
    assert!(view(game, BLUE, tank).identified);
}

fn first_shot(xp: i64) -> (Match, Symbols, EntityId) {
    let (mut game, s) = session();
    game.step(&[spawn(&s, BLUE, "MGTK", 8, 8)]);
    let tank = actor(&game, &s, "MGTK");
    if xp != 0 {
        game.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(tank),
            counter: s.counter("Rank_Experience").unwrap(),
            delta: xp,
        }]);
    }
    game.step(&[spawn(&s, RED, "SMCV", 13, 8)]);
    for _ in 0..8 {
        if game.sims[0]
            .presentation_events()
            .iter()
            .any(|e| matches!(e,PresentationEvent::WeaponFired{source,..} if *source==tank))
        {
            return (game, s, tank);
        }
        game.step(&[]);
    }
    panic!("No actual shot to trigger the blink");
}

#[test]
fn flashes_show_the_real_weapon_owner_without_giving_away_an_auto_lock() {
    for (xp, frames) in [(0, 15), (3000, 15), (6000, 5)] {
        let (mut game, s, tank) = first_shot(xp);
        for frame in 0..frames {
            let observed = view(&game, RED, tank);
            assert_eq!(
                observed.appearance,
                face(&s, "MGTK", BLUE),
                "xp {xp} flash {frame}"
            );
            assert!(observed.identified && observed.manual_attack && !observed.auto_attack);
            game.step(&[]);
        }
        camouflage(&game, &s, tank);
    }
}

#[test]
fn hostile_foot_contact_extends_the_exposure_from_the_last_adjacent_frame() {
    let (mut game, s, tank) = first_shot(0);
    game.step(&[
        spawn(&s, BLUE, "ENGINEER", 9, 9),
        spawn(&s, RED, "SENGINEER", 8, 10),
    ]);
    game.until(19);
    camouflage(&game, &s, tank);
    let far = actor(&game, &s, "SENGINEER");
    game.step(&[
        Command::Despawn { entity: far },
        spawn(&s, RED, "SENGINEER", 9, 7),
    ]);
    let enemy = actor(&game, &s, "SENGINEER");
    for _ in 0..24 {
        let obs = view(&game, RED, tank);
        assert!(
            obs.identified && obs.auto_attack,
            "adjacent at {}",
            game.frame
        );
        game.step(&[]);
    }
    let last = game.frame;
    game.step(&[Command::Despawn { entity: enemy }]);
    game.until(last + 19);
    assert!(view(&game, RED, tank).auto_attack);
    game.step(&[]);
    camouflage(&game, &s, tank);
}

#[test]
fn motion_removes_the_tree_and_stopping_restores_it() {
    let (mut game, s, tank) = first_shot(0);
    game.until(19);
    camouflage(&game, &s, tank);
    let initial = game.sims[0].position(tank);
    game.step(&[Command::Move {
        house: BLUE,
        entities: vec![tank],
        target: CellCoord { x: 9, y: 8 },
        append: false,
    }]);
    let mut moved = false;
    for _ in 0..46 {
        let position = game.sims[0].position(tank);
        let obs = view(&game, RED, tank);
        if position != initial && obs.identified && obs.auto_attack {
            moved = true;
        }
        if moved && !obs.identified {
            assert_eq!(position.unwrap().cell_floor(), CellCoord { x: 9, y: 8 });
            camouflage(&game, &s, tank);
            return;
        }
        game.step(&[]);
    }
    panic!("moving disguise did not disappear and return");
}

#[test]
fn manual_shot_exposes_a_tree_for_twice_the_actual_damage_after_armor() {
    for xp in [0, 3000] {
        let (mut game, s, tank) = first_shot(xp);
        game.step(&[spawn(&s, RED, "E1", 11, 8)]);
        let gi = actor(&game, &s, "E1");
        game.until(19);
        camouflage(&game, &s, tank);
        let (hp, max) = game.sims[0].health(tank).unwrap();
        assert_eq!(
            hp, max,
            "unrevealed tank should not be acquired automatically"
        );
        game.step(&[Command::Attack {
            house: RED,
            entities: vec![gi],
            target: tank,
        }]);
        for _ in 0..10 {
            if game.sims[0].health(tank).unwrap().0 < hp {
                break;
            }
            game.step(&[]);
        }
        let damaged = game.sims[0].health(tank).unwrap().0;
        let loss = hp - damaged;
        assert!(
            (1..15).contains(&loss),
            "E1 base 15 must be reduced by armor, got {loss}"
        );
        let expires = game.frame + 2 * loss as usize;
        assert!(view(&game, RED, tank).auto_attack);
        game.step(&[Command::Despawn { entity: gi }]);
        game.until(expires - 1);
        assert_eq!(game.sims[0].health(tank), Some((damaged, max)));
        let obs = view(&game, RED, tank);
        assert!(obs.identified && obs.auto_attack);
        game.step(&[]);
        camouflage(&game, &s, tank);
    }
}

#[test]
fn only_registered_infantry_are_copyable_and_identification_is_not_sonar() {
    let [plain, _, _] = inputs();
    let s = &plain.symbols;
    let defs = plain.rules.templates();
    let definition =
        |name: &str| &defs[s.template(name).unwrap_or_else(|| panic!("{name}")).0 as usize];
    let roster = [
        "ADOG",
        "BORIS",
        "BRUTE",
        "CCOMAND",
        "CIVAN",
        "CLEG",
        "DESO",
        "DOG",
        "E1",
        "E2",
        "ENGINEER",
        "FLAKT",
        "GGI",
        "GHOST",
        "INIT",
        "IVAN",
        "JUMPJET",
        "PTROOP",
        "SENGINEER",
        "SHK",
        "SNIPE",
        "SPY",
        "TANY",
        "TERROR",
        "VIRUS",
        "YADOG",
        "YDOG",
        "YENGINEER",
        "YURI",
        "YURIPR",
        "E1_FormDeployed",
        "GGI_FormDeployed",
        "DESO_FormDeployed",
        "SLAV",
    ];
    let foot = s.tag("Disguise_InfantryForm").unwrap();
    for name in roster {
        assert!(definition(name).tags.contains(&foot), "{name}");
    }
    assert_eq!(
        defs.iter().filter(|d| d.tags.contains(&foot)).count(),
        roster.len()
    );
    let personal = [
        "ADOG", "DOG", "PTROOP", "YADOG", "YDOG", "YURI", "YAPSYT", "NAPSYB",
    ];
    let identify = s.tag("Disguise_Identify").unwrap();
    let sonar = s.tag("Unit_Sonar").unwrap();
    for name in personal {
        let d = definition(name);
        assert!(
            d.tags.contains(&identify) && !d.tags.contains(&sonar),
            "{name}"
        );
        assert_eq!((d.vision_sensors, d.identity.radius), (0, 0));
    }
    for name in ["NAPSIS", "NAPSIS_OnMap"] {
        let d = definition(name);
        assert!(d.tags.contains(&identify) && d.tags.contains(&sonar));
        assert_eq!(
            (d.vision_radius, d.vision_sensors, d.identity.radius),
            (10, 15, 15)
        );
        assert!(d.identity.active_condition.is_some());
    }
    assert_eq!(
        defs.iter().filter(|d| d.tags.contains(&identify)).count(),
        personal.len() + 2
    );
    for name in ["DEST", "DLPH", "SQD", "SUB", "BSUB"] {
        let d = definition(name);
        assert!(
            !d.tags.contains(&identify) && d.tags.contains(&sonar),
            "{name}"
        );
        assert_eq!(d.identity.radius, 0);
    }
}

#[test]
fn stripped_pack_preserves_the_copy_skill_and_its_own_effect_report() {
    use engine_client::{
        ini::read_bundle,
        presentation::audio::{AudioChannel, AudioConfig, AudioEvent},
    };
    use engine_render_proto::fx::Point;
    let [_, _, stripped] = inputs();
    let s = &stripped.symbols;
    assert!(s.ability("MakeupKit").is_some());
    let ini = read_bundle(&pack().join("audio.ini"), 1024 * 1024).unwrap();
    let audio = AudioConfig::compile("audio.ini", &ini, s).unwrap();
    let event = AudioEvent::TagEntered(s.tag("Disguise_UniformChanged").unwrap().0);
    let playback = audio
        .trigger_ui(event, None, 1, 0, Point { x: 0, y: 0, z: 0 })
        .unwrap();
    let sound = audio.sound(playback.sound).unwrap();
    assert_eq!(sound.asset, "vmirat2a");
    assert_eq!(sound.channel, AudioChannel::Effect);
}

#[test]
fn promotion_from_the_killing_blow_does_not_shorten_the_fired_weapons_flash() {
    let (mut game, s) = session();
    game.step(&[spawn(&s, BLUE, "MGTK", 8, 8)]);
    let tank = actor(&game, &s, "MGTK");
    game.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(tank),
        counter: s.counter("Rank_Experience").unwrap(),
        delta: 5500,
    }]);
    game.step(&[
        spawn(&s, RED, "SMCV", 13, 8),
        spawn(&s, RED, "SENGINEER", 11, 8),
    ]);
    for _ in 0..8 {
        if game.sims[0].has_tag(ScopeTarget::Entity(tank), s.tag("Rank_Elite").unwrap()) {
            break;
        }
        game.step(&[]);
    }
    assert!(game.sims[0].presentation_events().iter().any(|event| {
        matches!(event, PresentationEvent::WeaponFired{source,ability,..}
            if *source==tank && Some(*ability)==s.ability("MirageGun"))
    }));
    let fired = game.frame;
    game.until(fired + 14);
    assert!(view(&game, RED, tank).identified);
    game.step(&[]);
    camouflage(&game, &s, tank);
}
