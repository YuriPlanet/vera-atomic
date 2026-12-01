// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

#[test]
fn ordinary_flights_cost_no_vitality_candidate_visits_even_after_moving() {
    let ini = "[Entity:Shooter]\n[Entity:Target]\nVitality.MaxHP=100\n\
[Entity:Bolt]\nLocomotor=Flight\n\
[Locomotor:Flight]\nMode=Ballistic\nSpeed=0.5\n";
    let compiled = compile_ini("unindexed-projectiles.ini", ini).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let bolt = compiled.symbols.template("Bolt").unwrap();
    let map = StaticMap::from_cells(
        (0..=3)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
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
    sim.step(&[spawn(shooter, 0), spawn(target, 3)]).unwrap();
    let (source, target) = {
        let mut handles = sim.slot_handles();
        (handles.next().unwrap(), handles.next().unwrap())
    };
    let area = spatial::SearchArea::new(sim.position_slot(source).unwrap(), 3 << 32).unwrap();
    let observed = |world: &Sim| {
        let mut budget = 2; // one chunk and its lone vitality candidate
        let mut candidates = Vec::new();
        world
            .spatial
            .visit_vitality(
                area,
                &world.entities.positions,
                &mut budget,
                |slot, _, _| {
                    candidates.push(slot);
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
    observed(&sim);
}
