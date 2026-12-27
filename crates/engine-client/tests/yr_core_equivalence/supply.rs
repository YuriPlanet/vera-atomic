// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{ConditionId, CounterId, LandType};

fn counter(s: &Symbols, name: &str) -> CounterId {
    s.iter()
        .find(|sym| sym.kind == RuleKind::Counter && sym.name == name)
        .map(|sym| CounterId(sym.id))
        .unwrap()
}

fn draw(sim: &mut Sim, s: &Symbols, unit: EntityId, n: i64) {
    let counter = counter(s, "Crate_SupplyRoll");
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
        spawn(&s, PLAYER, "MTNK", 8, 8),
        spawn(&s, PLAYER, "E1", 9, 8),
    ])
    .unwrap();
    let tank = unit(&sim, &s, "MTNK");
    let member = unit(&sim, &s, "E1");
    for (n, bonus) in [
        (1, "State_SupplyArmor"),
        (2, "State_SupplyFire"),
        (6, "State_SupplySpeed"),
    ] {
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
        Some(engine_sim::FogCell::Visible)
    );
    assert_eq!(
        sim.fog_at(HouseId(1), CellCoord { x: 59, y: 45 }),
        Some(engine_sim::FogCell::Unexplored)
    );
    for tag in ["Rank_Veteran", "Rank_Elite"] {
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
            spawn(&s, HouseId(2), "Crate_LandSupply", 9, 8),
            spawn(&s, PLAYER, "MTNK", 8, 8),
        ])
        .unwrap();
        let before = sim
            .entities()
            .find(|&e| sim.owner(e) == Some(HouseId(2)))
            .unwrap();
        let tank = unit(&sim, &s, "MTNK");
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
        spawn(&s, PLAYER, "MTNK", 5, 5),
        spawn(&s, PLAYER, "HTNK", 42, 37),
        spawn(&s, HouseId(1), "E1", 44, 37),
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
    let collector = unit(&sim, &s, "MTNK");
    draw(&mut sim, &s, collector, 3);
    assert_eq!(sim.health(tank), Some((400, 400)));
}

fn field(side: u32, land: LandType, width: i32) -> (Match, Symbols) {
    let input = inputs();
    let s = input[0].symbols.clone();
    let ground = TerrainCell {
        ramp: 0,
        land_type: land as u8,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..width)
                .flat_map(|y| (0..width).map(move |x| (CellCoord { x, y }, ground)))
                .collect(),
        )
        .unwrap(),
    );
    let houses = vec![
        HouseSetup { side, alliance: 0 },
        HouseSetup {
            side: 1,
            alliance: 1,
        },
        HouseSetup {
            side: 0,
            alliance: 2,
        },
    ];
    let game = Match {
        sims: input.map(|p| Sim::try_new_on_map(p.rules, houses.clone(), map.clone()).unwrap()),
        frame: 0,
    };
    (game, s)
}

fn gate(game: &Match, s: &Symbols, collector: EntityId, name: &str) -> bool {
    let id = s
        .iter()
        .find(|sym| sym.kind == RuleKind::Condition && sym.name == name)
        .unwrap()
        .id;
    game.sims[0]
        .observe_entity_condition(PLAYER, collector, ConditionId(id), &mut 1024)
        .unwrap()
}

fn add(s: &Symbols, target: ScopeTarget, name: &str, delta: i64) -> Command {
    Command::AddCounter {
        target,
        counter: counter(s, name),
        delta,
    }
}

#[test]
fn rescue_requires_more_than_1500_bases_no_national_vehicle_and_no_counted_structures() {
    for (side, vehicle, other) in [(0, "AMCV", "SMCV"), (5, "SMCV", "PCV"), (9, "PCV", "AMCV")] {
        let (mut game, s) = field(side, LandType::Clear, 24);
        game.step(&[
            spawn(&s, PLAYER, "MTNK", 8, 8),
            spawn(&s, PLAYER, other, 13, 14),
            spawn(&s, PLAYER, "CAAIRP", 16, 16),
        ]);
        let tank = unit(&game.sims[0], &s, "MTNK");
        // A random vehicle reward can also yield a base unit. Check the actual
        // guaranteed-recovery gate, then exercise it on a real box.
        for (change, balance, eligible) in [(1499, 1499, false), (1, 1500, false), (1, 1501, true)]
        {
            game.step(&[add(
                &s,
                ScopeTarget::House(PLAYER),
                "Economy_Credits",
                change,
            )]);
            assert_eq!(funds(&game.sims[0], &s), balance);
            assert_eq!(
                gate(&game, &s, tank, "Crate_RescueBase"),
                eligible,
                "side={side}, funds={balance}"
            );
        }
        game.step(&[add(&s, ScopeTarget::Global, "Crate_WithBases", -1)]);
        assert!(!gate(&game, &s, tank, "Crate_RescueBase"));
        game.step(&[
            add(&s, ScopeTarget::Global, "Crate_WithBases", 1),
            spawn(&s, PLAYER, "GACNST", 2, 2),
        ]);
        assert!(!gate(&game, &s, tank, "Crate_RescueBase"));
        let yard = unit(&game.sims[0], &s, "GACNST");
        game.step(&[
            Command::Despawn { entity: yard },
            spawn(&s, HouseId(2), "Crate_LandSupply", 9, 8),
        ]);
        assert!(gate(&game, &s, tank, "Crate_RescueBase"));
        game.step(&[Command::Move {
            house: PLAYER,
            entities: vec![tank],
            target: CellCoord { x: 9, y: 8 },
            append: false,
        }]);
        game.until(50);
        assert_eq!(find(&game.sims[0], &s, vehicle).len(), 1, "side {side}");
        assert!(!gate(&game, &s, tank, "Crate_RescueBase"));
        assert_eq!(funds(&game.sims[0], &s), 1501);
    }
}

#[test]
fn water_beach_and_occupied_arena_convert_a_vehicle_to_cash_once() {
    for (land, width, name) in [
        (LandType::Water, 12, "HYD"),
        (LandType::Beach, 12, "MTNK"),
        (LandType::Clear, 1, "MTNK"),
    ] {
        let (mut game, s) = field(0, land, width);
        game.step(&[spawn(&s, PLAYER, name, 0, 0)]);
        let tank = unit(&game.sims[0], &s, name);
        assert_eq!(gate(&game, &s, tank, "Crate_NoUnitDrop"), width > 1);
        game.step(&[add(&s, ScopeTarget::Entity(tank), "Crate_SupplyRoll", 8)]);
        game.until(8);
        let sim = &game.sims[0];
        assert_eq!(sim.entities().count(), 1, "{land:?}");
        assert!((2000..=2900).contains(&funds(sim, &s)), "{land:?}");
        assert_eq!(
            sim.counter(ScopeTarget::Entity(tank), counter(&s, "Crate_SupplyRoll")),
            Some(0)
        );
    }
}

#[test]
fn terrain_selects_real_box_and_vehicle_limit_includes_flying_hulls() {
    for (land, name) in [
        (LandType::Water, "Crate_WaterSupply"),
        (LandType::Beach, "Crate_LandSupply"),
        (LandType::Clear, "Crate_LandSupply"),
    ] {
        let (mut game, s) = field(0, land, 14);
        game.step(&[spawn(&s, HouseId(2), "Crate_SupplySeed", 0, 0)]);
        game.until(4);
        let sim = &game.sims[0];
        let boxes = sim
            .entities()
            .filter(|&e| sim.owner(e) == Some(HouseId(2)))
            .collect::<Vec<_>>();
        assert_eq!(boxes.len(), 1);
        assert_eq!(sim.template(boxes[0]), s.template(name));
    }
    let (mut game, s) = field(0, LandType::Clear, 20);
    game.step(
        &(0..50)
            .map(|i| spawn(&s, PLAYER, "MTNK", i % 10, i / 10))
            .collect::<Vec<_>>(),
    );
    let tank = find(&game.sims[0], &s, "MTNK")[0];
    assert!(!gate(&game, &s, tank, "Crate_DropFull"));
    game.step(&[spawn(&s, PLAYER, "SHAD", 13, 13)]);
    assert!(gate(&game, &s, tank, "Crate_DropFull"));
    game.step(&[add(&s, ScopeTarget::Entity(tank), "Crate_SupplyRoll", 8)]);
    game.until(5);
    assert_eq!(game.sims[0].entities().count(), 51);
    assert!((2000..=2900).contains(&funds(&game.sims[0], &s)));
}
