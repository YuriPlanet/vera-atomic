// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One command stream exercises support, altitude and contact provenance
//! across all three exports, including a presentation-enabled observer.
use super::*;
use engine_map::{SurfaceCell, SurfaceId, SurfaceNode};
use engine_sim::{Layer, SurfaceTarget};

#[test]
fn deck_fire_hover_and_overflight_match_on_all_three_paths() {
    let inputs = inputs();
    let symbols = inputs[0].symbols.clone();
    let cell = |x, y| CellCoord { x, y };
    let base = TerrainCell {
        height: 0,
        ramp: 0,
        edges: 15,
        blocked: false,
        land_type: 0,
    };
    let deck = |x, y| SurfaceNode {
        cell: cell(x, y),
        surface: SurfaceId(7),
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..32)
                .flat_map(|x| (0..24).map(move |y| (cell(x, y), base)))
                .collect(),
        )
        .unwrap()
        .with_topology(
            (12..=18)
                .flat_map(|x| {
                    (11..=13).map(move |y| SurfaceCell {
                        node: deck(x, y),
                        terrain: TerrainCell { height: 4, ..base },
                    })
                })
                .collect(),
            Vec::new(),
        )
        .unwrap(),
    );
    let mut game = Match {
        sims: inputs.map(|input| {
            Sim::try_new_on_map(
                input.rules,
                vec![HouseSetup {
                    side: 0,
                    alliance: 0,
                }],
                map.clone(),
            )
            .unwrap()
        }),
        frame: 0,
    };
    game.sims[1].set_presentation_enabled(true);
    let house = HouseId(0);
    let on_deck = |name: &str, x, y| {
        let Command::Spawn {
            template, position, ..
        } = spawn(&symbols, house, name, x, y)
        else {
            unreachable!()
        };
        Command::SpawnOnSurface {
            house,
            template,
            position,
            surface_id: 7,
        }
    };
    game.step(&[
        on_deck("HTNK", 13, 12),
        on_deck("GTNK", 17, 12),
        spawn(&symbols, house, "GTNK", 17, 12),
        on_deck("LCRF", 12, 13),
        spawn(&symbols, house, "SHAD", 9, 11),
    ]);
    let find = |name: &str, layer| {
        game.sims[0]
            .entities()
            .find(|&id| {
                game.sims[0].template(id) == symbols.template(name)
                    && game.sims[0].spatial_pose(id).unwrap().surface_id == layer
            })
            .unwrap()
    };
    let (shooter, hit, safe) = (find("HTNK", 7), find("GTNK", 7), find("GTNK", 0));
    let (hover, lift) = (find("LCRF", 7), find("SHAD", 0));
    let position = game.sims[0].position(hit).unwrap();
    let target = AbilityTarget::Surface(SurfaceTarget {
        node: deck(17, 12),
        position,
    });
    game.step(&[
        Command::ForceAttack {
            house,
            entities: vec![shooter],
            target,
        },
        Command::Move {
            house,
            entities: vec![lift],
            target: cell(21, 11),
            append: false,
        },
    ]);
    let z = 4 * engine_math::TERRAIN_LEVEL_Q32;
    game.until(35);
    assert_eq!(game.sims[0].health(hit), Some((210, 300)));
    assert_eq!(game.sims[0].health(safe), Some((300, 300)));
    assert!(game.sims[0].spatial_pose(hover).unwrap().z.to_bits() > z);
    let mut over = false;
    while game.frame < 250 {
        game.step(&[]);
        let pose = game.sims[0].spatial_pose(lift).unwrap();
        if (12..=18).contains(&pose.position.cell_floor().x) {
            assert!(pose.z.to_bits() >= z);
            over = true;
        }
    }
    let end = game.sims[0].spatial_pose(lift).unwrap();
    assert!(over);
    assert_eq!(
        (end.position.cell_floor(), end.layer),
        (cell(21, 11), Layer::Ground)
    );
}

#[test]
fn landing_and_managed_strafe_share_the_same_clock_on_all_three_paths() {
    let inputs = inputs();
    let symbols = inputs[0].symbols.clone();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..32)
                .flat_map(|x| {
                    (0..32).map(move |y| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 0,
                                ramp: 0,
                                edges: 15,
                                blocked: false,
                                land_type: if y < 16 { 3 } else { 0 },
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut game = Match {
        sims: inputs.map(|input| {
            Sim::try_new_on_map(
                input.rules,
                vec![
                    HouseSetup {
                        side: 0,
                        alliance: 0,
                    },
                    HouseSetup {
                        side: 5,
                        alliance: 1,
                    },
                ],
                map.clone(),
            )
            .unwrap()
        }),
        frame: 0,
    };
    game.sims[1].set_presentation_enabled(true);
    let house = HouseId(0);
    let other = HouseId(1);
    game.step(&[
        spawn(&symbols, house, "CARRIER", 6, 6),
        spawn(&symbols, other, "CARRIER", 13, 6),
        spawn(&symbols, other, "SCHP", 22, 24),
    ]);
    let sim = &game.sims[0];
    let find = |owner, name: &str| {
        sim.entities()
            .find(|&id| sim.owner(id) == Some(owner) && sim.template(id) == symbols.template(name))
            .unwrap()
    };
    let carrier = find(house, "CARRIER");
    let target = find(other, "CARRIER");
    let gunship = find(other, "SCHP");
    let hp = sim.health(target).unwrap().0;
    game.step(&[
        Command::Attack {
            house,
            entities: vec![carrier],
            target,
        },
        Command::RequestAbility {
            house: other,
            caster: gunship.into(),
            ability: symbols.ability("SCHPDeploy").unwrap(),
        },
    ]);
    let mut peak = 0;
    let mut launches = 0;
    let bomb = symbols.template("HornetBombRound").unwrap();
    while game.frame < 250 {
        game.step(&[]);
        let sim = &game.sims[1];
        let active = sim
            .entities()
            .filter(|&id| {
                sim.owner(id) == Some(house)
                    && sim.template(id) == symbols.template("HORNET")
                    && sim.spatial_pose(id).is_some()
            })
            .count();
        peak = peak.max(active);
        launches += sim.presentation_events().iter().filter(|event| matches!(
            event, engine_sim::PresentationEvent::ProjectileLaunched { template, .. } if *template == bomb
        )).count();
    }
    let sim = &game.sims[0];
    assert_eq!(sim.template(gunship), symbols.template("SCHPDEPL"));
    assert_eq!(peak, 3);
    assert!(launches > 0);
    assert!(sim.health(target).unwrap().0 < hp);
}
