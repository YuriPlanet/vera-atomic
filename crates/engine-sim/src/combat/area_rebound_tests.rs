// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use std::sync::Arc;

const DISTRIBUTION: &str = "
[Entity:Emitter]
Vitality.MaxHP=100
Events=Scatter
[Event:Scatter]
Event=OnSpawn
Effect=Fan
[Effect:Fan]
Op=Eff_Distribute(Self,Eligible,Cell,0,Leaf)
[SearchArea:Eligible]
Layer=Ground
Radius=3
MaxTargets=3
TargetFilter=Enemy
[Filter:Enemy]
AllowRelation=Enemy
[SearchArea:Cell]
Layer=Ground
Radius=0.5
MaxTargets=1
[Warhead:Splash]
[Effect:Leaf]
Op=Eff_DealDamage(Target,10,Warhead=Splash)
";

#[test]
fn distribution_compiler_rejects_bad_indices_limits_and_recursion() {
    for (key, bad) in [
        ("Cell,0,Leaf", "Cell,65,Leaf"),
        ("Cell,0,Leaf", "Cell,0,Fan"),
        ("Cell,0,Leaf", "Missing,0,Leaf"),
        ("Self,Eligible", "PreviousCell,Eligible"),
        ("MaxTargets=1", "MaxTargets=2"),
        (
            "[SearchArea:Cell]",
            "[SearchArea:Cell]\nSurfaceSource=Contact",
        ),
        ("Op=Eff_DealDamage(Target,10,Warhead=Splash)", "Set=Fan"),
    ] {
        assert!(
            compile_ini("distribution.ini", &DISTRIBUTION.replace(key, bad)).is_err(),
            "accepted {bad}"
        );
    }
}

#[test]
fn distribution_fallback_can_damage_its_own_source_without_an_enemy() {
    let data = compile_ini("distribution.ini", DISTRIBUTION).unwrap();
    let template = data.symbols.template("Emitter").unwrap();
    let mut sim = Sim::try_new_on_map(
        data.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        house: HouseId(0),
        template,
        position: position(4, 2),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    assert_eq!(sim.health(id), Some((70, 100)), "{:?}", sim.diagnostics());
}

const AIRBURST: &str = "
[Entity:Platform]
[Entity:Mark]
[Entity:Parent]
Locomotor=Quick
Events=Burst
[Locomotor:Quick]
Mode=Ballistic
SpeedPerTick=1.5
[Event:Burst]
Event=OnReachTarget
Effect=Eff_SearchCells(Self,Pattern,Drop),Eff_DestroyEntity(Self)
[CellQuery:Pattern]
Shape=Square
Radius=1
IncludeCenter=yes
LandTypes=Clear
Blocked=Any
Occupancy=Any
ResourceFilter=Any
MaxCandidates=9
MaxTargets=9
Order=RowMajor
Seed=0
[Effect:Drop]
Op=Eff_EmitAt(TargetCell,Child,From=Self)
[Entity:Child]
Locomotor=Slow
Events=Done
[Locomotor:Slow]
Mode=Ballistic
SpeedPerTick=0.5
InitialAim=Full
Lifetime=40
[Event:Done]
Event=OnReachTarget
Effect=Eff_DestroyEntity(Self)
";

#[test]
fn airburst_fans_out_at_contact_retaining_shooter_and_single_flight_context() {
    for invalid in [
        "From=OwnerHouse",
        "From=Child",
        "From=PreviousCell",
        "From=Bad",
    ] {
        assert!(compile_ini("bad.ini", &AIRBURST.replace("From=Self", invalid)).is_err());
    }
    let c = compile_ini("cluster.ini", AIRBURST).unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    let template = |name: &str| c.symbols.template(name).unwrap();
    let spawn = |name, x| Command::Spawn {
        template: template(name),
        house: HouseId(0),
        position: position(x, 2),
    };
    sim.step(&[spawn("Platform", 0), spawn("Mark", 4)]).unwrap();
    let ids = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect::<Vec<_>>();
    air(&mut sim, ids[1], 4);
    let parent = sim
        .launch_projectile(ids[0], ids[1], template("Parent"), 2 << 32)
        .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
        if !sim.is_alive_slot(parent) {
            break;
        }
    }
    let mut points = Vec::new();
    for id in sim
        .entities()
        .filter(|&id| sim.template(id) == Some(template("Child")))
    {
        let child = sim.registry.get(id).unwrap();
        let pose = sim.spatial_pose_slot(child).unwrap();
        assert_eq!(pose.position, position(4, 2));
        assert_eq!(pose.z, SimFixed::from_int(4));
        let body = sim.entities.vector_bodies.get(child.slot).unwrap();
        let launch = body.launcher.unwrap();
        assert_eq!(launch.source, Some(ids[0]));
        assert_eq!(launch.firepower, 2 << 32);
        let crate::vector_body::VectorGuidance::Point(point) = body.guidance else {
            panic!("missing point")
        };
        let cell = point.aim.cell_floor();
        points.push((cell.y, cell.x));
    }
    points.sort_unstable();
    assert_eq!(
        points,
        (1..=3)
            .flat_map(|y| (3..=5).map(move |x| (y, x)))
            .collect::<Vec<_>>(),
        "{:?}",
        sim.diagnostics()
    );
    for _ in 0..16 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.entities().count(), 2);
}

fn position(x: i32, y: i32) -> Position {
    Position::at_cell_center(CellCoord { x, y })
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..9).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}
fn air(sim: &mut Sim, id: SlotHandle, z: i32) {
    let old = sim.spatial_pose_slot(id).unwrap();
    sim.commit_spatial_pose(
        id,
        SpatialPose {
            layer: Layer::Air,
            z: SimFixed::from_int(z),
            ..old
        },
    );
}

#[test]
fn area_rebinding_inside_named_sets_centers_spheres_on_each_target() {
    let ini = "[Tag:Marked]\n[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=0.4\nShape=Sphere\nLayer=Air\nMaxTargets=256\n[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,10,Warhead=Blast)\n[SearchArea:Marks]\nRadius=8\nLayer=Air\nIndexTag=Marked\nMaxTargets=2\n[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\n[Entity:Source]\n[Entity:Target]\nVitality.MaxHP=100\n[Entity:MarkedVictim]\nVitality.MaxHP=100\nTags=Marked\n[Entity:Near]\nVitality.MaxHP=100\n[Entity:Shot]\nLocomotor=Shell\nEvents=Impact\n[Event:Impact]\nEvent=OnReachTarget\nEffect=Root,Eff_DestroyEntity(Self)\n[Effect:Root]\nSet=Search\n[Effect:Search]\nOp=Eff_SearchArea(Self,Marks,Children)\n[Effect:Children]\nSet=Damage\n[Effect:Damage]\nOp=Eff_SearchArea(Target,BlastArea,BlastLeaf)\n";
    let c = compile_ini("rebound.ini", ini).unwrap();
    let source = c.symbols.template("Source").unwrap();
    let target = c.symbols.template("Target").unwrap();
    let marked = c.symbols.template("MarkedVictim").unwrap();
    let near = c.symbols.template("Near").unwrap();
    let shot = c.symbols.template("Shot").unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    let spawn = |template, x| Command::Spawn {
        template,
        house: HouseId(0),
        position: position(x, 0),
    };
    sim.step(&[
        spawn(source, 0),
        spawn(target, 1),
        spawn(marked, 4),
        spawn(marked, 6),
        spawn(near, 2),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let handles: Vec<_> = ids
        .iter()
        .map(|&id| sim.registry.get(id).unwrap())
        .collect();
    for &handle in &handles[2..] {
        air(&mut sim, handle, 0);
    }
    let near_pose = sim.spatial_pose_slot(handles[4]).unwrap();
    sim.commit_spatial_pose(
        handles[4],
        SpatialPose {
            position: position(1, 0),
            ..near_pose
        },
    );
    let projectile = sim
        .launch_projectile(handles[0], handles[1], shot, 1_i64 << 32)
        .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
        if !sim.is_alive_slot(projectile) {
            break;
        }
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.health(ids[2]), Some((90, 100)));
    assert_eq!(sim.health(ids[3]), Some((90, 100)));
    assert_eq!(
        sim.health(ids[4]),
        Some((100, 100)),
        "unmarked entity near impact is not damaged twice"
    );
}
