// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TileResourceId, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const GATHER_RULES: &str = "\
[Counter:OreCargo]\nScope=Entity\nMin=0\nMax=4\nInitial=0\n\
[Counter:GemCargo]\nScope=Entity\nMin=0\nMax=4\nInitial=0\n\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Crystal]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Tag:DepotReady]\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n\
[Locomotor:ReturnShift]\nMode=Teleport\n\
[Entity:Worker]\nLocomotor=Ground\nCounters=OreCargo,GemCargo\nEvents=MineOre,MineGem,Deliver\n\
RouteCycle.Resources=Ore,Gem\nRouteCycle.Counters=OreCargo,GemCargo\nRouteCycle.DepotFilter=OwnDepot\nRouteCycle.Signal=Deliver\nRouteCycle.Period=1\nRouteCycle.AutoStart=yes\n\
RouteCycle.ReturnMotion=ReturnShift\nRouteCycle.TransferRange=50\nRouteCycle.DockOffset=Offset(0,0)\n\
[Entity:Depot]\nTags=DepotReady\nOccupiesCell=no\n\
[TileResource:Ore]\nCapacity=100\nInterval=1\nCells=Cell(4,2,40)\nPulse=MineOre\n\
[TileResource:Gem]\nCapacity=100\nInterval=1\nCells=Cell(4,3,40)\nPulse=MineGem\n\
[Filter:OwnDepot]\nRequireTags=DepotReady\nCondition=Cond_SameOwner(Self,Target)\n\
[Event:MineOre]\nEvent=OnCustomSignal(MineOre)\nEffect=Eff_TransferTileCounter(Ore,Self,OreCargo,1,1)\n\
[Event:MineGem]\nEvent=OnCustomSignal(MineGem)\nEffect=Eff_TransferTileCounter(Gem,Self,GemCargo,1,1)\n\
[Event:Deliver]\nEvent=OnCustomSignal(Deliver)\nEffect=Eff_TransferCounterScaled(Self,OreCargo,OwnerHouse,Money,10),Eff_TransferCounterScaled(Self,GemCargo,OwnerHouse,Crystal,5)\n";

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn flat_map(width: i32, height: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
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

fn ore_id(sim_rules: &engine_schema::Symbols) -> TileResourceId {
    TileResourceId(
        sim_rules
            .iter()
            .find(|entry| {
                entry.name == "Ore" && entry.kind == engine_schema::RuleKind::TileResource
            })
            .unwrap()
            .id,
    )
}

#[test]
fn teleport_return_waits_at_zero_speed_and_preserves_depot_identity() {
    let rules = GATHER_RULES.replace(
        "Counters=OreCargo,GemCargo\nEvents=MineOre,MineGem,Deliver\n",
        "Counters=OreCargo,GemCargo,Switch\nEvents=MineOre,MineGem,Deliver,Hold,Release\n",
    ) + "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Status:Hold]\nModifiers=MoveSpeed(0)\n\
[Event:Hold]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Hold)\n\
[Event:Release]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_RemoveStatus(Self,Hold)\n";
    let compiled = compile_ini("a3-teleport-wait.ini", &rules).unwrap();
    let worker_template = compiled.symbols.template("Worker").unwrap();
    let depot_template = compiled.symbols.template("Depot").unwrap();
    let cargo = compiled.symbols.counter("OreCargo").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        flat_map(12, 6),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: worker_template,
            house: HouseId(0),
            position: pos(1, 2),
        },
        Command::Spawn {
            template: depot_template,
            house: HouseId(0),
            position: pos(9, 2),
        },
    ])
    .unwrap();
    let worker = sim
        .entities()
        .find(|&id| sim.template(id) == Some(worker_template))
        .unwrap();
    let start = sim.position(worker).unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(worker),
        counter: cargo,
        delta: 4,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(worker),
        Some(start),
        "zero MoveSpeed must wait before an automatic return teleport"
    );
    assert_eq!(
        sim.gather_resource(worker),
        Some(ore_id(&compiled.symbols)),
        "waiting must keep the selected route and depot"
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(worker),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(worker).unwrap().cell_floor().x,
        9,
        "the preserved depot must be used once movement resumes"
    );
}

#[test]
fn teleport_return_keeps_nonzero_surface_identity() {
    let rules = GATHER_RULES.to_owned()
        + "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=11,5\nHeight=2\nLandType=Clear\n";
    let compiled = compile_ini("a3-teleport-surface.ini", &rules).unwrap();
    let worker_template = compiled.symbols.template("Worker").unwrap();
    let depot_template = compiled.symbols.template("Depot").unwrap();
    let cargo = compiled.symbols.counter("OreCargo").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        flat_map(12, 6),
    )
    .unwrap();
    sim.step(&[
        Command::SpawnOnSurface {
            template: worker_template,
            house: HouseId(0),
            position: pos(1, 2),
            surface_id: 7,
        },
        Command::SpawnOnSurface {
            template: depot_template,
            house: HouseId(0),
            position: pos(9, 2),
            surface_id: 7,
        },
    ])
    .unwrap();
    let worker = sim
        .entities()
        .find(|&id| sim.template(id) == Some(worker_template))
        .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(worker),
        counter: cargo,
        delta: 4,
    }])
    .unwrap();
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(worker).unwrap().cell_floor(),
        CellCoord { x: 9, y: 2 },
        "automatic return teleport must commit on the unit's surface"
    );
    assert_eq!(sim.spatial_pose(worker).unwrap().surface_id, 7);
}

#[test]
fn active_teleport_respects_zero_and_minimum_positive_modifiers() {
    let rules = "\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Warp]\nMode=Teleport\n\
[Status:Hold]\nModifiers=MoveSpeed(0)\n\
[Status:Tickle]\nModifiers=MoveSpeed(0.000001)\n\
[Event:Hold]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Hold)\n\
[Event:Release]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_RemoveStatus(Self,Hold)\n\
[Entity:Warped]\nLocomotor=Warp\nCounters=Switch\nEvents=Hold,Release\n\
[Entity:Tiny]\nLocomotor=Warp\nStatuses=Tickle\n";
    let compiled = compile_ini("a3-active-teleport.ini", rules).unwrap();
    let warped = compiled.symbols.template("Warped").unwrap();
    let tiny = compiled.symbols.template("Tiny").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        flat_map(12, 2),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: warped,
            house: HouseId(0),
            position: pos(1, 1),
        },
        Command::Spawn {
            template: tiny,
            house: HouseId(0),
            position: pos(1, 0),
        },
    ])
    .unwrap();
    let ids: Vec<EntityId> = sim.entities().collect();
    let (held, tiny) = (ids[0], ids[1]);
    let held_start = sim.position(held).unwrap();
    let tiny_start = sim.position(tiny).unwrap();
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![held],
            target: CellCoord { x: 10, y: 1 },
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![tiny],
            target: CellCoord { x: 10, y: 0 },
            append: false,
        },
    ])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(held), Some(held_start));
    assert_eq!(sim.teleport_seq(held).unwrap_or(0), 0);
    assert_eq!(
        sim.position(tiny),
        Some(pos(10, 0)),
        "a tiny positive modifier still commits the complete teleport in one frame"
    );
    assert_ne!(sim.position(tiny), Some(tiny_start));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(held),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(held), Some(pos(10, 1)));
}

#[test]
fn forced_relocate_is_authorized_separately_and_failure_keeps_both_sides() {
    let ini = "\
[Tag:Picked]\n[Tag:Obstacle]\n\
[Locomotor:Warp]\nMode=Teleport\n\
[Status:Hold]\nModifiers=MoveSpeed(0)\n\
[Entity:Caster]\nAbilities=Cast\n\
[Entity:Warped]\nLocomotor=Warp\nStatuses=Hold\nTags=Picked\n\
[Entity:Blocker]\nTags=Obstacle\n\
[SearchArea:Group]\nRadius=1\nMaxTargets=2\nIndexTag=Picked\n\
[Ability:Cast]\nTriggerMode=Active\nCastSteps=Capture,Move\n\
[CastStep:Capture]\nInput=Cell\nCaptureArea=Group\n\
[CastStep:Move]\nInput=Cell\nEffects=Eff_Relocate(TargetGroup,TargetCell)\n";
    let compiled = compile_ini("a3-forced-relocate.ini", ini).unwrap();
    let caster = compiled.symbols.template("Caster").unwrap();
    let warped = compiled.symbols.template("Warped").unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    let ability = compiled.symbols.ability("Cast").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        flat_map(10, 2),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: caster,
            house: HouseId(0),
            position: pos(0, 0),
        },
        Command::Spawn {
            template: warped,
            house: HouseId(0),
            position: pos(1, 0),
        },
        Command::Spawn {
            template: blocker,
            house: HouseId(0),
            position: pos(5, 0),
        },
    ])
    .unwrap();
    let ids: Vec<EntityId> = sim.entities().collect();
    let (caster_id, warped_id, blocker_id) = (ids[0], ids[1], ids[2]);
    let source = sim.position(warped_id).unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster_id.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster_id)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(caster_id),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 1, y: 0 }),
    }])
    .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        stage: 1,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(caster_id),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 5, y: 0 }),
    }])
    .unwrap();
    assert_eq!(sim.position(warped_id), Some(source));
    assert_eq!(sim.position(blocker_id), Some(pos(5, 0)));
    assert_eq!(
        sim.cast_sessions(caster_id)
            .into_iter()
            .next()
            .unwrap()
            .stage,
        1
    );
    sim.step(&[Command::SelectAbilityTarget {
        stage: 1,
        attempt: sim.cast_session(caster_id, cast).unwrap().attempt,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(caster_id),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 8, y: 0 }),
    }])
    .unwrap();
    assert_eq!(
        sim.position(warped_id),
        Some(pos(8, 0)),
        "forced relocation bypasses the zero MoveSpeed teleport gate"
    );
    assert!(sim.cast_sessions(caster_id).is_empty());
}
#[test]
fn ballistic_lead_prediction_uses_committed_terrain_speed() {
    let ini = "\
[Tag:Victim]\n\
[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.5\nSpeedByLand=Road(0.25)\n\
[Locomotor:Shell]\nMode=Ballistic\nGravity=0.25\nSpeedPerTick=0.5\nLeadFactor=1\nInitialAim=Ballistic\nLifetime=30\n\
[Entity:Launcher]\nAbilities=Fire\n\
[Entity:Target]\nVitality.MaxHP=100\nLocomotor=Track\nTags=Victim\n\
[Entity:Shell]\nLocomotor=Shell\nEvents=Impact,Timeout\n\
[SearchArea:Range]\nRadius=16\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Victim\n\
[Ability:Fire]\nSearchArea=Range\nTargetFilter=Enemy\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(Shell)\n\
[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)\n\
[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n";
    let compiled = compile_ini("a3-lead-speed.ini", ini).unwrap();
    let launcher = compiled.symbols.template("Launcher").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let shell = compiled.symbols.template("Shell").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..16).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: u8::from(y == 1),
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
    );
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
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: target,
        house: HouseId(1),
        position: pos(2, 1),
    }])
    .unwrap();
    let target_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(target))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![target_id],
        target: CellCoord { x: 14, y: 1 },
        append: false,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_ne!(
        sim.position(target_id),
        Some(pos(2, 1)),
        "target must already be moving before the shot"
    );
    sim.step(&[Command::Spawn {
        template: launcher,
        house: HouseId(0),
        position: pos(0, 1),
    }])
    .unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        if sim.entities().all(|id| sim.template(id) != Some(shell)) {
            break;
        }
    }
    assert!(
        sim.entities().all(|id| sim.template(id) != Some(shell)),
        "shell must terminate"
    );
    assert_eq!(
        sim.health(target_id),
        Some((60, 100)),
        "lead point must use the target's actual terrain speed"
    );
}

#[test]
fn shared_vector_budget_does_not_starve_projectiles() {
    let ini = "\
[Tag:Z0]\n[Tag:Z1]\n[Tag:Z2]\n[Tag:Z3]\n[Tag:Z4]\n[Tag:Z5]\n[Tag:Z6]\n[Tag:Z7]\n\
[Tag:Victim]\n\
[Locomotor:Still]\nMode=Ground\nSpeedPerTick=0.1\n\
[Locomotor:Flyer]\nMode=Flight\nSpeedPerTick=1.5625\nMinSpeedPerTick=1.5625\nPreferredHeight=2\nLiftRate=10\nBlockedByTags=Z0,Z1,Z2,Z3,Z4,Z5,Z6,Z7\n\
[Locomotor:Shot]\nMode=Ballistic\nGravity=0.25\nSpeedPerTick=0.5\nLifetime=60\nBlockedByTags=Z0\n\
[Entity:Marker]\nLocomotor=Still\nSubCellSlots=5\nCollider.Height=1\n\
[Entity:Flyer]\nLocomotor=Flyer\n\
[Entity:Launcher]\nAbilities=Fire\n\
[Entity:Target]\nTags=Victim\nVitality.MaxHP=100\n\
[Entity:Shot]\nLocomotor=Shot\n\
[SearchArea:Range]\nRadius=20\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Victim\n\
[Ability:Fire]\nSearchArea=Range\nTargetFilter=Enemy\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(Shot)\n";
    let compiled = compile_ini("a3-shared-budget.ini", ini).unwrap();
    let marker = compiled.symbols.template("Marker").unwrap();
    let flyer = compiled.symbols.template("Flyer").unwrap();
    let launcher = compiled.symbols.template("Launcher").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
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
        flat_map(8, 6),
    )
    .unwrap();
    let mut commands = Vec::new();
    for x in 1..=5 {
        for _ in 0..5 {
            commands.push(Command::Spawn {
                template: marker,
                house: HouseId(0),
                position: pos(x, 3),
            });
        }
    }
    commands.push(Command::Spawn {
        template: target,
        house: HouseId(1),
        position: pos(6, 3),
    });
    sim.step(&commands).unwrap();
    let mut spawns = Vec::new();
    for _ in 0..1500 {
        spawns.push(Command::Spawn {
            template: flyer,
            house: HouseId(0),
            position: pos(3, 3),
        });
    }
    sim.step(&spawns).unwrap();
    let flyers: Vec<EntityId> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(flyer))
        .collect();
    assert_eq!(flyers.len(), 1500);
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: flyers.clone(),
        points: vec![CellCoord { x: 2, y: 3 }, CellCoord { x: 4, y: 3 }],
        append: false,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert!(
        sim.vector_collision_budget_exhausted(),
        "fixture must actually exhaust the shared vector sweep budget"
    );
    sim.step(&[Command::Spawn {
        template: launcher,
        house: HouseId(0),
        position: pos(0, 3),
    }])
    .unwrap();
    let mut shell = None;
    for _ in 0..4 {
        shell = sim.entities().find(|&id| sim.template(id) == Some(shot));
        if shell.is_some() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let shell = shell.expect("launcher must fire a projectile");
    let launched = sim.position(shell).unwrap();
    let mut progressed = false;
    for _ in 0..6 {
        sim.step(&[]).unwrap();
        let Some(id) = sim.entities().find(|&id| sim.template(id) == Some(shot)) else {
            progressed = true;
            break;
        };
        if sim.position(id) != Some(launched) {
            progressed = true;
        }
    }
    assert!(
        progressed,
        "a projectile must keep progressing while flight bodies saturate their phase"
    );
    assert!(
        sim.vector_collision_budget_exhausted(),
        "budget exhaustion must remain diagnosable"
    );
}
