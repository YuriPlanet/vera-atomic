// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_math::SimFixed;
use engine_schema::Symbols;
use engine_schema::compile_ini;
use engine_sim::*;
use std::sync::Arc;

mod beach;

const PLAYER: HouseId = HouseId(0);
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
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|y| {
                    (0..16).map(move |x| {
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
fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn find(sim: &Sim, s: &Symbols, name: &str) -> Vec<EntityId> {
    let t = s.template(name).unwrap();
    sim.entities()
        .filter(|&e| sim.template(e) == Some(t) && sim.owner(e) == Some(PLAYER))
        .collect()
}
fn unit(sim: &Sim, s: &Symbols, name: &str) -> EntityId {
    find(sim, s, name)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("missing {name} at {} {:?}", sim.frame(), sim.diagnostics()))
}
fn tick(sim: &mut Sim, n: u64) {
    for _ in 0..n {
        sim.step(&[]).unwrap();
    }
}
#[test]
fn immediate_burst_and_charged_fire_revalidate_the_target_at_commit() {
    let base = r#"[Tag:Marked]
[Entity:Carrier]
Abilities=Mark
[Entity:Launcher]
Abilities=Shoot
[Entity:Victim]
Vitality.MaxHP=10
[SearchArea:Nearby]
Radius=5
TargetFilter=Enemies
[Filter:Enemies]
AllowRelation=Enemy
RequireTags=Victim
ForbidTags=Marked
[Ability:Mark]
SearchArea=Nearby
TriggerMode=Auto
Cooldown=10
Effects=Eff_SetTag(Target,Marked,true)
[Ability:Shoot]
SearchArea=Nearby
TriggerMode=Auto
Cooldown=10
Effects=Eff_DealDamage(Target,4)
"#;
    for extra in ["", "Burst=2\nBurstDelay=1", "ChargeTime=1"] {
        for invalidated in [false, true] {
            let mut input = format!("{base}{extra}");
            if !invalidated {
                input = input.replace("ForbidTags=Marked", "");
            }
            let compiled = compile_ini("invalidated-intent.ini", &input).unwrap();
            let symbols = compiled.symbols;
            let houses = (0..2)
                .map(|i| HouseSetup {
                    side: i,
                    alliance: i,
                })
                .collect();
            let mut sim = Sim::try_new_on_map(compiled.rules, houses, map()).unwrap();
            let spawn = |name, house, x| Command::Spawn {
                template: symbols.template(name).unwrap(),
                house: HouseId(house),
                position: pos(x, 2),
            };
            sim.step(&[
                spawn("Carrier", 0, 1),
                spawn("Launcher", 0, 2),
                spawn("Victim", 1, 3),
            ])
            .unwrap();
            let victim = sim
                .entities()
                .find(|&id| sim.template(id) == symbols.template("Victim"))
                .unwrap();

            sim.step(&[]).unwrap();

            assert!(sim.has_tag(ScopeTarget::Entity(victim), symbols.tag("Marked").unwrap()));
            assert_eq!(sim.health(victim).unwrap().0 == 10, invalidated, "{extra}");
        }
    }
}
#[test]
fn tunnel_orders_preserve_append_surface_rejection_and_stop() {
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

    for mode in 0..7 {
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

        let mov = |x| Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: cell(x),
            append: true,
        };
        match mode {
            0 => sim.step(&[go(7)]),
            1 => sim.step(&[go(7), mov(6)]),
            2 => sim.step(&[go(7), go(55)]),
            3 => sim.step(&[Command::MoveOnSurface {
                house: HouseId(0),
                entities: vec![id],
                target: SurfaceNode {
                    surface: SurfaceId(0),
                    cell: cell(7),
                },
                append: false,
            }]),
            5 => {
                sim.step(&[go(7)]).unwrap();
                sim.step(&[mov(6), mov(7)])
            }
            6 => {
                let mut commands = vec![go(7)];
                commands.extend((1..MAX_WAYPOINTS).map(|_| mov(7)));
                commands.push(mov(6));
                sim.step(&commands)
            }
            _ => sim.step(&[Command::Stop {
                house: HouseId(0),
                entities: vec![id],
            }]),
        }
        .unwrap();
        let mut hist = vec![];
        for _ in 0..16 {
            sim.step(&[]).unwrap();
            hist.push(sim.position(id).map_or(-1, |p| p.cell_floor().x));
        }

        let expected = [7, 6, 7, 7, 5, 7, 7][mode];
        assert_eq!(hist.last(), Some(&expected), "{hist:?}");
        assert_eq!(hist.contains(&7), mode != 4, "{hist:?}");
    }
}
const RIDE: &str = "[Tag:HostTag]\n[Tag:Entered]\n[Tag:Exited]\n[Tag:HostSeen]\n\
[Entity:Host]\nTags=HostTag\nContainer.Capacity=2\n[Entity:Unit]\nEvents=Start,EnteredEvent,Leave,ExitedEvent\n\
[Filter:HostFilter]\nRequireTags=HostTag\n[SearchArea:Nearby]\nRadius=3\nMaxTargets=1\nIndexTag=HostTag\nTargetFilter=HostFilter\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Nearby,Enter)\n\
[Effect:Enter]\nOp=Eff_EnterContainer(Self,Target)\n\
[Event:EnteredEvent]\nEvent=OnEnterContainer\nEffect=Eff_SetTag(Self,Entered,true),Eff_SetTag(Source,HostSeen,true),Eff_SignalAfter(Self,Leave,1)\n\
[Event:Leave]\nEvent=OnCustomSignal(Leave)\nEffect=Eff_ExitContainer(Self)\n\
[Event:ExitedEvent]\nEvent=OnExitContainer\nEffect=Eff_SetTag(Target,Exited,true)\n";

#[test]
fn passengers_exit_on_the_same_deck_as_the_carrier() {
    let ini = RIDE;
    let input = ini.replace("Leave,1)", "Leave,24)").replace(
        "Container.Capacity=2",
        "Container.Capacity=2\nLocomotor=Drive",
    ) + "
[SurfaceSpan:Deck]
SurfaceId=7
From=2,2
To=8,2
Height=4
LandType=Clear
[SurfaceLink:Up]
From=1,2,0
To=2,2,7
[Locomotor:Drive]
Mode=Ground
SpeedPerTick=1
";
    let a = compile_ini("audit.ini", &input).unwrap();
    let s = a.symbols;
    let mut sim = Sim::try_new_on_map(a.rules, houses(), map()).unwrap();
    let spawn = |name, x| Command::Spawn {
        template: s.template(name).unwrap(),
        house: PLAYER,
        position: pos(x, 2),
    };
    sim.step(&[spawn("Host", 1), spawn("Unit", 0)]).unwrap();
    let host = unit(&sim, &s, "Host");
    let passenger = unit(&sim, &s, "Unit");
    assert_eq!(sim.container_slots(host).count(), 1);
    sim.step(&[Command::MoveOnSurface {
        house: PLAYER,
        entities: vec![host],
        target: SurfaceNode {
            surface: SurfaceId(7),
            cell: CellCoord { x: 6, y: 2 },
        },
        append: false,
    }])
    .unwrap();
    tick(&mut sim, 26);

    let (h, p) = (
        sim.spatial_pose(host).unwrap(),
        sim.spatial_pose(passenger).unwrap(),
    );
    assert_eq!(h.position.cell_floor(), CellCoord { x: 6, y: 2 });
    assert_eq!((h.surface_id, p.surface_id), (7, 7));
    assert_eq!(p.z, h.z);
    assert_ne!(p.position.cell_floor(), h.position.cell_floor());
    assert_eq!(sim.container_slots(host).count(), 0);
}
#[test]
fn blocked_exit_on_a_deck_does_not_fall_back_to_free_ground() {
    let input = RIDE.replace("Leave,1)", "Leave,6)")
        + "
[SurfaceSpan:Deck]
SurfaceId=7
From=5,2
To=6,2
Height=4
LandType=Clear
[Entity:Block]
";
    let a = compile_ini("blocked-exit.ini", &input).unwrap();
    let s = a.symbols;
    let mut sim = Sim::try_new_on_map(a.rules, houses(), map()).unwrap();
    let spawn = |name, x| Command::SpawnOnSurface {
        template: s.template(name).unwrap(),
        house: PLAYER,
        position: pos(x, 2),
        surface_id: 7,
    };
    sim.step(&[spawn("Host", 6), spawn("Unit", 5)]).unwrap();
    let host = unit(&sim, &s, "Host");
    let passenger = unit(&sim, &s, "Unit");
    assert_eq!(sim.container_slots(host).count(), 1);
    sim.step(&[spawn("Block", 5)]).unwrap();
    tick(&mut sim, 8);
    assert_eq!(sim.container_slots(host).count(), 1);
    assert!(sim.spatial_pose(passenger).is_none());
    assert_eq!(sim.spatial_pose(host).unwrap().surface_id, 7);
}
#[test]
fn passenger_exit_obeys_the_movers_clearance() {
    let ini = RIDE;
    let input = ini.replace("[Entity:Unit]", "[Entity:Unit]\nLocomotor=Wide")
        + "
[Locomotor:Wide]
Mode=Ground
SpeedPerTick=1
NavClearance=2
";
    let a = compile_ini("wide.ini", &input).unwrap();
    let s = a.symbols;
    let m = map();
    let mut sim = Sim::try_new_on_map(a.rules, houses(), m.clone()).unwrap();
    let spawn = |name, x| Command::Spawn {
        template: s.template(name).unwrap(),
        house: PLAYER,
        position: pos(x, 6),
    };
    sim.step(&[spawn("Host", 15), spawn("Unit", 14)]).unwrap();
    let host = unit(&sim, &s, "Host");
    let passenger = unit(&sim, &s, "Unit");
    assert_eq!(sim.container_slots(host).count(), 1);
    tick(&mut sim, 2);
    if let Some(p) = sim.spatial_pose(passenger) {
        let node = SurfaceNode {
            cell: p.position.cell_floor(),
            surface: SurfaceId(0),
        };

        assert!(m.clearance(node) >= 2);
        assert!(sim.surface_accepts_move_target(passenger, node));
    } else {
        panic!("legal alternate exit is available");
    }
}
#[test]
fn passengers_travel_with_the_host_through_timed_links_and_detours() {
    let ini = "[Tag:HostTag]
[Entity:Host]
Tags=HostTag
Container.Capacity=2
Locomotor=Drive
[Entity:Unit]
Events=Start
[Filter:HostFilter]
RequireTags=HostTag
[SearchArea:Nearby]
Radius=3
MaxTargets=1
IndexTag=HostTag
TargetFilter=HostFilter
[Event:Start]
Event=OnSpawn
Effect=Eff_SearchArea(Self,Nearby,Enter)
[Effect:Enter]
Op=Eff_EnterContainer(Self,Target)
[Locomotor:Drive]
Mode=Ground
SpeedPerTick=1
";
    let tunnel = "[SurfaceLink:Out]\nFrom=2,6,0\nTo=10,6,0\nEntryDirections=E\nTransitTicks=5\n";
    for with_tunnel in [false, true] {
        for (loaded, attached) in [(0, false), (1, false), (2, false), (1, true)] {
            let input = if with_tunnel {
                format!("{ini}{tunnel}")
            } else {
                ini.to_string()
            };
            let input = if attached {
                input
                    .replace("Eff_EnterContainer", "Eff_AttachEntity")
                    .replace(
                        "[Entity:Unit]",
                        "[Entity:Unit]\nAttachment.Offset=Offset3(0,0,0)",
                    )
            } else {
                input
            };
            let a = compile_ini("loaded.ini", &input).unwrap();
            let s = a.symbols;
            let mut sim = Sim::try_new_on_map(
                a.rules,
                houses(),
                Arc::new(
                    StaticMap::from_cells(
                        (0..16)
                            .flat_map(|y| {
                                (0..16).map(move |x| {
                                    (
                                        CellCoord { x, y },
                                        terrain(0, (3..=9).contains(&x) && y <= 10),
                                    )
                                })
                            })
                            .collect(),
                    )
                    .unwrap(),
                ),
            )
            .unwrap();
            let spawn = |name, x| Command::Spawn {
                template: s.template(name).unwrap(),
                house: PLAYER,
                position: pos(x, 6),
            };
            let mut cmds = vec![spawn("Host", 1)];
            if loaded > 0 {
                cmds.push(spawn("Unit", 0));
            }
            if loaded == 2 {
                cmds.push(Command::Spawn {
                    template: s.template("Unit").unwrap(),
                    house: PLAYER,
                    position: pos(1, 5),
                });
            }
            sim.step(&cmds).unwrap();
            let host = unit(&sim, &s, "Host");
            let passengers = if attached { 0 } else { loaded };
            assert_eq!(sim.container_slots(host).count(), passengers);
            let travel = Command::Move {
                house: PLAYER,
                entities: vec![host],
                target: CellCoord { x: 11, y: 6 },
                append: false,
            };
            sim.step(&[travel]).unwrap();

            let mut inside = false;
            for _ in 0..80 {
                inside |= sim.position(host).is_none();
                assert_eq!(sim.container_slots(host).count(), passengers);
                for passenger in find(&sim, &s, "Unit") {
                    assert_eq!(sim.spatial_pose(passenger).is_some(), attached);
                }
                sim.step(&[]).unwrap();
            }
            assert_eq!(inside, with_tunnel && !attached);
            assert_eq!(
                sim.position(host).unwrap().cell_floor(),
                CellCoord { x: 11, y: 6 }
            );
        }
    }
}

const LIFT: &str = "
[Locomotor:Lift]
Mode=Flight
SpeedPerTick=0.25
PreferredHeight=2
LiftRate=0.25
GroundContact=LandWhenIdle
[Entity:Carrier]
Locomotor=Lift
Container.Capacity=2
[Entity:Block]
";

#[test]
fn an_idle_flight_waits_above_an_occupied_cell_and_reuses_the_lease() {
    let compiled = compile_ini("lift.ini", LIFT).unwrap();
    let s = compiled.symbols;
    let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map()).unwrap();
    let spawn = |name, x| Command::Spawn {
        template: s.template(name).unwrap(),
        house: PLAYER,
        position: pos(x, 3),
    };
    sim.step(&[spawn("Carrier", 2), spawn("Block", 6)]).unwrap();
    let carrier = unit(&sim, &s, "Carrier");
    let block = unit(&sim, &s, "Block");
    let go = |x| Command::Move {
        house: PLAYER,
        entities: vec![carrier],
        target: CellCoord { x, y: 3 },
        append: false,
    };
    sim.step(&[go(45)]).unwrap();
    assert_eq!(sim.spatial_pose(carrier).unwrap().layer, Layer::Ground);
    sim.step(&[go(6)]).unwrap();
    tick(&mut sim, 80);
    let waiting = sim.spatial_pose(carrier).unwrap();
    assert_eq!(waiting.position.cell_floor(), CellCoord { x: 6, y: 3 });
    assert_eq!(waiting.layer, Layer::Air);
    assert!(waiting.z.to_bits() > 0);
    sim.step(&[Command::Despawn { entity: block }]).unwrap();
    tick(&mut sim, 20);
    assert_eq!(sim.spatial_pose(carrier).unwrap().layer, Layer::Ground);
    sim.step(&[go(2)]).unwrap();
    tick(&mut sim, 80);
    assert_eq!(sim.position(carrier), Some(pos(2, 3)));
}

#[test]
fn idle_descent_waits_for_the_top_surface_instead_of_passing_through_it() {
    let ini = format!(
        "{LIFT}
[SurfaceSpan:Deck]
SurfaceId=7
From=9,0
To=12,0
Height=1
LandType=Clear"
    );
    let compiled = compile_ini("deck-flight.ini", &ini).unwrap();
    let s = compiled.symbols;
    let scene = InitialScene {
        spawns: vec![
            spawn(s.template("Carrier").unwrap(), 0),
            InitialEntitySpawn {
                cell: cell(10),
                ..spawn(s.template("Block").unwrap(), 7)
            },
        ],
        ..Default::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &[]).unwrap();
    let carrier = unit(&sim, &s, "Carrier");
    let block = unit(&sim, &s, "Block");
    let deck = sim.spatial_pose(block).unwrap();
    let go = |x| Command::Move {
        house: PLAYER,
        entities: vec![carrier],
        target: cell(x),
        append: false,
    };
    sim.step(&[go(10)]).unwrap();
    tick(&mut sim, 100);
    let waiting = sim.spatial_pose(carrier).unwrap();
    assert_eq!(waiting.layer, Layer::Air);
    assert_eq!(waiting.position.cell_floor(), deck.position.cell_floor());
    assert!(waiting.z > deck.z);
    sim.step(&[Command::Despawn { entity: block }]).unwrap();
    tick(&mut sim, 30);
    let landed = sim.spatial_pose(carrier).unwrap();
    assert_eq!(landed.layer, Layer::Ground);
    assert_eq!((landed.surface_id, landed.z), (7, deck.z));
    sim.step(&[go(2)]).unwrap();
    tick(&mut sim, 100);
    assert_eq!(sim.spatial_pose(carrier).unwrap().surface_id, 0);
    assert_eq!(sim.position(carrier), Some(pos(2, 0)));
}

#[test]
fn idle_descent_rechecks_real_ground_support_after_the_deck_closes() {
    let ini = format!(
        "{LIFT}
[SurfaceSpan:Deck]
SurfaceId=7
From=10,0
To=11,0
Height=1
LandType=Clear
[Counter:Close]\nScope=Entity\nMin=0\nMax=1\nInitial=0
[Event:CloseDeck]\nEvent=OnCounterChanged(Close)\nEffect=Eff_SetSurfaceSpan(Deck,false,Reject)"
    );
    let ini = ini.replace(
        "[Entity:Carrier]\nLocomotor=Lift",
        "[Entity:Carrier]\nLocomotor=Lift\nCounters=Close\nEvents=CloseDeck",
    );
    let compiled = compile_ini("deck-close-flight.ini", &ini).unwrap();
    let s = compiled.symbols;
    let scene = InitialScene {
        spawns: vec![
            spawn(s.template("Carrier").unwrap(), 0),
            InitialEntitySpawn {
                cell: cell(10),
                ..spawn(s.template("Block").unwrap(), 7)
            },
        ],
        ..Default::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &[]).unwrap();
    let carrier = unit(&sim, &s, "Carrier");
    let block = unit(&sim, &s, "Block");
    let close = s.counter("Close").unwrap();
    let go = Command::Move {
        house: PLAYER,
        entities: vec![carrier],
        target: cell(10),
        append: false,
    };
    sim.step(&[go]).unwrap();
    tick(&mut sim, 100);
    let waiting = sim.spatial_pose(carrier).unwrap();
    assert_eq!(waiting.layer, Layer::Air);
    assert_eq!(waiting.position.cell_floor(), CellCoord { x: 10, y: 0 });
    sim.step(&[
        Command::Despawn { entity: block },
        Command::AddCounter {
            target: ScopeTarget::Entity(carrier),
            counter: close,
            delta: 1,
        },
    ])
    .unwrap();
    tick(&mut sim, 60);
    let landed = sim.spatial_pose(carrier).unwrap();
    assert_eq!(landed.layer, Layer::Ground);
    assert_eq!((landed.surface_id, landed.z), (0, SimFixed::from_int(0)));
}

#[test]
fn landing_policy_requires_controlled_lift_and_entity_selectors() {
    for (from, to) in [
        ("Mode=Flight", "Mode=Ballistic"),
        ("LiftRate=0.25", "LiftRate=0"),
        ("PreferredHeight=2", "PreferredHeight=0"),
        (
            "SpeedPerTick=0.25",
            "SpeedPerTick=0.25\nMinSpeedPerTick=0.015625",
        ),
        ("SpeedPerTick=0.25", "SpeedPerTick=0.25\nCirclingRadius=2"),
    ] {
        assert!(
            compile_ini("invalid.ini", &LIFT.replace(from, to)).is_err(),
            "{to}"
        );
    }
    for op in [
        "Cond_OnLand(Self,Water,Water)",
        "Cond_OnLand(OwnerHouse,Water)",
        "Cond_OnLand(Self,Void)",
        "Cond_ContentTag(Self,65536,Missing)",
        "Cond_OnLayer(Global,Ground)",
        "Cond_OnLayer(Self,Invalid)",
        "Cond_HasContents(OwnerHouse)",
        "Cond_CanEnterContainer(Self,Global)",
    ] {
        assert!(
            compile_ini("invalid.ini", &format!("[Condition:Test]\nOp={op}\n")).is_err(),
            "{op}"
        );
    }
}

#[test]
fn land_condition_uses_actual_support_not_underlying_water() {
    let a = compile_ini(
        "support.ini",
        r#"
[Condition:Wet]
Op=Cond_OnLand(Self,Water,Beach)
[SurfaceSpan:Deck]
SurfaceId=7
From=0,0
To=1,0
Height=4
LandType=Clear
[Entity:Hull]
Locomotor=Drive
[Locomotor:Drive]
Mode=Ground
Surfaces=Ground|Water
SpeedByLand=Water(1),Clear(1)
SpeedPerTick=0.09375
"#,
    )
    .unwrap();
    let water = TerrainCell {
        land_type: 3,
        ..terrain(0, false)
    };
    let grid = Arc::new(StaticMap::from_cells(vec![(cell(0), water), (cell(1), water)]).unwrap());
    let hull = a.symbols.template("Hull").unwrap();
    let scene = InitialScene {
        spawns: vec![spawn(hull, 0), spawn(hull, 7)],
        ..Default::default()
    };
    let sim = Sim::try_start_on_map(a.rules, houses(), grid, &scene, &[]).unwrap();
    assert_eq!(sim.entities().count(), 2);
    for id in sim.entities() {
        assert_eq!(
            sim.observe_entity_condition(PLAYER, id, engine_schema::ConditionId(0), &mut 64),
            Ok(sim.spatial_pose(id).unwrap().surface_id == 0)
        );
    }
}
