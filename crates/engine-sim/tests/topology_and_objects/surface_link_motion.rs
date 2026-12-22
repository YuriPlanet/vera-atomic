// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Runtime acceptance for surface heights and observation-only link discontinuities.
// C12 reference: vera-mod-base src/sim/movement/tube_movement.rs::unit_tube_exit,
// src/app/presentation/frame.rs, src/app/presentation/instances/helpers.rs, and
// src/render/radar/visibility.rs. This checks endpoints and snapshot jumps only.
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Sim};
use std::sync::Arc;

fn cell(x: i32) -> CellCoord {
    CellCoord { x, y: 0 }
}
fn houses() -> Vec<HouseSetup> {
    vec![HouseSetup {
        side: 0,
        alliance: 0,
    }]
}
fn terrain(height: i16, blocked: bool) -> TerrainCell {
    TerrainCell {
        ramp: 0,
        height,
        blocked,
        edges: 15,
        land_type: 0,
    }
}
fn spawn(template: engine_schema::TemplateId, surface_id: u16) -> InitialEntitySpawn {
    InitialEntitySpawn {
        cell: cell(0),
        template,
        house: HouseId(0),
        surface_id,
        facing: 0,
        health_override: None,
    }
}

#[test]
fn grid_finishing_preserves_the_diagonal_entry_required_by_a_surface_link() {
    let ini = "[Pathfinding]\nPathSmoothing=Octile\n\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=2,1\nTo=2,1\nHeight=1\nLandType=Clear\n\
[SurfaceLink:Up]\nFrom=2,1,0\nTo=2,1,7\nEntryDirections=SE\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.25\nCornerArc=CellArc\n\
[Entity:Mover]\nLocomotor=Drive\n";
    let compiled = compile_ini("finish-to-directed-link.ini", ini).unwrap();
    let scene = InitialScene {
        spawns: vec![spawn(compiled.symbols.template("Mover").unwrap(), 0)],
        ..Default::default()
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..2)
                .flat_map(|y| (0..3).map(move |x| (CellCoord { x, y }, terrain(0, false))))
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map, &scene, &[]).unwrap();
    let actor = sim.entities().next().unwrap();
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![actor],
        target: SurfaceNode {
            cell: CellCoord { x: 2, y: 1 },
            surface: SurfaceId(7),
        },
        append: false,
    }])
    .unwrap();
    for _ in 0..60 {
        if sim.movement_status(actor).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(actor).unwrap().surface_id, 7);
    assert_eq!(sim.movement_status(actor).unwrap().arrivals, 1);
}

#[test]
fn deck_speed_uses_its_own_height_instead_of_ground_slope() {
    let ini = "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=1,0\nHeight=2\nLandType=Clear\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.5\nUphillSpeedFactor=0.5\n\
[Entity:Mover]\nLocomotor=Drive\n";
    let compiled = compile_ini("surface-slope.ini", ini).unwrap();
    let template = compiled.symbols.template("Mover").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(vec![
            (cell(0), terrain(0, false)),
            (cell(1), terrain(2, false)),
        ])
        .unwrap(),
    );
    let scene = InitialScene {
        spawns: vec![spawn(template, 0), spawn(template, 7)],
        ..Default::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map, &scene, &[]).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[
        Command::MoveOnSurface {
            house: HouseId(0),
            entities: vec![ids[0]],
            target: SurfaceNode {
                surface: SurfaceId(0),
                cell: cell(1),
            },
            append: false,
        },
        Command::MoveOnSurface {
            house: HouseId(0),
            entities: vec![ids[1]],
            target: SurfaceNode {
                surface: SurfaceId(7),
                cell: cell(1),
            },
            append: false,
        },
    ])
    .unwrap();
    let mut arrival = [None, None];
    for frame in 0..30 {
        sim.step(&[]).unwrap();
        for (i, &id) in ids.iter().enumerate() {
            if arrival[i].is_none() && sim.movement_status(id).unwrap().arrivals > 0 {
                arrival[i] = Some(frame);
            }
        }
        if arrival.iter().all(Option::is_some) {
            break;
        }
    }
    assert!(
        arrival[1].unwrap() < arrival[0].unwrap(),
        "flat deck should arrive before rising ground: {arrival:?}"
    );
    assert_eq!(sim.spatial_pose(ids[1]).unwrap().surface_id, 7);
}

#[test]
fn long_directed_link_reports_snapshot_discontinuity_without_changing_hash() {
    let ini = "[SurfaceLink:Tunnel]\nFrom=1,0,0\nTo=5,0,0\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Drive\n";
    let compiled = compile_ini("surface-link.ini", ini).unwrap();
    let template = compiled.symbols.template("Mover").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .map(|x| (cell(x), terrain(0, (2..=4).contains(&x))))
                .collect(),
        )
        .unwrap(),
    );
    let scene = InitialScene {
        spawns: vec![spawn(template, 0)],
        ..Default::default()
    };
    let mut observed =
        Sim::try_start_on_map(compiled.rules.clone(), houses(), map.clone(), &scene, &[]).unwrap();
    let mut plain = Sim::try_start_on_map(compiled.rules, houses(), map, &scene, &[]).unwrap();
    observed.set_presentation_enabled(true);
    let id = observed.entities().next().unwrap();
    let order = Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: cell(6),
        append: false,
    };
    observed.step(std::slice::from_ref(&order)).unwrap();
    plain.step(&[order]).unwrap();
    let mut jump = None;
    for _ in 0..20 {
        let before = observed.position(id).unwrap().cell_floor();
        let old_seq = observed.teleport_seq(id).unwrap();
        observed.step(&[]).unwrap();
        plain.step(&[]).unwrap();
        assert_eq!(observed.state_hash(), plain.state_hash());
        let after = observed.position(id).unwrap().cell_floor();
        let seq = observed.teleport_seq(id).unwrap();
        if seq != old_seq {
            jump = Some((before, after, seq));
        }
        if observed.movement_status(id).unwrap().arrivals > 0 {
            break;
        }
    }
    assert_eq!(jump, Some((cell(1), cell(5), 1)));
    assert_eq!(observed.position(id).unwrap().cell_floor(), cell(6));
}

#[test]
fn temporary_locomotor_override_uses_deck_terrain_over_water() {
    let ini = "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=2,0\nHeight=2\nLandType=Clear\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Base]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Ground\n\
[Locomotor:Temporary]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Ground\n\
[Status:Temporary]\nOverrideLocomotor=Temporary\n\
[Event:On]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_ValueGT(Counter(Self,Switch),0)\nEffect=Eff_ApplyStatus(Self,Temporary)\n\
[Event:Off]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_ValueLT(Counter(Self,Switch),1)\nEffect=Eff_RemoveStatus(Self,Temporary)\n\
[Entity:Mover]\nLocomotor=Base\nCounters=Switch\nEvents=On,Off\n";
    let compiled = compile_ini("surface-override.ini", ini).unwrap();
    let template = compiled.symbols.template("Mover").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let water = TerrainCell {
        land_type: 3,
        ..terrain(0, false)
    };
    let map = Arc::new(StaticMap::from_cells((0..3).map(|x| (cell(x), water)).collect()).unwrap());
    let scene = InitialScene {
        spawns: vec![spawn(template, 7)],
        ..Default::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map, &scene, &[]).unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![id],
        target: SurfaceNode {
            surface: SurfaceId(7),
            cell: cell(2),
        },
        append: false,
    }])
    .unwrap();
    let before = sim.position(id).unwrap();
    sim.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::Entity(id),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_ne!(
        sim.position(id).unwrap(),
        before,
        "valid deck locomotor must continue despite water below"
    );
    sim.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::Entity(id),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(id).unwrap().cell_floor(), cell(2));
    assert_eq!(sim.spatial_pose(id).unwrap().surface_id, 7);
}

#[test]
fn teleport_reuses_relocation_transaction_on_current_surface() {
    let ini = "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=2,0\nHeight=2\nLandType=Clear\n\
[Locomotor:Warp]\nMode=Teleport\nSurfaces=Ground\n[Entity:Mover]\nLocomotor=Warp\n";
    let compiled = compile_ini("surface-teleport.ini", ini).unwrap();
    let template = compiled.symbols.template("Mover").unwrap();
    let water = TerrainCell {
        land_type: 3,
        ..terrain(0, false)
    };
    let map = Arc::new(StaticMap::from_cells((0..3).map(|x| (cell(x), water)).collect()).unwrap());
    let scene = InitialScene {
        spawns: vec![spawn(template, 7)],
        ..Default::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map, &scene, &[]).unwrap();
    sim.set_presentation_enabled(true);
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![id],
        target: SurfaceNode {
            surface: SurfaceId(7),
            cell: cell(2),
        },
        append: false,
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(id).unwrap().cell_floor(), cell(2));
    assert_eq!(sim.spatial_pose(id).unwrap().surface_id, 7);
    assert_eq!(sim.teleport_seq(id), Some(1));
}

fn warp_link_sim(entry: &str) -> (Sim, engine_sim::EntityId) {
    let ini = format!(
        "[Pathfinding]\nUnreachableGoal=Stop\n\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=2,0\nTo=2,0\nHeight=1\nLandType=Clear\n\
[SurfaceLink:Up]\nFrom=2,0,0\nTo=2,0,7\n{entry}\
[Locomotor:Warp]\nMode=Teleport\nSurfaces=Ground\n\
[Entity:Mover]\nLocomotor=Warp\n"
    );
    let compiled = compile_ini("warp-link.ini", &ini).unwrap();
    let template = compiled.symbols.template("Mover").unwrap();
    let map = Arc::new(
        StaticMap::from_cells((0..3).map(|x| (cell(x), terrain(0, false))).collect()).unwrap(),
    );
    let scene = InitialScene {
        spawns: vec![spawn(template, 0)],
        ..Default::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map, &scene, &[]).unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![id],
        target: SurfaceNode {
            surface: SurfaceId(7),
            cell: cell(2),
        },
        append: false,
    }])
    .unwrap();
    (sim, id)
}

#[test]
fn warp_restricted_link_does_not_oscillate_with_invented_heading() {
    let (mut sim, id) = warp_link_sim("EntryDirections=E\n");
    let mut previous = sim.position(id).unwrap().cell_floor();
    let mut transitions = 0;
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        let current = sim.position(id).unwrap().cell_floor();
        transitions += usize::from(current != previous);
        previous = current;
        assert_eq!(sim.spatial_pose(id).unwrap().surface_id, 0);
    }
    assert!(
        transitions <= 1,
        "unreachable restricted entry repeatedly relocates: {transitions}"
    );
}

#[test]
fn warp_any_direction_link_can_be_crossed() {
    let (mut sim, id) = warp_link_sim("");
    for _ in 0..40 {
        sim.step(&[]).unwrap();
        if sim.spatial_pose(id).unwrap().surface_id == 7 {
            break;
        }
    }
    assert_eq!(sim.spatial_pose(id).unwrap().surface_id, 7);
    assert_eq!(sim.position(id).unwrap().cell_floor(), cell(2));
}

#[test]
fn ini_directed_tunnel_accepts_entry_heading_and_rejects_reverse() {
    let ini = "[SurfaceLink:Tunnel]\nFrom=1,0,0\nTo=5,0,0\nEntryDirections=E\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Drive\n";
    let compiled = compile_ini("directed-tunnel.ini", ini).unwrap();
    let template = compiled.symbols.template("Mover").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .map(|x| (cell(x), terrain(0, (2..=4).contains(&x))))
                .collect(),
        )
        .unwrap(),
    );
    for (start, target, expect_arrival) in [(0, 6, true), (6, 0, false)] {
        let scene = InitialScene {
            spawns: vec![InitialEntitySpawn {
                cell: cell(start),
                ..spawn(template, 0)
            }],
            ..Default::default()
        };
        let mut sim =
            Sim::try_start_on_map(compiled.rules.clone(), houses(), map.clone(), &scene, &[])
                .unwrap();
        let id = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: cell(target),
            append: false,
        }])
        .unwrap();
        for _ in 0..50 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.position(id).unwrap().cell_floor() == cell(target),
            expect_arrival,
            "start {start}, diagnostics {:?}",
            sim.movement_diagnostics()
        );
        if !expect_arrival {
            assert!(sim.position(id).unwrap().cell_floor().x >= 5);
        }
    }
}

#[test]
fn direct_arrival_heading_controls_next_surface_link() {
    for (direction, allowed) in [("E", true), ("W", false)] {
        let ini = format!(
            "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=2,0\nTo=2,0\nHeight=1\nLandType=Clear\n[SurfaceLink:Up]\nFrom=2,0,0\nTo=2,0,7\nEntryDirections={direction}\n[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Drive\n"
        );
        let compiled = compile_ini("direct-heading.ini", &ini).unwrap();
        let template = compiled.symbols.template("Mover").unwrap();
        let map = Arc::new(
            StaticMap::from_cells((0..3).map(|x| (cell(x), terrain(0, false))).collect()).unwrap(),
        );
        let scene = InitialScene {
            spawns: vec![spawn(template, 0)],
            ..Default::default()
        };
        let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map, &scene, &[]).unwrap();
        let id = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: cell(2),
            append: false,
        }])
        .unwrap();
        assert!(
            sim.movement_work().straight_checks > 0,
            "first order must use direct probe"
        );
        for _ in 0..10 {
            if sim.movement_status(id).unwrap().arrivals > 0 {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(id).unwrap().cell_floor(), cell(2));
        sim.step(&[Command::MoveOnSurface {
            house: HouseId(0),
            entities: vec![id],
            target: SurfaceNode {
                surface: SurfaceId(7),
                cell: cell(2),
            },
            append: false,
        }])
        .unwrap();
        if allowed {
            assert_eq!(
                sim.spatial_pose(id).unwrap().surface_id,
                7,
                "correct entry must be accepted immediately"
            );
        }
        for _ in 0..15 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.spatial_pose(id).unwrap().surface_id == 7,
            allowed,
            "entry {direction}, diagnostics {:?}",
            sim.movement_diagnostics()
        );
    }
}

#[test]
fn direct_diagonal_final_crossing_sets_heading_to_last_actual_edge() {
    let ini = "[Pathfinding]\nPathSmoothing=DirectRay\n[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=2,1\nTo=2,1\nHeight=1\nLandType=Clear\n[SurfaceLink:Up]\nFrom=2,1,0\nTo=2,1,7\nEntryDirections=E\n[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Drive\n";
    let compiled = compile_ini("corner-heading.ini", ini).unwrap();
    let template = compiled.symbols.template("Mover").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..2)
                .flat_map(|y| (0..3).map(move |x| (CellCoord { x, y }, terrain(0, false))))
                .collect(),
        )
        .unwrap(),
    );
    let scene = InitialScene {
        spawns: vec![spawn(template, 0)],
        ..Default::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map, &scene, &[]).unwrap();
    let id = sim.entities().next().unwrap();
    let target = CellCoord { x: 2, y: 1 };
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target,
        append: false,
    }])
    .unwrap();
    assert!(sim.movement_work().straight_checks > 0);
    let mut previous = sim.position(id).unwrap().cell_floor();
    let mut two_faces = false;
    for _ in 0..10 {
        if sim.movement_status(id).unwrap().arrivals > 0 {
            break;
        }
        sim.step(&[]).unwrap();
        let now = sim.position(id).unwrap().cell_floor();
        two_faces |= previous == CellCoord { x: 1, y: 0 } && now == target;
        previous = now;
    }
    assert!(two_faces, "expected one frame to cross south then east");
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![id],
        target: SurfaceNode {
            surface: SurfaceId(7),
            cell: target,
        },
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.spatial_pose(id).unwrap().surface_id,
        7,
        "last crossed edge is east"
    );
}

#[test]
fn teleport_does_not_reuse_heading_from_before_discontinuous_relocation() {
    let ini = "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=4,0\nTo=4,0\nHeight=1\nLandType=Clear\n\
[SurfaceLink:Up]\nFrom=4,0,0\nTo=4,0,7\nEntryDirections=E\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n[Locomotor:Warp]\nMode=Teleport\n\
[Status:Warp]\nOverrideLocomotor=Warp\n\
[Event:On]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_ValueGT(Counter(Self,Switch),0)\nEffect=Eff_ApplyStatus(Self,Warp)\n\
[Event:Off]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_ValueLT(Counter(Self,Switch),1)\nEffect=Eff_RemoveStatus(Self,Warp)\n\
[Entity:Mover]\nLocomotor=Drive\nCounters=Switch\nEvents=On,Off\n";
    let compiled = compile_ini("teleport-heading.ini", ini).unwrap();
    let template = compiled.symbols.template("Mover").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let map = Arc::new(
        StaticMap::from_cells((0..5).map(|x| (cell(x), terrain(0, false))).collect()).unwrap(),
    );
    let scene = InitialScene {
        spawns: vec![spawn(template, 0)],
        ..Default::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map, &scene, &[]).unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: cell(2),
        append: false,
    }])
    .unwrap();
    for _ in 0..10 {
        if sim.movement_status(id).unwrap().arrivals > 0 {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(id).unwrap().cell_floor(), cell(2));
    sim.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::Entity(id),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: cell(4),
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.position(id).unwrap().cell_floor(), cell(4));
    sim.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::Entity(id),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![id],
        target: SurfaceNode {
            surface: SurfaceId(7),
            cell: cell(4),
        },
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.spatial_pose(id).unwrap().surface_id,
        0,
        "teleport must not reuse the old eastward entry"
    );
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        if sim.spatial_pose(id).unwrap().surface_id == 7 {
            break;
        }
    }
    assert_eq!(
        sim.spatial_pose(id).unwrap().surface_id,
        7,
        "moving away and entering east establishes a fresh heading"
    );
}

#[test]
fn timed_crossing_reserves_exit_hides_and_obeys_new_order() {
    let ini = "[SurfaceLink:Out]\nFrom=1,0,0\nTo=5,0,0\nEntryDirections=E\nTransitTicks=5\n\
[SurfaceLink:Back]\nFrom=5,0,0\nTo=1,0,0\nTransitTicks=4\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Drive\n[Entity:Stopper]\n";
    let compiled = compile_ini("passage.ini", ini).unwrap();
    let template = compiled.symbols.template("Mover").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| (cell(x), terrain(0, (2..=4).contains(&x))))
                .collect(),
        )
        .unwrap(),
    );
    let scene = InitialScene {
        spawns: vec![spawn(template, 0)],
        ..Default::default()
    };
    // A static occupant cannot be pushed through the far end.
    let mut blocked = scene.clone();
    let mut blocker = spawn(template, 0);
    blocker.cell = cell(5);
    blocker.template = compiled.symbols.template("Stopper").unwrap();
    blocked.spawns.push(blocker);
    let mut sim =
        Sim::try_start_on_map(compiled.rules.clone(), houses(), map.clone(), &blocked, &[])
            .unwrap();
    let mover = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: cell(6),
        append: false,
    }])
    .unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        assert!(sim.position(mover).unwrap().cell_floor().x < 2);
    }
    for remove in [true, false] {
        let mut sim =
            Sim::try_start_on_map(compiled.rules.clone(), houses(), map.clone(), &scene, &[])
                .unwrap();
        let id = sim.entities().next().unwrap();
        let go = |x| Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: cell(x),
            append: false,
        };
        sim.step(&[go(6)]).unwrap();
        for _ in 0..15 {
            if sim.position(id).is_none() {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(sim.is_alive(id) && sim.spatial_pose(id).is_none());
        let mut count = 0;
        sim.visit_render_entities(|_| count += 1);
        assert_eq!(count, 0);
        let occupied = |sim: &Sim| {
            sim.debug_node_occupied(SurfaceNode {
                cell: cell(5),
                surface: SurfaceId(0),
            })
        };
        assert!(occupied(&sim));
        sim.step(&[go(7)]).unwrap();
        assert_eq!(sim.entities().count(), 1);
        if remove {
            sim.step(&[Command::Despawn { entity: id }]).unwrap();
            for _ in 0..10 {
                sim.step(&[]).unwrap();
            }
            assert!(!sim.is_alive(id));
            assert!(!occupied(&sim));
        } else {
            for _ in 0..3 {
                sim.step(&[]).unwrap();
                assert_eq!(sim.position(id), None);
            }
            sim.step(&[]).unwrap();
            assert!(sim.position(id).is_some());
            for _ in 0..12 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.position(id).unwrap().cell_floor(), cell(7));
        }
    }
}
