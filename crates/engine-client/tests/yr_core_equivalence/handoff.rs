// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
const OTHER: HouseId = HouseId(1);

fn fixture(side: u32, setup: impl Fn(&mut Sim, &Symbols)) -> (Match, Symbols) {
    with_players(side, 2, setup)
}
fn with_players(side: u32, houses: u32, setup: impl Fn(&mut Sim, &Symbols)) -> (Match, Symbols) {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(|input| {
            let (mut sim, s) = match_roster(input, side, 10000, &[], houses);
            setup(&mut sim, &s);
            sim
        }),
        frame: 0,
    };
    for (sim, n) in m.sims.iter_mut().zip([1, 4, 8]) {
        assert!(sim.set_simulation_workers(n));
        sim.set_presentation_enabled(n == 4);
    }
    m.check();
    (m, s)
}

fn shield(sim: &mut Sim, s: &Symbols) {
    sim.step(&[spawn(s, PLAYER, "SMCV", 11, 11)]).unwrap();
    request(sim, s, unit(sim, s, "SMCV"), "SMCV_Deploy");
    sim.step(&[
        spawn(s, PLAYER, "NAIRON", 2, 2),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Supply").unwrap(),
            delta: 200,
        },
    ])
    .unwrap();
    let tower = unit(sim, s, "NAIRON");
    place(sim, s, tower, 15, 10);
    tick(sim, 4500);
    sim.step(&[spawn(s, PLAYER, "MIND", 28, 22)]).unwrap();
    super::support::dispatch(sim, s, tower, "IronCurtainSpecial");
}

#[test]
fn final_overload_band_does_not_wrap_at_fifty_and_releases_every_survivor() {
    for (count, remaining) in [(50, 50), (51, 51), (51, 50), (51, 10)] {
        let (mut m, s) = fixture(5, shield);
        let source = unit(&m.sims[0], &s, "MIND");
        let orders: Vec<_> = (-4..=4)
            .flat_map(|x| (-4..=4).map(move |y| (x, y)))
            .filter(|&(x, y)| x != 0 || y != 0)
            .take(count)
            .map(|(x, y)| spawn(&s, OTHER, "AMCV", 28 + x, 22 + y))
            .collect();
        m.step(&orders);
        m.until(700);
        let targets = find(&m.sims[0], &s, "AMCV");
        assert_eq!(targets.len(), count, "{:?}", m.sims[0].diagnostics());
        assert_eq!(m.sims[0].owner_link_count(source), count);
        assert_eq!(m.sims[0].health(source), Some((500, 500)));
        m.until(777);
        assert_eq!(m.sims[0].health(source), Some((500, 500)));
        assert_eq!(m.sims[0].owner_link_count(source), count);
        let mut survivors = targets;
        let removals: Vec<_> = survivors
            .drain(remaining..)
            .map(|entity| Command::Despawn { entity })
            .collect();
        m.step(&removals);
        if remaining == 10 {
            assert_eq!(m.sims[0].owner_link_count(source), 10);
            assert_eq!(m.sims[0].health(source), Some((400, 500)));
            m.until(837);
            assert_eq!(m.sims[0].health(source), Some((400 + 4, 500)));
            m.step(&[]);
            // The fifth +1 recovery pulse and the second -100 hit share this frame.
            assert_eq!(m.sims[0].health(source), Some((300 + 5, 500)));
            m.step(&[Command::Despawn { entity: source }]);
        }
        assert!(m.sims[0].health(source).is_none());
        for id in survivors {
            assert_eq!(m.sims[0].owner(id), Some(OTHER));
            assert!(!m.sims[0].owner_bound(id));
        }
        assert!(!m.sims[0].has_owner_links());
    }
}

fn twins(sim: &mut Sim, s: &Symbols) {
    sim.step(&[spawn(s, PLAYER, "AMCV", 11, 11)]).unwrap();
    request(sim, s, unit(sim, s, "AMCV"), "AMCV_Deploy");
    for (name, x, y) in [("GAPOWR", 15, 10), ("GAWEAP", 10, 5), ("GAWEAP", 10, 15)] {
        sim.step(&[spawn(s, PLAYER, name, 2, 2)]).unwrap();
        let id = find(sim, s, name)
            .into_iter()
            .find(|&id| sim.is_blueprint_pending(id) == Some(true))
            .unwrap();
        place(sim, s, id, x, y);
        assert_eq!(sim.is_blueprint_pending(id), Some(false));
    }
    tick(sim, 16);
    for id in find(sim, s, "GAWEAP") {
        assert_eq!(
            sim.modifier_factor(id, engine_schema::ModifierKind::BuildSpeed),
            Some(5 << 30)
        );
    }
}

// The order and payer survive a handoff. Re-sample the finish time once the
// surviving factory has lost its second line's contribution.
fn single_line_finish(
    m: &mut Match,
    factory: EntityId,
    order: engine_sim::ProductionOrderSnapshot,
) -> u64 {
    advance(m, m.sims[0].frame() + 16);
    let queue = m.sims[0].production_queue(factory);
    assert_eq!(queue.len(), 1);
    assert_eq!(
        queue[0],
        engine_sim::ProductionOrderSnapshot {
            due_frame: queue[0].due_frame,
            ..order
        }
    );
    assert_eq!(
        m.sims[0].modifier_factor(factory, engine_schema::ModifierKind::BuildSpeed),
        Some(1 << 32)
    );
    queue[0].due_frame.unwrap()
}

fn money(m: &Match, s: &Symbols) -> [i64; 2] {
    [PLAYER, OTHER].map(|h| {
        m.sims[0]
            .counter(ScopeTarget::House(h), s.counter("Economy_Credits").unwrap())
            .unwrap()
    })
}
fn request_order(m: &mut Match, s: &Symbols, id: EntityId) {
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: id.into(),
        ability: s.ability("MTNK_Train").unwrap(),
    }]);
}
fn take(m: &mut Match, s: &Symbols, factory: EntityId) -> EntityId {
    m.step(&[spawn(s, OTHER, "YURIPR", 10, 2)]);
    let source = m.sims[0]
        .entities()
        .find(|&id| m.sims[0].template(id) == s.template("YURIPR"))
        .unwrap();
    // Production sites are not passive threats. Order the capture explicitly.
    m.step(&[Command::Attack {
        house: OTHER,
        entities: vec![source],
        target: factory,
    }]);
    for _ in 0..12 {
        if m.sims[0].owner(factory) == Some(OTHER) {
            break;
        }
        m.step(&[]);
    }
    assert_eq!(m.sims[0].owner(factory), Some(OTHER));
    assert_eq!(m.sims[0].owner_link_count(source), 1);
    source
}

#[test]
fn only_the_paid_exit_moves_between_two_house_queues() {
    let (mut m, s) = fixture(0, twins);
    // Keep the product's new owner in the match after the temporary lease ends.
    m.step(&[spawn(&s, OTHER, "PCV", 45, 35)]);
    let ids = find(&m.sims[0], &s, "GAWEAP");
    let (a, b) = (ids[0], ids[1]);
    let [old, rival] = money(&m, &s);
    request_order(&mut m, &s, a);
    request_order(&mut m, &s, b);
    let q = m.sims[0].production_queue(a);
    assert_eq!(q.len(), 2);
    let finish = q[0].due_frame.unwrap();
    advance(&mut m, finish);
    assert_eq!(m.sims[0].releasing_product(a), s.template("MTNK"));
    let source = take(&mut m, &s, a);
    let incoming = m.sims[0].production_queue(a);
    let original = m.sims[0].production_queue(b);
    assert_eq!(incoming.len(), 1);
    assert_eq!(incoming[0].id, q[0].id);
    assert_eq!(incoming[0].initiator_house, OTHER);
    assert_eq!(incoming[0].due_frame, Some(finish + 39));
    assert_eq!(incoming[0].payer, None);
    assert_eq!(original.len(), 1);
    assert_eq!(original[0].id, q[1].id);
    assert_eq!(original[0].initiator_house, PLAYER);
    assert_eq!(original[0].payer, q[1].payer);

    assert_eq!(money(&m, &s), [old - 700, rival]);
    advance(&mut m, finish + 38);
    assert!(tanks(&m, &s).is_empty());
    m.step(&[]);
    assert_eq!(tanks(&m, &s), [OTHER]);
    assert!(m.sims[0].production_queue(a).is_empty());
    let next = single_line_finish(&mut m, b, original[0]);
    advance(&mut m, next + 38);
    assert_eq!(tanks(&m, &s), [OTHER]);
    m.step(&[]);
    let owners = tanks(&m, &s);
    assert_eq!(owners.len(), 2);
    assert!(owners.contains(&PLAYER) && owners.contains(&OTHER));
    assert_eq!(money(&m, &s), [old - 1400, rival]);
    m.step(&[Command::Despawn { entity: source }]);
    assert_eq!(m.sims[0].owner(a), Some(PLAYER));
    assert_eq!(tanks(&m, &s), owners);
    assert!(m.sims[0].production_queue(a).is_empty());
}

fn advance(m: &mut Match, frame: u64) {
    while m.sims[0].frame() < frame {
        m.step(&[]);
    }
    assert_eq!(m.sims[0].frame(), frame);
}

fn tanks(m: &Match, s: &Symbols) -> Vec<HouseId> {
    let sim = &m.sims[0];
    sim.entities()
        .filter(|&id| sim.template(id) == s.template("MTNK"))
        .map(|id| sim.owner(id).unwrap())
        .collect()
}

#[test]
fn blocked_paid_release_survives_repeated_transfers_without_reopening_payment() {
    let (mut m, s) = fixture(0, twins);
    let ids = find(&m.sims[0], &s, "GAWEAP");
    let (a, b) = (ids[0], ids[1]);
    let [old, rival] = money(&m, &s);
    request_order(&mut m, &s, a);
    let order = m.sims[0].production_queue(a)[0];
    let blocks = [(15, 6), (10, 8), (15, 5), (9, 5), (10, 4)]
        .map(|(x, y)| spawn(&s, PLAYER, "TREE01", x, y));
    m.step(&blocks);
    let trees = find(&m.sims[0], &s, "TREE01");
    assert_eq!(trees.len(), 5);
    advance(&mut m, order.due_frame.unwrap() + 43);
    assert!(tanks(&m, &s).is_empty());
    for _ in 0..2 {
        let source = take(&mut m, &s, a);
        assert!(m.sims[0].production_queue(b).is_empty());
        assert_eq!(m.sims[0].production_queue(a)[0].id, order.id);
        m.step(&[Command::Despawn { entity: source }]);
        assert_eq!(m.sims[0].owner(a), Some(PLAYER));
        let shared = m.sims[0].production_queue(b);
        assert_eq!(shared.len(), 1);
        assert_eq!(shared[0].id, order.id);
        assert_eq!(shared[0].payer, None);
        assert_eq!(money(&m, &s), [old - 700, rival]);
        assert!(tanks(&m, &s).is_empty());
    }
    m.step(&[Command::Despawn { entity: trees[0] }]);
    for _ in 0..50 {
        m.step(&[]);
    }
    assert_eq!(tanks(&m, &s), [PLAYER]);
    assert!(m.sims[0].production_queue(b).is_empty());
    assert_eq!(money(&m, &s), [old - 700, rival]);
}

#[test]
fn unfinished_work_stays_with_the_surviving_factory() {
    let (mut m, s) = fixture(0, twins);
    let ids = find(&m.sims[0], &s, "GAWEAP");
    let (a, b) = (ids[0], ids[1]);
    let [old, rival] = money(&m, &s);
    request_order(&mut m, &s, a);
    let q = m.sims[0].production_queue(a);
    m.until(300);
    assert!(money(&m, &s)[0] < old);
    let source = take(&mut m, &s, a);
    assert!(m.sims[0].production_queue(a).is_empty());
    assert_eq!(m.sims[0].production_queue(b), q);
    m.step(&[Command::Despawn { entity: a }]);
    assert_eq!(m.sims[0].owner_link_count(source), 0);
    assert_eq!(m.sims[0].production_queue(b), q);
    let finish = single_line_finish(&mut m, b, q[0]);
    assert!(finish > q[0].due_frame.unwrap());
    advance(&mut m, finish + 39);
    assert_eq!(tanks(&m, &s), [PLAYER]);
    assert_eq!(money(&m, &s), [old - 700, rival]);
}

#[test]
fn destruction_of_transferred_exit_does_not_refund_or_cancel_the_other_line() {
    let (mut m, s) = fixture(0, twins);
    let ids = find(&m.sims[0], &s, "GAWEAP");
    let (a, b) = (ids[0], ids[1]);
    let [old, rival] = money(&m, &s);
    let start = m.sims[0].frame();
    request_order(&mut m, &s, a);
    request_order(&mut m, &s, b);
    let q = m.sims[0].production_queue(a);
    advance(&mut m, q[0].due_frame.unwrap());
    // The second order is queued (no deadline) until the first exit
    // changes owner. Compare with the actual duration of the same product
    // on the paired line, independent of the factory bonus polling phase.
    assert_eq!(q[1].due_frame, None);
    let paired_ticks = q[0].due_frame.unwrap() - start;
    let source = take(&mut m, &s, a);
    let other = m.sims[0].production_queue(b);
    assert_eq!(other[0].id, q[1].id);
    let resumed = m.sims[0].frame();
    m.step(&[Command::Despawn { entity: a }]);
    assert_eq!(m.sims[0].owner_link_count(source), 0);
    let finish = single_line_finish(&mut m, b, other[0]);
    assert!(finish > resumed + paired_ticks);
    advance(&mut m, finish + 39);
    assert_eq!(tanks(&m, &s), [PLAYER]);
    assert_eq!(money(&m, &s), [old - 1400, rival]);
}

#[test]
fn four_contenders_cannot_duplicate_a_paid_release() {
    let (mut m, s) = with_players(0, 5, twins);
    let a = find(&m.sims[0], &s, "GAWEAP")[0];
    let [old, _] = money(&m, &s);
    request_order(&mut m, &s, a);
    let order = m.sims[0].production_queue(a)[0];
    let finish = order.due_frame.unwrap();
    advance(&mut m, finish);
    let challenges = [(1, 8), (2, 10), (3, 12), (4, 14)]
        .map(|(house, x)| spawn(&s, HouseId(house), "YURIPR", x, 2));
    let bases = (1..=4).map(|h| spawn(&s, HouseId(h), "PCV", 43 + h as i32 * 3, 35));
    m.step(&challenges.into_iter().chain(bases).collect::<Vec<_>>());
    let sim = &m.sims[0];
    let owners: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == s.template("YURIPR"))
        .collect();
    assert_eq!(owners.len(), 4);
    // Initial automatic scans are intentionally staggered. Issue four real
    // simultaneous orders so the contested handoff still tests one bucket.
    let orders = owners
        .iter()
        .map(|&id| Command::Attack {
            house: sim.owner(id).unwrap(),
            entities: vec![id],
            target: a,
        })
        .collect::<Vec<_>>();
    m.step(&orders);
    let sim = &m.sims[0];
    let winner = sim.owner(a).unwrap();
    assert_eq!(winner, OTHER);
    for &id in &owners {
        assert_eq!(
            sim.owner_link_count(id),
            usize::from(sim.owner(id) == Some(winner))
        );
    }
    let queue = sim.production_queue(a);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].id, order.id);
    assert_eq!(queue[0].initiator_house, winner);
    assert_eq!(queue[0].payer, None);
    // Release the losing manual targets before a product appears. The
    // surviving lease must not be contested a second time.
    let stops = owners
        .iter()
        .map(|&id| Command::Stop {
            house: sim.owner(id).unwrap(),
            entities: vec![id],
        })
        .collect::<Vec<_>>();
    m.step(&stops);
    advance(&mut m, finish + 38);
    assert!(tanks(&m, &s).is_empty());
    m.step(&[]);
    // The next challenger can capture the vehicle in its first live frame.
    // Its saved owner must still be the one who released the product.
    let sim = &m.sims[0];
    assert_eq!(tanks(&m, &s), [HouseId(2)]);
    let product = sim
        .entities()
        .find(|&id| sim.template(id) == s.template("MTNK"))
        .unwrap();
    let Some(engine_sim::OwnerBinding::Temporary { source, since }) = sim.owner_binding(product)
    else {
        panic!("expected a new, independent control link")
    };
    assert_eq!(since, finish + 39);
    assert_eq!(sim.owner(source), Some(HouseId(2)));
    assert_eq!(sim.owner(a), Some(winner));
    assert_eq!(sim.owner_link_count(source), 1);
    m.step(
        &owners
            .into_iter()
            .map(|entity| Command::Despawn { entity })
            .collect::<Vec<_>>(),
    );
    assert_eq!(m.sims[0].owner(a), Some(PLAYER));
    assert!(!m.sims[0].has_owner_links());
    assert_eq!(tanks(&m, &s), [winner]);
    assert_eq!(m.sims[0].owner(product), Some(winner));
    for i in 0..=4 {
        assert_eq!(
            m.sims[0].counter(
                ScopeTarget::House(HouseId(i)),
                s.counter("Economy_Credits").unwrap()
            ),
            Some(if i == 0 { old - 700 } else { 0 })
        );
    }
}
