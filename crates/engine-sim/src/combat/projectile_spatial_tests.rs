// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

#[test]
fn ordinary_flights_cost_no_vitality_visits_when_crossing_chunks() {
    let ini = "[Entity:Shooter]\n[Entity:Target]\nVitality.MaxHP=100\n\
[Entity:Bolt]\nLocomotor=Flight\nEvents=FlightArrived,FlightTimeout\n\
[Locomotor:Flight]\nMode=Ballistic\nSpeedPerTick=0.78125\n\
[Event:FlightArrived]\nEvent=OnReachTarget\nEffect=Eff_DestroyEntity(Self)\n\
[Event:FlightTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n";
    let compiled = compile_ini("unindexed-projectiles.ini", ini).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let bolt = compiled.symbols.template("Bolt").unwrap();
    let map = StaticMap::from_cells(
        (0..=11)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    let spawn = |template, x| Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    sim.step(&[spawn(shooter, 7), spawn(target, 10)]).unwrap();
    let (source, target) = {
        let mut handles = sim.slot_handles();
        (handles.next().unwrap(), handles.next().unwrap())
    };
    let area = spatial::SearchArea::new(sim.position_slot(source).unwrap(), 3 << 32).unwrap();
    let observed = |world: &Sim| {
        let mut budget = 3; // two chunks and one vitality candidate
        let mut candidates = Vec::new();
        world
            .spatial
            .visit_vitality(
                area,
                |slot| world.indexed_pose(slot),
                &mut budget,
                |entity, _, _, _| {
                    candidates.push(entity.slot);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(budget, 0);
        assert_eq!(candidates, [target.slot]);
    };
    observed(&sim);
    for _ in 0..2048 {
        sim.launch_projectile(source, target, bolt, 1 << 32)
            .unwrap();
    }
    observed(&sim);
    sim.step(&[]).unwrap();
    assert_eq!(sim.entities().count(), 2050);
    let last_flight = sim.slot_handles().last().unwrap();
    assert_eq!(sim.position_slot(last_flight).unwrap().cell_floor().x, 8);
    observed(&sim);
}
