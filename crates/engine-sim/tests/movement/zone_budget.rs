// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Static-zone work limits and deterministic deferred path requests.

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn position(cell: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
    }
}

fn ground() -> TerrainCell {
    TerrainCell {
        ramp: 0,
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    }
}

#[test]
fn unrelated_mover_tags_keep_the_ground_coarse_corridor() {
    fn trace(passage: &str, mover_config: &str) -> (usize, Vec<CellCoord>) {
        let ini = format!(
            "[Tag:Other]\n[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Mover]\nLocomotor=Drive\n{mover_config}[Entity:Wall]\n\
[Pathfinding]\n{passage}\n"
        );
        let compiled = compile_ini("coarse-passage.ini", &ini).unwrap();
        let cells = (0..5)
            .flat_map(|y| (0..32).map(move |x| (cell(x, y), ground())))
            .collect();
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(StaticMap::from_cells(cells).unwrap()),
        )
        .unwrap();
        sim.step(&[
            Command::Spawn {
                template: compiled.symbols.template("Mover").unwrap(),
                house: HouseId(0),
                position: position(cell(1, 2)),
            },
            Command::Spawn {
                template: compiled.symbols.template("Wall").unwrap(),
                house: HouseId(0),
                position: position(cell(15, 2)),
            },
        ])
        .unwrap();
        let mover = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![mover],
            target: cell(30, 2),
            append: false,
        }])
        .unwrap();
        let corridor_checks = sim.movement_work().corridor_checks;
        let mut cells = vec![sim.position(mover).unwrap().cell_floor()];
        for _ in 0..50 {
            sim.step(&[]).unwrap();
            cells.push(sim.position(mover).unwrap().cell_floor());
        }
        (corridor_checks, cells)
    }
    let baseline = trace("", "");
    let unrelated = trace("PassageRules=Rule(Other,Any,Any,Any,Block)", "");
    assert!(baseline.0 > 0, "test must exercise coarse corridor search");
    assert_eq!(unrelated, baseline);
    let matched = trace("PassageRules=Rule(Mover,Any,Any,Any,Cost(1))", "");
    let any = trace("PassageRules=Rule(Any,Any,Any,Any,Cost(1))", "");
    let dynamically_tagged = trace(
        "PassageRules=Rule(Other,Any,Any,Any,Cost(1))",
        "Events=Grant\n[Event:Grant]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Other,true)\n",
    );
    assert_ne!(
        matched.0, baseline.0,
        "applicable rule must retain surface search"
    );
    assert_eq!(matched, any);
    assert_eq!(matched, dynamically_tagged);
}

const COLD_PROFILE_INI: &str = r#"[Locomotor:L00]
Mode=Ground
SpeedPerTick=0.5
[Entity:U00]
Locomotor=L00
[Locomotor:L01]
Mode=Ground
SpeedPerTick=0.5
SpeedByLand=Road(0)
[Entity:U01]
Locomotor=L01
[Locomotor:L02]
Mode=Ground
SpeedPerTick=0.5
SpeedByLand=Rough(0)
[Entity:U02]
Locomotor=L02
[Locomotor:L03]
Mode=Ground
SpeedPerTick=0.5
SpeedByLand=Water(0)
[Entity:U03]
Locomotor=L03
[Locomotor:L04]
Mode=Ground
SpeedPerTick=0.5
SpeedByLand=Beach(0)
[Entity:U04]
Locomotor=L04
[Locomotor:L05]
Mode=Ground
SpeedPerTick=0.5
SpeedByLand=Rock(0)
[Entity:U05]
Locomotor=L05
[Locomotor:L06]
Mode=Ground
SpeedPerTick=0.5
SpeedByLand=Cliff(0)
[Entity:U06]
Locomotor=L06
[Locomotor:L07]
Mode=Ground
SpeedPerTick=0.5
SpeedByLand=Ice(0)
[Entity:U07]
Locomotor=L07
[Locomotor:L08]
Mode=Ground
SpeedPerTick=0.5
SpeedByLand=Paving(0)
[Entity:U08]
Locomotor=L08
[Locomotor:L09]
Mode=Ground
SpeedPerTick=0.5
SpeedByLand=Road(0),Rough(0)
[Entity:U09]
Locomotor=L09
"#;

#[test]
fn cold_profiles_are_deferred_in_order_without_losing_requests() {
    let compiled = compile_ini("zone-budget.ini", COLD_PROFILE_INI).unwrap();
    let cells = (0..2)
        .flat_map(|y| (0..10).map(move |x| (cell(x, y), ground())))
        .chain(std::iter::once((cell(511, 511), ground())))
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut sims = [
        Sim::try_new_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map.clone(),
        )
        .unwrap(),
        Sim::try_new_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap(),
    ];
    let spawn: Vec<_> = (0..10)
        .map(|index| Command::Spawn {
            template: compiled.symbols.template(&format!("U{index:02}")).unwrap(),
            house: HouseId(0),
            position: position(cell(index, 0)),
        })
        .collect();
    for sim in &mut sims {
        sim.step(&spawn).unwrap();
    }
    let units: Vec<_> = sims[0].entities().collect();
    let orders: Vec<_> = units
        .iter()
        .enumerate()
        .map(|(index, &entity)| Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: cell(index as i32, 1),
            append: false,
        })
        .collect();
    for sim in &mut sims {
        sim.step(&orders).unwrap();
        let work = sim.movement_work();
        assert_eq!(work.zone_build_cells, 512 * 512);
        assert_eq!(work.zone_build_deferred, 1);
        assert_eq!(work.pending, 1);
        assert_eq!(sim.position(units[9]), Some(position(cell(9, 0))));
    }
    assert_eq!(sims[0].state_hash(), sims[1].state_hash());
    for _ in 0..8 {
        for sim in &mut sims {
            sim.step(&[]).unwrap();
            assert!(sim.movement_work().zone_build_cells <= 512 * 512);
        }
        assert_eq!(sims[0].state_hash(), sims[1].state_hash());
    }
    for sim in &sims {
        assert_eq!(sim.movement_work().pending, 0);
        for (index, &entity) in units.iter().enumerate() {
            assert_eq!(sim.position(entity), Some(position(cell(index as i32, 1))));
            assert!(sim.movement_status(entity).unwrap().ready);
        }
    }
}

#[test]
fn different_unreachable_orders_do_not_share_a_projected_destination() {
    let ini = "[Pathfinding]\nUnreachableGoal=Project\n\
               [Locomotor:L]\nMode=Ground\nSpeedPerTick=0.5\nTurnSpeed=0.5\n\
               [Entity:U]\nLocomotor=L\n";
    let compiled = compile_ini("zone-claims.ini", ini).unwrap();
    let cells = (0..7)
        .flat_map(|y| {
            (0..11).map(move |x| {
                let mut terrain = ground();
                terrain.blocked = x == 5;
                (cell(x, y), terrain)
            })
        })
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let template = compiled.symbols.template("U").unwrap();
    let spawn = [2, 4].map(|y| Command::Spawn {
        template,
        house: HouseId(0),
        position: position(cell(1, y)),
    });
    sim.step(&spawn).unwrap();
    let units: Vec<_> = sim.entities().collect();
    let orders =
        [(units[0], cell(9, 3)), (units[1], cell(10, 3))].map(|(entity, target)| Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target,
            append: false,
        });
    sim.step(&orders).unwrap();
    assert_eq!(sim.movement_work().zone_rejects, 2);
    assert_ne!(sim.position(units[0]), Some(position(cell(4, 3))));
    assert_ne!(sim.position(units[1]), Some(position(cell(4, 2))));
    for _ in 0..120 {
        if units
            .iter()
            .all(|&id| sim.movement_status(id).unwrap().ready)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(units[0]), Some(position(cell(4, 3))));
    assert_eq!(sim.position(units[1]), Some(position(cell(4, 2))));
    assert!(
        units
            .iter()
            .all(|&id| sim.movement_status(id).unwrap().ready)
    );
}
