// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn fresh_scan_after_a_full_delivery_prefers_a_newly_opened_field_to_a_live_old_one() {
    let mut deposits: Vec<_> = (30..34).map(|x| (x, 11, "TileResource_GemField")).collect();
    deposits.push((21, 14, "TileResource_OreField"));
    let paths = inputs();
    let s = &paths[0].symbols;
    for (side, mcv, deploy, depot, miner, amount, cargo) in [
        (
            0,
            "AMCV",
            "AMCV_Deploy",
            "GAREFN",
            "CMIN",
            20,
            "Counter_ChronoGem",
        ),
        (
            5,
            "SMCV",
            "SMCV_Deploy",
            "NAREFN",
            "HARV",
            40,
            "Counter_WarGem",
        ),
    ] {
        let mut game = Match {
            sims: paths
                .clone()
                .map(|input| match_with(input, side, 0, &deposits).0),
            frame: 1,
        };
        let by_name = |game: &Match, name: &str| unit(&game.sims[0], s, name);
        let activate = |game: &Match, name: &str, ability: &str| Command::RequestAbility {
            house: PLAYER,
            caster: by_name(game, name).into(),
            ability: s.ability(ability).unwrap(),
        };
        game.step(&[
            spawn(s, PLAYER, mcv, 11, 11),
            spawn(s, PLAYER, "HTNK", 21, 14),
            // A forced first trip must be accepted by the same visibility gate as a real click.
            spawn(s, PLAYER, "E2", 30, 9),
        ]);
        game.step(&[activate(&game, mcv, deploy)]);
        game.step(&[spawn(s, PLAYER, depot, 15, 10)]);
        let plant = by_name(&game, depot);
        game.step(&[activate(&game, depot, "Ability_PlaceBuilding")]);
        game.place(plant);
        game.until(12);
        let vehicle = by_name(&game, miner);
        let gems = resource(s, "TileResource_GemField");
        let ore = resource(s, "TileResource_OreField");
        let first = CellCoord { x: 30, y: 11 };
        assert_eq!(
            game.sims[0].fog_at(PLAYER, first),
            Some(engine_sim::FogCell::Visible)
        );
        game.step(&[Command::Gather {
            house: PLAYER,
            entities: vec![vehicle],
            resource: gems,
            target: Some(first),
        }]);
        let gems_on_board = |game: &Match| {
            game.sims[0]
                .counter(ScopeTarget::Entity(vehicle), s.counter(cargo).unwrap())
                .unwrap()
        };
        let mut last = None;
        // The slower return drives 28 cells at 10/256, plus 40 x 19 loading frames,
        // acceleration, turning and alignment. Allow up to two minutes at 15 TPS.
        for _ in 0..1800 {
            let sim = &game.sims[0];
            if sim.route_service_ticks(vehicle).is_some() {
                break;
            }
            if sim
                .route_activity(vehicle)
                .is_some_and(|(loading, _)| loading.is_some())
            {
                last = Some(sim.position(vehicle).unwrap().cell_floor());
            }
            game.step(&[]);
        }
        assert_eq!(
            game.sims[0].route_delivery(vehicle),
            Some((plant, true)),
            "{miner} at {:?}, last field {last:?}, gems {}",
            game.sims[0].position(vehicle),
            gems_on_board(&game)
        );
        eprintln!("{miner} reached the dock at frame {}", game.frame);
        assert_eq!(gems_on_board(&game), amount);
        let old = last.unwrap();
        let before = game.sims[0].tile_resource(old, gems).unwrap();
        assert!(before > 0 && old.x >= 30);
        game.step(&[Command::Despawn {
            entity: by_name(&game, "HTNK"),
        }]);
        for _ in 0..300 {
            game.step(&[]);
            if game.sims[0]
                .route_activity(vehicle)
                .is_some_and(|(loading, _)| loading.is_some())
            {
                break;
            }
        }
        let sim = &game.sims[0];
        assert_eq!(funds(sim, s), 50 * amount);
        assert_eq!(gems_on_board(&game), 0);
        let next = sim.position(vehicle).unwrap().cell_floor();
        assert_eq!(
            next,
            CellCoord { x: 21, y: 14 },
            "{miner}: returned to {next:?} despite a closer field"
        );
        assert_eq!(sim.gather_resource(vehicle), Some(ore));
        assert_eq!(sim.tile_resource(old, gems), Some(before));
        game.until(game.frame + 21);
        assert!(
            game.sims[0]
                .route_activity(vehicle)
                .is_some_and(|(_, carrying)| carrying)
        );
    }
}
