// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

#[test]
fn relocation_checks_each_members_effective_surface_and_speed_atomically() {
    let ini = "\
[Locomotor:G]\nMode=Ground\nSpeedPerTick=0.78125\nSpeedByLand=Road(0)\n\
[Locomotor:A]\nMode=Ground\nSpeedPerTick=0.78125\nSurfaces=Ground|Water\n\
[Locomotor:W]\nMode=Ground\nSpeedPerTick=0.78125\nSurfaces=Water\n\
[Status:UseWater]\nOverrideLocomotor=W\n\
[Status:UseGround]\nOverrideLocomotor=G\n\
[Event:WaterOn]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,UseWater)\n\
[Event:ConflictOn]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,UseWater),Eff_ApplyStatus(Self,UseGround)\n\
[Entity:GroundUnit]\nLocomotor=G\n\
[Entity:Amphibian]\nLocomotor=A\n\
[Entity:Stationary]\n\
[Entity:Overridden]\nLocomotor=A\nEvents=WaterOn\n\
[Entity:Conflict]\nLocomotor=A\nEvents=ConflictOn\n\
[Entity:Nonblocking]\nOccupiesCell=no\n";
    let compiled = compile_ini("relocation-surfaces.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..=9)
                .map(|x| {
                    let land_type = match x {
                        6 => 3,
                        7 => 1,
                        _ => 0,
                    };
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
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
    let commands: Vec<_> = [
        "GroundUnit",
        "Amphibian",
        "Stationary",
        "Overridden",
        "Conflict",
        "Nonblocking",
    ]
    .iter()
    .enumerate()
    .map(|(x, name)| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(((x as i64) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    })
    .collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    assert_eq!(entities.len(), 6);
    let to = |x| CellCoord { x, y: 0 };
    let plan = |entity, x| {
        sim.plan_relocation(
            &[(entity, 0, 0)],
            engine_map::SurfaceNode {
                cell: to(x),
                surface: engine_map::SurfaceId(0),
            },
            &[],
        )
    };
    assert!(
        plan(entities[0], 6).is_none(),
        "ground cannot relocate to water"
    );
    assert!(
        plan(entities[0], 7).is_none(),
        "zero Road speed forbids relocation"
    );
    assert!(plan(entities[0], 8).is_some());
    assert!(
        plan(entities[1], 6).is_some(),
        "amphibian can relocate to water"
    );
    assert!(
        plan(entities[2], 6).is_none(),
        "stationary entities default to Ground"
    );
    assert!(plan(entities[2], 8).is_some());
    assert!(
        plan(entities[5], 6).is_some(),
        "nonexclusive without locomotor accepts water"
    );
    assert!(
        plan(entities[5], 1).is_some(),
        "nonexclusive may share an occupied cell"
    );
    assert!(
        plan(entities[3], 6).is_some(),
        "active ground override determines capability"
    );
    assert!(plan(entities[3], 8).is_none());
    assert!(
        plan(entities[4], 6).is_none(),
        "conflicting overrides reject the group"
    );
    assert!(plan(entities[4], 8).is_none());
    assert!(
        sim.plan_relocation(
            &[(entities[1], 0, 0), (entities[0], 1, 0)],
            engine_map::SurfaceNode {
                cell: to(6),
                surface: engine_map::SurfaceId(0)
            },
            &[]
        )
        .is_none(),
        "one illegal member rejects the full batch"
    );
}
