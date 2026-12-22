// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn smooth_around_ally(
    moving: bool,
    cost: u32,
    paused: bool,
    reserved: bool,
) -> VecDeque<CellCoord> {
    let ini = format!(
        "[Pathfinding]\nPathSmoothing=Octile\nMovingAllyCost={cost}\nBlockedNeighborPenalty=0\n\
         [Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Track\n"
    );
    let compiled = engine_schema::compile_ini("smoothing-ally.ini", &ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = std::sync::Arc::new(
        engine_map::StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        let mut tile = terrain;
                        tile.blocked = y == 1 && (x == 1 || x == 3);
                        (cell(x, y), tile)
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
    sim.step(&[
        Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(cell(0, 0)),
        },
        Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(cell(2, 0)),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let mover = sim.registry.get(ids[0]).unwrap();
    let ally = sim.registry.get(ids[1]).unwrap();
    if moving {
        sim.install_movement_order(ally, vec![cell(4, 0)], false, OrderKind::Move);
        sim.movement
            .units
            .get_mut(ally.slot)
            .unwrap()
            .path
            .set_single_node(SurfaceNode {
                surface: SurfaceId(0),
                cell: cell(3, 0),
            });
        if reserved {
            let lease = CellLease {
                surface: SurfaceId(0),
                cell: cell(3, 0),
                slot: SubSlot::Whole,
            };
            let access = sim.ground_access(ally);
            assert!(sim.movement.occupancy.occupy_lease(ally, access, lease));
            sim.movement
                .units
                .get_mut(ally.slot)
                .unwrap()
                .set_reserved(Some(lease));
        }
        sim.movement
            .units
            .get_mut(ally.slot)
            .unwrap()
            .set_combat_paused(paused);
    }
    let loco = sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize;
    let def = &sim.rules.locomotors[loco];
    let profile = crate::search::SearchProfile {
        surfaces: def.surfaces.0,
        speed_by_land: &def.speed_by_land,
        corner_mode: sim.rules.pathfinding.corner_mode,
        nav_clearance: def.nav_clearance,
    };
    let context = path_cost::PathCostContext {
        mover,
        excluded: &[],
        profile: &profile,
        nonexclusive: false,
        urgency: 0,
        access: sim.ground_access(mover),
    };
    let ally_node = SurfaceNode {
        surface: SurfaceId(0),
        cell: cell(2, 0),
    };
    assert_eq!(
        sim.smoothing_occupancy_allowed(&context, ally_node, &mut 1000, &mut 0)
            .unwrap(),
        moving && (!paused || reserved)
    );
    assert!(matches!(
        sim.smoothing_occupancy_allowed(&context, ally_node, &mut 0, &mut 0),
        Err(SearchFailure::Budget)
    ));
    let job = PathJob {
        entity: mover,
        house: HouseId(0),
        start: cell(0, 0),
        requested: cell(4, 0),
        target: cell(4, 0),
        old_claim: None,
        locomotor: loco,
        nonexclusive: false,
        urgency: 0,
        direct: false,
        dynamic_unreachable: false,
        projected: Ok(cell(4, 0)),
        remaining: 5000,
        probe: None,
        diagnose_static: false,
        surface: None,
    };
    let mut path = VecDeque::from([
        cell(0, 1),
        cell(0, 2),
        cell(1, 2),
        cell(2, 2),
        cell(3, 2),
        cell(4, 2),
        cell(4, 1),
        cell(4, 0),
    ]);
    let mut cache = PathCostCache::default();
    cache.begin(sim.map.as_ref().unwrap().node_slots());
    Finishing {
        sim: &sim,
        job,
        context: &context,
        snapshot: None,
        trail: None,
        remaining: &mut 5000,
        checks: &mut 0,
        hits: &mut 0,
        cache: &mut cache,
    }
    .flat(&mut path);
    path
}

#[test]
fn smoothing_uses_only_affordable_advancing_allies() {
    let cheap = smooth_around_ally(true, 1, false, false);
    assert!(cheap.contains(&cell(2, 0)), "{cheap:?}");
    assert!(!smooth_around_ally(true, 5, false, false).contains(&cell(2, 0)));
    assert!(!smooth_around_ally(false, 0, false, false).contains(&cell(2, 0)));
    assert!(!smooth_around_ally(true, 0, true, false).contains(&cell(2, 0)));
    assert!(smooth_around_ally(true, 1, true, true).contains(&cell(2, 0)));
}
