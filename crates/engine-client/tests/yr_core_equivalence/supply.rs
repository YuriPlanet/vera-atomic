// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
fn draw(sim: &mut Sim, s: &Symbols, unit: EntityId, n: i64) {
    let id = |name| {
        s.iter()
            .find(|sym| sym.kind == RuleKind::Counter && sym.name == name)
            .map(|sym| engine_schema::CounterId(sym.id))
            .unwrap()
    };
    let counter = id("SupplyRoll");
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(unit),
        counter,
        delta: n,
    }])
    .unwrap();
    tick(sim, 2);
    assert_eq!(
        sim.counter(ScopeTarget::Entity(unit), counter),
        Some(0),
        "outcome {n}"
    );
}
#[test]
fn each_supply_result_uses_the_claimant_and_never_stacks_permanent_bonuses() {
    let (mut sim, s) = economy(0, 0, &[]);
    sim.step(&[
        spawn(&s, PLAYER, "GTNK", 8, 8),
        spawn(&s, PLAYER, "GI", 9, 8),
    ])
    .unwrap();
    let tank = unit(&sim, &s, "GTNK");
    let member = unit(&sim, &s, "GI");
    for (n, bonus) in [(1, "SupplyArmor"), (2, "SupplyFire"), (6, "SupplySpeed")] {
        draw(&mut sim, &s, tank, n);
        let status = s
            .iter()
            .find(|x| x.kind == RuleKind::Status && x.name == bonus)
            .unwrap()
            .id;
        for who in [member, tank] {
            assert!(
                sim.active_statuses(who).any(|id| id.0 == status),
                "{n}: {who:?}"
            );
        }
        let old = funds(&sim, &s);
        draw(&mut sim, &s, tank, n);
        assert!((2000..=2900).contains(&(funds(&sim, &s) - old)));
    }
    let old = funds(&sim, &s);
    draw(&mut sim, &s, tank, 4);
    assert!((2000..=2900).contains(&(funds(&sim, &s) - old)));
    draw(&mut sim, &s, tank, 5);
    assert_eq!(
        sim.fog_at(PLAYER, CellCoord { x: 59, y: 45 }),
        Some(engine_sim::FogCell::Fog)
    );
    assert_eq!(
        sim.fog_at(HouseId(1), CellCoord { x: 59, y: 45 }),
        Some(engine_sim::FogCell::Unexplored)
    );
    for tag in ["Veteran", "Elite"] {
        draw(&mut sim, &s, tank, 7);
        assert!(
            sim.has_tag(ScopeTarget::Entity(tank), s.tag(tag).unwrap()),
            "{tag}"
        );
    }
    draw(&mut sim, &s, tank, 8);
    assert_eq!(find(&sim, &s, "AMCV").len(), 1);
    let count = sim.entities().count();
    draw(&mut sim, &s, tank, 8);
    assert_eq!(sim.entities().count(), count + 1);
}
#[test]
fn contact_replenishes_and_expiry_replaces_the_same_quota() {
    for input in inputs() {
        let (mut sim, s) = match_with_houses(input, 0, 1600, &[], true);
        sim.step(&[
            spawn(&s, HouseId(2), "LandSupply", 9, 8),
            spawn(&s, PLAYER, "GTNK", 8, 8),
        ])
        .unwrap();
        let before = sim
            .entities()
            .find(|&e| sim.owner(e) == Some(HouseId(2)))
            .unwrap();
        let tank = unit(&sim, &s, "GTNK");
        sim.step(&[Command::Move {
            house: PLAYER,
            entities: vec![tank],
            target: CellCoord { x: 9, y: 8 },
            append: false,
        }])
        .unwrap();
        tick(&mut sim, 30);
        assert!(!sim.is_alive(before));
        assert_eq!(find(&sim, &s, "AMCV").len(), 1);
        let boxes = |sim: &Sim| {
            sim.entities()
                .filter(|&e| sim.owner(e) == Some(HouseId(2)))
                .collect::<Vec<_>>()
        };
        let first = boxes(&sim);
        assert_eq!(first.len(), 1);
        tick(&mut sim, 2701);
        let next = boxes(&sim);
        assert_eq!(next.len(), 1);
        assert_ne!(next, first);
    }
}

#[test]
fn house_recovery_reaches_a_remote_wounded_unit() {
    let (mut sim, s) = economy(0, 0, &[]);
    sim.step(&[
        spawn(&s, PLAYER, "GTNK", 5, 5),
        spawn(&s, PLAYER, "HTNK", 42, 37),
        spawn(&s, HouseId(1), "GI", 44, 37),
    ])
    .unwrap();
    let tank = unit(&sim, &s, "HTNK");
    for _ in 0..65 {
        if sim.health(tank).unwrap().0 < 400 {
            break;
        }
        tick(&mut sim, 1);
    }
    assert!(sim.health(tank).unwrap().0 < 400);
    let enemy = sim.entities().find(|&id| sim.owner(id) == Some(HouseId(1)));
    if let Some(entity) = enemy {
        sim.step(&[Command::Despawn { entity }]).unwrap();
    }
    let collector = unit(&sim, &s, "GTNK");
    draw(&mut sim, &s, collector, 3);
    assert_eq!(sim.health(tank), Some((400, 400)));
}
