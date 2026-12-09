// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const INPUT: &str =
    include_str!("../../../engine-schema/tests/fixtures/rule_compiler/01_weapons.ini");

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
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
    )
}
fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits(1_i64 << 31),
    }
}

#[test]
fn golden_weapon_abilities_select_launch_fly_and_apply_named_impact_events() {
    let compiled = compile_ini("01_weapons.ini", INPUT).unwrap();
    let ground_projectile = compiled.symbols.template("Proj_120mm_Entity").unwrap();
    let air_projectile = compiled.symbols.template("Proj_Flak_Entity").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    let commands: Vec<_> = [
        ("HTNK_EX", 0, 0),
        ("ProtectedTarget", 1, 1),
        ("GroundTarget", 1, 3),
        ("AirTarget", 1, 2),
    ]
    .into_iter()
    .map(|(name, house, x)| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: position(x),
    })
    .collect();
    sim.step(&commands).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert!(
        sim.entities()
            .any(|id| sim.template(id) == Some(ground_projectile))
    );
    assert_eq!(sim.health(ids[2]), Some((500, 500)));
    sim.step(&[]).unwrap();
    assert!(
        sim.entities()
            .any(|id| sim.template(id) == Some(air_projectile))
    );
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((500, 500))); // The target filter excludes this nearer unit.
    assert_eq!(sim.health(ids[2]), Some((380, 500)));
    assert_eq!(sim.health(ids[3]), Some((500, 500)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(ids[3]), Some((460, 500)));
}

#[test]
fn spawned_weapon_without_tag_exclusion_selects_the_nearest_target() {
    let input = INPUT.replace("ForbidTags=ProtectedTarget", "");
    let compiled = compile_ini("01_weapons.ini", &input).unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    let commands: Vec<_> = [
        ("HTNK_EX", 0, 0),
        ("ProtectedTarget", 1, 1),
        ("GroundTarget", 1, 3),
    ]
    .into_iter()
    .map(|(name, house, x)| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: position(x),
    })
    .collect();
    sim.step(&commands).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert!(
        sim.entities()
            .any(|id| sim.template(id) == compiled.symbols.template("Proj_120mm_Entity"))
    );
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((380, 500)));
    assert_eq!(sim.health(ids[2]), Some((500, 500)));
}
