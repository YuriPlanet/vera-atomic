// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{
    Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, ScopeTarget, Sim,
};
use std::sync::Arc;

fn cell(x: i32) -> CellCoord {
    CellCoord { x, y: 0 }
}

#[test]
fn blocked_leader_keeps_lease_before_follower_arbitrates_and_both_recover() {
    let ini = "[Tag:Blocked]\n[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Pathfinding]\nPassageRules=Rule(Any,Blocked,Self,Any,Block)\n\
[Locomotor:Slow]\nMode=GroundTrack\nSpeed=0.25\n\
[Locomotor:Fast]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Leader]\nLocomotor=Slow\n[Entity:Follower]\nLocomotor=Fast\n\
[Entity:Gate]\nOccupiesCell=no\nCounters=Switch\nEvents=Close,Open\n\
[Event:Close]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_CounterGT(Self,Switch,0)\nEffect=Eff_SetTag(Self,Blocked,true)\n\
[Event:Open]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_CounterLT(Self,Switch,1)\nEffect=Eff_SetTag(Self,Blocked,false)\n";
    let compiled = compile_ini("passage-lease.ini", ini).unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let terrain = TerrainCell {
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..4).map(|x| (cell(x), terrain)).collect()).unwrap());
    let spawns = [("Leader", 1), ("Follower", 0), ("Gate", 2)]
        .into_iter()
        .map(|(name, x)| InitialEntitySpawn {
            cell: cell(x),
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &InitialScene {
            spawns,
            ..Default::default()
        },
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (leader, follower, gate) = (ids[0], ids[1], ids[2]);
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![leader],
            target: cell(2),
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![follower],
            target: cell(3),
            append: false,
        },
    ])
    .unwrap();
    for _ in 0..10 {
        let x = sim.position(leader).unwrap().x.to_bits();
        if x == (1_i64 << 32) + 3 * (1_i64 << 30) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(leader).unwrap().x.to_bits(),
        (1_i64 << 32) + 3 * (1_i64 << 30)
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(gate),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(leader).unwrap().cell_floor(), cell(1));
    assert_eq!(sim.position(follower).unwrap().cell_floor(), cell(0));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(gate),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        if sim.position(follower).unwrap().cell_floor() == cell(1) {
            sim.step(&[Command::Stop {
                house: HouseId(0),
                entities: vec![follower],
            }])
            .unwrap();
            break;
        }
    }
    assert_eq!(sim.position(leader).unwrap().cell_floor(), cell(2));
    assert_eq!(sim.position(follower).unwrap().cell_floor(), cell(1));
    assert_eq!(sim.entities().count(), 3);
}

#[test]
fn blocked_residual_keeps_the_successful_first_segment() {
    let ini = "[Tag:Blocked]\n[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Pathfinding]\nCornerMode=Strict\nPassageRules=Rule(Any,Blocked,Self,Any,Block)\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=0.75\nTurnRate=32768\nMoveWhileTurningAngle=180\nCornerSpeedFactor=1\nCarryOverResidual=true\n\
[Entity:Unit]\nLocomotor=Track\n[Entity:Gate]\nOccupiesCell=no\nCounters=Switch\nEvents=Close,Open\n\
[Event:Close]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_CounterGT(Self,Switch,0)\nEffect=Eff_SetTag(Self,Blocked,true)\n\
[Event:Open]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_CounterLT(Self,Switch,1)\nEffect=Eff_SetTag(Self,Blocked,false)\n";
    let compiled = compile_ini("passage-residual.ini", ini).unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let passable = [(1, 1), (2, 1), (2, 2), (2, 3), (3, 3)];
    let map = Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 0,
                                blocked: !passable.contains(&(x, y)),
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let spawns = [("Unit", 1, 1), ("Gate", 2, 2)]
        .into_iter()
        .map(|(name, x, y)| InitialEntitySpawn {
            cell: CellCoord { x, y },
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &InitialScene {
            spawns,
            ..Default::default()
        },
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (unit, gate) = (ids[0], ids[1]);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: CellCoord { x: 3, y: 3 },
        append: false,
    }])
    .unwrap();
    let before = sim.position(unit).unwrap();
    assert_eq!(before.cell_floor(), CellCoord { x: 2, y: 1 });
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(gate),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    let after = sim.position(unit).unwrap();
    assert_eq!(after.x.to_bits(), (2_i64 << 32) + (1_i64 << 31));
    assert_eq!(after.y.to_bits(), (1_i64 << 32) + (1_i64 << 31));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(gate),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    for _ in 0..50 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(unit).unwrap().cell_floor(),
        CellCoord { x: 3, y: 3 }
    );
}

#[test]
fn blocked_first_segment_never_executes_its_residual_segment() {
    let ini = "[Tag:Blocked]\n[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Pathfinding]\nCornerMode=Strict\nPassageRules=Rule(Any,Blocked,Self,Any,Block)\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nTurnRate=32768\nMoveWhileTurningAngle=180\nCornerSpeedFactor=1\nCarryOverResidual=true\n\
[Status:Slow]\nModifiers=MoveSpeed(25%)\n\
[Entity:Unit]\nLocomotor=Track\nCounters=Switch\nEvents=SlowAtBirth,SpeedUp\n\
[Entity:Gate]\nOccupiesCell=no\nCounters=Switch\nEvents=Close,Open\n\
[Event:SlowAtBirth]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Slow)\n\
[Event:SpeedUp]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_RemoveStatus(Self,Slow)\n\
[Event:Close]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_CounterGT(Self,Switch,0)\nEffect=Eff_SetTag(Self,Blocked,true)\n\
[Event:Open]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_CounterLT(Self,Switch,1)\nEffect=Eff_SetTag(Self,Blocked,false)\n";
    let compiled = compile_ini("passage-first-residual.ini", ini).unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let passable = [(1, 1), (2, 1), (2, 2), (2, 3), (3, 3)];
    let map = Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 0,
                                blocked: !passable.contains(&(x, y)),
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let spawns = [("Unit", 1), ("Gate", 2)]
        .into_iter()
        .map(|(name, x)| InitialEntitySpawn {
            cell: CellCoord { x, y: 1 },
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &InitialScene {
            spawns,
            ..Default::default()
        },
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (unit, gate) = (ids[0], ids[1]);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: CellCoord { x: 3, y: 3 },
        append: false,
    }])
    .unwrap();
    let before = sim.position(unit).unwrap();
    assert_eq!(before.x.to_bits(), (1_i64 << 32) + 3 * (1_i64 << 30));
    sim.step(&[
        Command::AddCounter {
            target: ScopeTarget::Entity(gate),
            counter: switch,
            delta: 1,
        },
        Command::AddCounter {
            target: ScopeTarget::Entity(unit),
            counter: switch,
            delta: 1,
        },
    ])
    .unwrap();
    assert_eq!(
        sim.position(unit).unwrap(),
        before,
        "blocked main segment must not emit dependent residual movement"
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(gate),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    for _ in 0..60 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(unit).unwrap().cell_floor(),
        CellCoord { x: 3, y: 3 }
    );
}

#[test]
fn same_frame_nonexclusive_arrivals_use_shared_phase_prestate() {
    let ini = "[Tag:Blocked]\n[Pathfinding]\nBlockedGoal=Fail\nPassageRules=Rule(Any,Blocked,Self,Any,Block)\n\
[Locomotor:Fast]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Unit]\nLocomotor=Fast\n[Entity:Gate]\nOccupiesCell=no\nLocomotor=Fast\nTags=Blocked\n";
    let compiled = compile_ini("passage-phase.ini", ini).unwrap();
    let terrain = TerrainCell {
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..3).map(|x| (cell(x), terrain)).collect()).unwrap());
    let spawns = [("Unit", 0), ("Gate", 2)]
        .into_iter()
        .map(|(name, x)| InitialEntitySpawn {
            cell: cell(x),
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &InitialScene {
            spawns,
            ..Default::default()
        },
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (unit, gate) = (ids[0], ids[1]);
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![unit],
            target: cell(1),
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![gate],
            target: cell(1),
            append: false,
        },
    ])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(unit).unwrap().cell_floor(), cell(1));
    assert_eq!(sim.position(gate).unwrap().cell_floor(), cell(1));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: cell(0),
        append: false,
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(unit).unwrap().cell_floor(), cell(0));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: cell(1),
        append: false,
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(unit).unwrap().cell_floor(), cell(0));
}

#[test]
fn switching_a_live_straight_route_to_teleport_respects_new_block() {
    let ini = "[Tag:Blocked]\n[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Pathfinding]\nBlockedGoal=Fail\nPassageRules=Rule(Any,Blocked,Self,Any,Block)\n\
[Locomotor:Drive]\nMode=GroundTrack\nSpeed=0.25\n[Locomotor:Warp]\nMode=Teleport\nSpeed=1\n\
[Status:WarpMode]\nOverrideLocomotor=Warp\n\
[Entity:Unit]\nLocomotor=Drive\nCounters=Switch\nEvents=ChangeMode\n\
[Entity:Gate]\nOccupiesCell=no\nCounters=Switch\nEvents=Close,Open\n\
[Event:ChangeMode]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_ApplyStatus(Self,WarpMode)\n\
[Event:Close]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_CounterGT(Self,Switch,0)\nEffect=Eff_SetTag(Self,Blocked,true)\n\
[Event:Open]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_CounterLT(Self,Switch,1)\nEffect=Eff_SetTag(Self,Blocked,false)\n";
    let compiled = compile_ini("straight-warp-block.ini", ini).unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let terrain = TerrainCell {
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..5).map(|x| (cell(x), terrain)).collect()).unwrap());
    let spawns = [("Unit", 0), ("Gate", 4)]
        .into_iter()
        .map(|(name, x)| InitialEntitySpawn {
            cell: cell(x),
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &InitialScene {
            spawns,
            ..Default::default()
        },
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (unit, gate) = (ids[0], ids[1]);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: cell(4),
        append: false,
    }])
    .unwrap();
    assert!(
        sim.movement_work().straight_checks > 0,
        "must start with the direct probe"
    );
    let before = sim.position(unit).unwrap();
    assert_eq!(before.x.to_bits(), 3 * (1_i64 << 30));
    sim.step(&[
        Command::AddCounter {
            target: ScopeTarget::Entity(unit),
            counter: switch,
            delta: 1,
        },
        Command::AddCounter {
            target: ScopeTarget::Entity(gate),
            counter: switch,
            delta: 1,
        },
    ])
    .unwrap();
    assert_eq!(
        sim.position(unit).unwrap(),
        before,
        "teleport must not enter the newly blocked target"
    );
    for _ in 0..4 {
        sim.step(&[]).unwrap();
        assert_ne!(sim.position(unit).unwrap().cell_floor(), cell(4));
    }
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(gate),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        if sim.position(unit).unwrap().cell_floor() == cell(4) {
            break;
        }
    }
    assert_eq!(sim.position(unit).unwrap().cell_floor(), cell(4));
}
