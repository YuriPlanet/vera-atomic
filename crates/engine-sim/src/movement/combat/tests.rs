// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

#[test]
fn pursuit_candidates_and_retry_cache_use_effective_terrain_capability() {
    let ini = "\
[Locomotor:G]\nMode=GroundTrack\nSpeed=0.5\nSpeedByLand=Road(0)\n\
[Locomotor:A]\nMode=GroundTrack\nSpeed=0.5\nSurfaces=Ground|Water\n\
[Locomotor:W]\nMode=GroundTrack\nSpeed=0.5\nSurfaces=Water\n\
[Status:UseWater]\nOverrideLocomotor=W\n\
[Status:UseGround]\nOverrideLocomotor=G\n\
[Event:WaterOn]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,UseWater)\n\
[Event:ConflictOn]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,UseWater),Eff_ApplyStatus(Self,UseGround)\n\
[Entity:GroundUnit]\nLocomotor=G\n\
[Entity:Amphibian]\nLocomotor=A\n\
[Entity:Overridden]\nLocomotor=A\nEvents=WaterOn\n\
[Entity:Conflict]\nLocomotor=A\nEvents=ConflictOn\n";
    let compiled = compile_ini("chase-surfaces.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        let land_type = match (x, y) {
                            (2, 1) => 3,
                            (3, 0) => 1,
                            _ => 0,
                        };
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                land_type,
                                height: 0,
                                blocked: (x, y) == (4, 1),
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
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let commands: Vec<_> = ["GroundUnit", "Amphibian", "Overridden", "Conflict"]
        .iter()
        .enumerate()
        .map(|(i, name)| Command::Spawn {
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(((i as i64 / 3) << 32) + (1 << 31)),
                y: SimFixed::from_bits(((i as i64 % 3) << 32) + (1 << 31)),
            },
        })
        .collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    assert_eq!(entities.len(), 4);
    for &entity in &entities {
        sim.movement.units.insert(entity.slot, Unit::default());
    }
    let target = CellCoord { x: 3, y: 1 };
    let water = CellCoord { x: 2, y: 1 };
    let clear = CellCoord { x: 3, y: 2 };
    assert_eq!(sim.chase_cell(entities[0], target, false), Some(clear));
    assert_eq!(sim.chase_cell(entities[1], target, false), Some(water));
    assert_eq!(sim.chase_cell(entities[2], target, false), Some(water));
    assert_eq!(sim.chase_cell(entities[3], target, false), None);

    let unit = sim.movement.units.get_mut(entities[0].slot).unwrap();
    unit.chase_candidate_target = Some((target, false));
    unit.chase_destination = Some(water);
    unit.guard_retry_at = None;
    assert_eq!(
        sim.chase_cell(entities[0], target, false),
        Some(clear),
        "cached water is revalidated"
    );
    let unit = sim.movement.units.get_mut(entities[0].slot).unwrap();
    unit.chase_destination = Some(water);
    unit.guard_retry_at = Some(sim.frame + 1);
    assert_eq!(
        sim.chase_cell(entities[0], target, false),
        None,
        "retry delay must not return illegal cached destination"
    );
}
