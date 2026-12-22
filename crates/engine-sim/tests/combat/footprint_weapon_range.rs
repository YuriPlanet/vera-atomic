// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

fn center(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn setup(range: u32, shooter_x: i32, shooter_y: i32) -> (Sim, EntityId, EntityId) {
    let ini = format!(
        "[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.5\n\
[Entity:Shooter]\nLocomotor=Track\nVitality.MaxHP=100\nAbilities=Fire\n\
[Entity:Building]\nFootprint=Rect(2,2)\nVitality.MaxHP=200\n\
[SearchArea:Range]\nRadius={range}\n\
[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,10)\n"
    );
    let compiled = compile_ini("footprint-weapon-range.ini", &ini).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let building = compiled.symbols.template("Building").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: shooter,
            house: HouseId(0),
            position: center(shooter_x, shooter_y),
        },
        Command::Spawn {
            template: building,
            house: HouseId(1),
            position: center(4, 2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    (sim, ids[0], ids[1])
}

#[test]
fn automatic_weapon_finds_far_corner_when_anchor_is_outside_range() {
    let (sim, _, target) = setup(2, 7, 3);
    // Anchor is sqrt(10) cells away; occupied corner (5, 3) is two cells away.
    assert_eq!(sim.health(target), Some((190, 200)));
}

#[test]
fn ordered_and_forced_attacks_move_to_the_nearest_edge_and_stop_to_fire() {
    for forced in [false, true] {
        let (mut sim, shooter, target) = setup(1, 8, 2);
        let command = if forced {
            Command::ForceAttack {
                house: HouseId(0),
                entities: vec![shooter],
                target: AbilityTarget::Entity(target),
            }
        } else {
            Command::Attack {
                house: HouseId(0),
                entities: vec![shooter],
                target,
            }
        };
        sim.step(&[command]).unwrap();
        for _ in 0..25 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(shooter), Some(center(6, 2)), "forced={forced}");
        assert!(sim.health(target).unwrap().0 < 200, "forced={forced}");
    }
}

#[test]
fn unused_footprint_and_dense_unarmed_decorations_do_not_exhaust_weapon_budget() {
    let ini = "[Entity:Shooter]\nAbilities=Fire\n[Entity:Target]\nVitality.MaxHP=100\n[Entity:Decoration]\n[Entity:UnusedBuilding]\nVitality.MaxHP=100\nFootprint=Rect(2,2)\n[SearchArea:Range]\nRadius=32\n[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,10)\n";
    let compiled = compile_ini("dense-decoration.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..70)
                .flat_map(|y| {
                    (0..70).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    let template = |name| compiled.symbols.template(name).unwrap();
    let mut commands = vec![
        Command::Spawn {
            template: template("Shooter"),
            house: HouseId(0),
            position: center(35, 35),
        },
        Command::Spawn {
            template: template("Target"),
            house: HouseId(1),
            position: center(36, 35),
        },
    ];
    commands.extend(
        (0..70)
            .flat_map(|y| (0..70).map(move |x| (x, y)))
            .filter(|&(x, y)| (x, y) != (35, 35) && (x, y) != (36, 35))
            .take(3000)
            .map(|(x, y)| Command::Spawn {
                template: template("Decoration"),
                house: HouseId(0),
                position: center(x, y),
            }),
    );
    sim.step(&commands).unwrap();
    let target = sim.entities().nth(1).unwrap();
    assert_eq!(sim.health(target), Some((90, 100)));
    assert!(sim.weapon_diagnostics().is_empty());
}
