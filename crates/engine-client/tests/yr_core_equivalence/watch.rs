// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A recognized contact, a real Soviet factory and one exact released order.
//! This scenario adds no training shortcuts or test-only entity templates.

use super::*;
use engine_sim::{OperationId, VisibilityAccess};

const DEFENDER: HouseId = HouseId(1);
const RAIDER: HouseId = HouseId(0);
const LAYER: IniLayer<'static> = IniLayer {
    name: "testing/bridge-watch.ini",
    text: include_str!("../../scenarios/skirmish-pack/testing/bridge-watch.ini"),
};

fn scenario() -> &'static [Compilation; 3] {
    static PATHS: OnceLock<[Compilation; 3]> = OnceLock::new();
    PATHS.get_or_init(|| overlays::compile_scenario(LAYER))
}

fn all(game: &Match, s: &Symbols, name: &str) -> Vec<EntityId> {
    let id = s.template(name).unwrap();
    let sim = &game.sims[0];
    sim.entities()
        .filter(|&e| sim.template(e) == Some(id))
        .collect()
}

fn one(game: &Match, s: &Symbols, name: &str) -> EntityId {
    let ids = all(game, s, name);
    assert_eq!(ids.len(), 1, "{name} at frame {}", game.frame);
    ids[0]
}

fn command(s: &Symbols, factory: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house: DEFENDER,
        caster: factory.into(),
        ability: s.ability(name).unwrap(),
    }
}

fn add(s: &Symbols, name: &str, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::House(DEFENDER),
        counter: s.counter(name).unwrap(),
        delta,
    }
}

fn spy(s: &Symbols, surface_id: u16) -> Command {
    spy_at(s, surface_id, 24)
}

fn spy_at(s: &Symbols, surface_id: u16, x: i32) -> Command {
    let Command::Spawn {
        house,
        template,
        position,
    } = spawn(s, RAIDER, "SPY", x, 6)
    else {
        unreachable!()
    };
    Command::SpawnOnSurface {
        house,
        template,
        position,
        surface_id,
    }
}

fn access(game: &Match, spy: EntityId) -> VisibilityAccess {
    let sim = &game.sims[0];
    assert_eq!(sim.frame(), game.frame as u64);
    sim.visibility_access(DEFENDER, spy, &mut 8192).unwrap()
}

fn check(game: &Match, s: &Symbols, stages: [i64; 3]) {
    for (h, expected) in [(DEFENDER, stages), (RAIDER, [0; 3]), (HouseId(2), [0; 3])] {
        let actual = [
            "Test_BridgeAccepted",
            "Test_BridgeRejected",
            "Test_BridgeReleased",
        ]
        .map(|n| {
            game.sims[0]
                .counter(ScopeTarget::House(h), s.counter(n).unwrap())
                .unwrap()
        });
        assert_eq!(actual, expected, "house {h:?} on frame {}", game.frame);
    }
}

/// The detector's radius extends beyond actual sight. Two scouts grant
/// visibility on tick 100 without ever moving the contact at (24,6).
fn checkpoint(surface: u16) -> (Match, Symbols, EntityId, EntityId) {
    let (game, s, factory) = contacts(surface, &[24]);
    let contact = one(&game, &s, "SPY");
    (game, s, factory, contact)
}

fn contacts(surface: u16, cells: &[i32]) -> (Match, Symbols, EntityId) {
    let paths = scenario();
    let s = paths[0].symbols.clone();
    let sims = (*paths).clone().map(new_match);
    let mut game = Match {
        frame: sims[0].frame() as usize,
        sims,
    };
    game.sims[0].set_presentation_enabled(true);
    let mut commands = vec![
        add(&s, "Power_Supply", 500),
        add(&s, "Economy_Credits", 9000),
        spawn(&s, DEFENDER, "NACNST", 3, 19),
        spawn(&s, DEFENDER, "NAWEAP", 8, 19),
        spawn(&s, DEFENDER, "NAPSIS_OnMap", 9, 5),
    ];
    commands.extend(cells.iter().map(|&x| spy_at(&s, surface, x)));
    game.step(&commands);
    let factory = one(&game, &s, "NAWEAP");
    game.step(&[command(&s, factory, "Ability_PlaceBuilding")]);
    game.place(factory);
    assert_eq!(game.sims[0].is_blueprint_pending(factory), Some(false));
    let spies = all(&game, &s, "SPY");
    assert_eq!(spies.len(), cells.len());
    game.until(99);
    for &contact in &spies {
        assert_eq!(
            game.sims[0].spatial_pose(contact).unwrap().surface_id,
            surface
        );
        assert!(!access(&game, contact).visible);
    }
    game.step(&[
        spawn(&s, DEFENDER, "SMCV", 24, 9),
        spawn(&s, DEFENDER, "SMCV", 23, 8),
    ]);
    assert_eq!(game.frame, 100);
    for &contact in &spies {
        assert!(access(&game, contact).identified);
    }
    check(&game, &s, [0; 3]);
    (game, s, factory)
}

#[test]
fn simultaneous_contacts_reserve_one_house_quota_through_the_actual_bay_release() {
    let (mut game, s, factory) = contacts(7, &[22, 23, 24]);
    let mut peaks = [0; 4];
    let mut actions = 0;
    let mut receipts = 0;
    let mut release = None;
    loop {
        let stats = game.sims[0].watch_stats();
        assert_eq!(stats.dropped, 0, "frame {}", game.frame);
        for sim in &game.sims[1..] {
            assert_eq!(sim.watch_stats(), stats);
        }
        for (peak, current) in
            peaks
                .iter_mut()
                .zip([stats.live_keys, stats.deadlines, stats.samples, stats.work])
        {
            *peak = current.max(*peak);
        }
        assert_eq!(stats.actions, usize::from(game.frame == 145));
        actions += stats.actions;
        receipts += stats.receipts;
        let queue = game.sims[0].production_queue(factory);
        if game.frame < 145 {
            assert!(queue.is_empty());
        } else if queue.is_empty() {
            let first = *release.get_or_insert(game.frame);
            if game.frame >= first + 60 {
                break;
            }
        } else {
            assert_eq!(queue.len(), 1);
            assert!(release.is_none());
        }
        assert!(game.frame < 1000);
        game.step(&[]);
    }
    eprintln!(
        "three deck contacts: peak [keys, deadlines, samples, work]={peaks:?}, actions={actions}, receipts={receipts}, release={release:?}"
    );
    assert_eq!(peaks[0], 3);
    assert_eq!(peaks[1], 3);
    assert_eq!(actions, 1);
    assert_eq!(receipts, 3, "accepted, committed and released exactly once");
    check(&game, &s, [1, 0, 1]);
    let tank = one(&game, &s, "HTNK");
    assert!(game.sims[0].has_tag(
        ScopeTarget::Entity(tank),
        s.tag("Test_BridgeReinforcement").unwrap()
    ));
    assert_eq!(
        game.sims[0].counter(
            ScopeTarget::House(DEFENDER),
            s.counter("Economy_Credits").unwrap()
        ),
        Some(8100)
    );
}

#[test]
fn an_identified_contact_below_the_bridge_does_not_start_the_deck_timer() {
    let (mut game, s, factory, below) = checkpoint(0);
    game.until(150);
    assert!(access(&game, below).identified);
    assert!(game.sims[0].production_queue_is_empty(factory));
    check(&game, &s, [0; 3]);
    game.step(&[spy(&s, 7)]);
    let deck = all(&game, &s, "SPY")
        .into_iter()
        .find(|&e| e != below)
        .unwrap();
    assert!(access(&game, deck).identified);
    assert_eq!(
        game.sims[0].position(below).unwrap().cell_floor(),
        game.sims[0].position(deck).unwrap().cell_floor()
    );
    game.until(195);
    assert!(game.sims[0].production_queue_is_empty(factory));
    game.step(&[]);
    assert_eq!(game.sims[0].production_queue(factory).len(), 1);
    check(&game, &s, [1, 0, 0]);
}

#[test]
fn loss_of_identification_at_144_or_before_dispatch_at_145_requires_a_fresh_hold() {
    for lost in [144, 145] {
        let (mut game, s, factory, contact) = checkpoint(7);
        game.until(lost - 1);
        game.step(&[add(&s, "Match_GridOutage", 1)]);
        let view = access(&game, contact);
        assert!(view.visible && !view.identified);
        game.step(&[add(&s, "Match_GridOutage", -1)]);
        assert!(access(&game, contact).identified);
        game.until(lost + 45);
        check(&game, &s, [0; 3]);
        assert!(game.sims[0].production_queue_is_empty(factory));
        game.step(&[]);
        assert_eq!(game.sims[0].production_queue(factory).len(), 1);
        check(&game, &s, [1, 0, 0]);
    }
}

#[test]
fn a_replacement_in_the_same_cell_cannot_inherit_an_expired_generation() {
    let (mut game, s, factory, contact) = checkpoint(7);
    game.until(144);
    game.step(&[Command::Despawn { entity: contact }, spy(&s, 7)]);
    let next = one(&game, &s, "SPY");
    assert_ne!(contact, next);
    assert!(access(&game, next).identified);
    game.until(189);
    check(&game, &s, [0; 3]);
    assert!(game.sims[0].production_queue_is_empty(factory));
    game.step(&[]);
    check(&game, &s, [1, 0, 0]);
}

#[test]
fn a_full_soviet_line_retries_admission_once_capacity_is_restored() {
    let (mut game, s, factory, _) = checkpoint(7);
    let build = s.ability("HTNK_Train").unwrap();
    let manager = scenario()[0].rules.abilities[build.0 as usize]
        .queue_manager
        .unwrap();
    let capacity = scenario()[0].rules.queue_managers[manager.0 as usize].capacity;
    game.until(143);
    let commands: Vec<_> = (0..capacity)
        .map(|_| command(&s, factory, "HTNK_Train"))
        .collect();
    game.step(&commands);
    let full = game.sims[0].production_queue(factory);
    assert_eq!(full.len(), commands.len());
    game.step(&[]);
    check(&game, &s, [0, 1, 0]);
    game.step(&[Command::CancelOperation {
        house: DEFENDER,
        operation: OperationId::HouseProduction {
            manager,
            order: full.last().unwrap().id,
        },
    }]);
    game.until(156);
    assert_eq!(game.sims[0].production_queue(factory).len() + 1, full.len());
    game.step(&[]);
    let current = game.sims[0].production_queue(factory);
    assert_eq!(current.len(), full.len());
    assert_ne!(current.last().unwrap().id, full.last().unwrap().id);
    game.until(190);
    check(&game, &s, [1, 1, 0]);
}

#[test]
fn recognition_at_100_orders_at_145_and_rewards_only_the_matching_bay_release() {
    let (mut game, s, factory, contact) = checkpoint(7);
    game.step(&[command(&s, factory, "HTNK_Train")]);
    let first = game.sims[0].production_queue(factory)[0].id;
    game.until(119);
    let scouts = all(&game, &s, "SMCV");
    game.step(&[Command::Despawn { entity: scouts[0] }]);
    assert!(access(&game, contact).identified);
    game.until(144);
    assert_eq!(game.sims[0].production_queue(factory).len(), 1);
    check(&game, &s, [0; 3]);
    game.step(&[]);
    assert_eq!(game.frame, 145);
    let orders = game.sims[0].production_queue(factory);
    assert_eq!(orders.len(), 2);
    assert_eq!(orders[0].id, first);
    assert_ne!(orders[1].id, first);
    assert_eq!(orders[0].ability, orders[1].ability);
    check(&game, &s, [1, 0, 0]);

    // Let the earlier player request finish. Its lifecycle must never be
    // taken as completion of the autonomous order for the same template.
    while game.frame < 1000 && all(&game, &s, "HTNK").is_empty() {
        game.step(&[]);
    }
    let tank = one(&game, &s, "HTNK");
    let award = s.tag("Test_BridgeReinforcement").unwrap();
    assert!(!game.sims[0].has_tag(ScopeTarget::Entity(tank), award));
    check(&game, &s, [1, 0, 0]);
    // Occupy every actual configured exit. The order still owns the line
    // while waiting for one of these tiles to become available.
    while game.sims[0].releasing_product(factory).is_some() || game.sims[0].exit_tethered(tank) {
        assert!(game.frame < 1100);
        game.step(&[]);
    }
    let manager = scenario()[0].rules.abilities[orders[1].ability.0 as usize]
        .queue_manager
        .unwrap();
    let exits = &scenario()[0].rules.queue_managers[manager.0 as usize].exit_offsets;
    let origin = game.sims[0].position(factory).unwrap().cell_floor();
    let exits = &exits[..1];
    let mut block = vec![Command::Despawn { entity: tank }];
    block.extend(
        exits
            .iter()
            .map(|&(dx, dy)| spawn(&s, DEFENDER, "TREE01", origin.x + dx, origin.y + dy)),
    );
    game.step(&block);
    let blockers = all(&game, &s, "TREE01");
    assert_eq!(blockers.len(), exits.len());
    while game.frame < 1900 && game.sims[0].releasing_product(factory).is_none() {
        game.step(&[]);
    }
    let blocked = game.frame + 80;
    game.until(blocked);
    assert_eq!(game.sims[0].releasing_product(factory), s.template("HTNK"));
    assert!(game.sims[0].production_queue_is_empty(factory));
    let inside = one(&game, &s, "HTNK");
    assert_eq!(game.sims[0].exit_product(factory), Some(inside));
    check(&game, &s, [1, 0, 1]);
    game.step(
        &blockers
            .into_iter()
            .map(|entity| Command::Despawn { entity })
            .collect::<Vec<_>>(),
    );
    game.until(blocked + 70);
    assert!(!game.sims[0].exit_tethered(inside));
    let released = one(&game, &s, "HTNK");
    assert!(game.sims[0].has_tag(ScopeTarget::Entity(released), award));
    assert!(game.sims[0].has_tag(
        ScopeTarget::Entity(factory),
        s.tag("Test_BridgeSupplier").unwrap()
    ));
    assert!(game.sims[0].production_queue_is_empty(factory));
    assert_eq!(
        game.sims[0].counter(
            ScopeTarget::House(DEFENDER),
            s.counter("Economy_Credits").unwrap()
        ),
        Some(7200)
    );
    check(&game, &s, [1, 0, 1]);

    // A fresh contact after the per-house reward cannot create a second order.
    game.step(&[Command::Despawn { entity: contact }, spy(&s, 7)]);
    game.until(blocked + 90);
    assert!(game.sims[0].production_queue_is_empty(factory));
    check(&game, &s, [1, 0, 1]);
}
