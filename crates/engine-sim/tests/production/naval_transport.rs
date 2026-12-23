// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, TemplateId, compile_ini};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const INI: &str = "\
[Tag:TroopCarrier]
[Tag:FootPassenger]
[Tag:Combatant]
[Filter:FriendlyCarrier]
AllowRelation=Ally
RequireTags=TroopCarrier
Condition=Cond_SameOwner(Self,Target)
[Locomotor:Boat]
Mode=Ground
SpeedPerTick=0.5
Surfaces=Water
[Locomotor:Swim]
Mode=Ground
SpeedPerTick=0.25
Surfaces=Ground|Water
SpeedByLand=Water(0.8)
[Locomotor:Foot]
Mode=Ground
SpeedPerTick=0.5
[Entity:Lander]
@PublicBinding=yes
Locomotor=Boat
Container.Capacity=3
Vitality.MaxHP=100
Events=Evacuate
Tags=Combatant,TroopCarrier
Abilities=ExitAll,Scuttle
[Ability:Scuttle]
TriggerMode=Active
Effects=Eff_DealDamage(Self,100)
[Event:Evacuate]
Event=OnDeath
Effect=Eff_VisitContents(Self,AttemptExit)
[Effect:AttemptExit]
Op=Eff_ExitContainer(Target,Blocked=Stay)
[Entity:Passenger]
@PublicBinding=yes
Locomotor=Foot
Tags=Combatant,FootPassenger
Abilities=Board
Events=Disembark
[Entity:Swimmer]
Locomotor=Swim
[Entity:Rock]
Footprint.Surfaces=Ground|Water
[Ability:Board]
TriggerMode=Active
CastSteps=Pick
[CastStep:Pick]
Input=Entity
TargetFilter=FriendlyCarrier
Effects=Eff_EnterContainer(Self,Target)
[Ability:ExitAll]
TriggerMode=Active
Effects=Eff_VisitContents(Self,Debark)
[Effect:Debark]
Op=Eff_SignalAfter(Target,Disembark,1)
[Event:Disembark]
Event=OnCustomSignal(Disembark)
Effect=Eff_ExitContainer(Self)
";

struct Harness {
    sim: Sim,
    lander: TemplateId,
    passenger: TemplateId,
    swimmer: TemplateId,
    rock: TemplateId,
    board: AbilityId,
    exit: AbilityId,
}

fn setup() -> Harness {
    let compiled = compile_ini("transport.ini", INI).unwrap();
    let cells = (0..8)
        .flat_map(|y| {
            (0..8).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        land_type: if x >= 4 { 3 } else { 0 },
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    Harness {
        sim,
        lander: compiled.symbols.template("Lander").unwrap(),
        passenger: compiled.symbols.template("Passenger").unwrap(),
        swimmer: compiled.symbols.template("Swimmer").unwrap(),
        rock: compiled.symbols.template("Rock").unwrap(),
        board: compiled.symbols.ability("Board").unwrap(),
        exit: compiled.symbols.ability("ExitAll").unwrap(),
    }
}

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn spawn(h: &mut Harness, template: TemplateId, house: u32, x: i32, y: i32) -> EntityId {
    let before: std::collections::BTreeSet<EntityId> = h.sim.entities().collect();
    h.sim
        .step(&[Command::Spawn {
            template,
            house: HouseId(house),
            position: pos(x, y),
        }])
        .unwrap();
    h.sim
        .entities()
        .find(|id| !before.contains(id))
        .expect("new entity")
}

fn board(h: &mut Harness, house: u32, passenger: EntityId, lander: EntityId) -> bool {
    let before = h.sim.container_templates(lander).count();
    let house_id = HouseId(house);
    if h.sim
        .step(&[Command::RequestAbility {
            house: house_id,
            caster: passenger.into(),
            ability: h.board,
        }])
        .is_err()
    {
        return false;
    }
    let Some(cast) = h.sim.cast_sessions(passenger).first().map(|c| c.id) else {
        return false;
    };
    if h.sim
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: house_id,
            caster: passenger.into(),
            cast,
            target: AbilityTarget::Entity(lander),
        }])
        .is_err()
    {
        return false;
    }
    h.sim.step(&[]).unwrap();
    h.sim.container_templates(lander).count() > before
}

fn unload(h: &mut Harness, house: u32, lander: EntityId) {
    let house_id = HouseId(house);
    h.sim
        .step(&[Command::RequestAbility {
            house: house_id,
            caster: lander.into(),
            ability: h.exit,
        }])
        .unwrap();
    for _ in 0..3 {
        h.sim.step(&[]).unwrap();
    }
}

#[test]
fn boarding_checks_owner_capacity_and_keeps_extra_passengers_spatial() {
    let mut h = setup();
    let lander_template = h.lander;
    let passenger_template = h.passenger;
    let lander = spawn(&mut h, lander_template, 0, 4, 2);
    let own: Vec<_> = [(3, 1), (2, 1), (2, 2)]
        .into_iter()
        .map(|(x, y)| spawn(&mut h, passenger_template, 0, x, y))
        .collect();
    let enemy = spawn(&mut h, passenger_template, 1, 3, 2);
    assert!(!board(&mut h, 1, enemy, lander), "enemy cannot board");
    assert!(board(&mut h, 0, own[0], lander));
    assert!(board(&mut h, 0, own[1], lander));
    assert!(board(&mut h, 0, own[2], lander));
    assert_eq!(h.sim.container_templates(lander).count(), 3);
    let extra = spawn(&mut h, passenger_template, 0, 1, 3);
    assert!(!board(&mut h, 0, extra, lander), "capacity is enforced");
    assert!(h.sim.spatial_pose(extra).is_some());
    assert_eq!(h.sim.container_templates(lander).count(), 3);
}

#[test]
fn shore_landing_is_partial_and_retains_until_space_reopens() {
    let mut h = setup();
    let lander_template = h.lander;
    let passenger_template = h.passenger;
    let rock_template = h.rock;
    let lander = spawn(&mut h, lander_template, 0, 4, 2);
    let crew: Vec<_> = [(2, 1), (2, 2), (2, 3)]
        .into_iter()
        .map(|(x, y)| spawn(&mut h, passenger_template, 0, x, y))
        .collect();
    for p in crew {
        assert!(board(&mut h, 0, p, lander), "{:?}", h.sim.diagnostics());
    }
    // Block every adjacent land cell.
    let rocks: Vec<_> = [(3, 1), (3, 2), (3, 3)]
        .into_iter()
        .map(|(x, y)| spawn(&mut h, rock_template, 0, x, y))
        .collect();
    unload(&mut h, 0, lander);
    assert_eq!(h.sim.container_templates(lander).count(), 3);
    // Free one shore cell; exactly one passenger lands there.
    h.sim
        .step(&[Command::Despawn { entity: rocks[1] }])
        .unwrap();
    unload(&mut h, 0, lander);
    assert_eq!(h.sim.container_templates(lander).count(), 2);
    assert!(
        h.sim.entities().any(|e| {
            h.sim.template(e) == Some(passenger_template)
                && h.sim
                    .spatial_pose(e)
                    .is_some_and(|p| p.position.cell_floor() == CellCoord { x: 3, y: 2 })
        }),
        "landed passenger must occupy the freed shore cell"
    );
    // Free the next cell; another passenger leaves and the last stays aboard.
    h.sim
        .step(&[Command::Despawn { entity: rocks[0] }])
        .unwrap();
    unload(&mut h, 0, lander);
    assert_eq!(h.sim.container_templates(lander).count(), 1);
    // Free the last cell; the remaining passenger finally lands.
    h.sim
        .step(&[Command::Despawn { entity: rocks[2] }])
        .unwrap();
    unload(&mut h, 0, lander);
    assert_eq!(h.sim.container_templates(lander).count(), 0);
}

#[test]
fn destroying_host_cleans_up_contained_crew() {
    let mut h = setup();
    let lander_template = h.lander;
    let passenger_template = h.passenger;
    let lander = spawn(&mut h, lander_template, 0, 4, 2);
    let a = spawn(&mut h, passenger_template, 0, 2, 1);
    let b = spawn(&mut h, passenger_template, 0, 2, 2);
    assert!(board(&mut h, 0, a, lander));
    assert!(board(&mut h, 0, b, lander));
    h.sim.step(&[Command::Despawn { entity: lander }]).unwrap();
    assert!(h.sim.spatial_pose(lander).is_none());
    assert!(h.sim.spatial_pose(a).is_none());
    assert!(h.sim.spatial_pose(b).is_none());
    assert_eq!(h.sim.entities().count(), 0);
}

#[test]
fn swimmer_traverses_water_and_returns_to_land_while_boat_stays_afloat() {
    let mut h = setup();
    let swimmer_template = h.swimmer;
    let lander_template = h.lander;
    let swimmer = spawn(&mut h, swimmer_template, 0, 2, 4);
    for target in [CellCoord { x: 5, y: 4 }, CellCoord { x: 1, y: 4 }] {
        h.sim
            .step(&[Command::Move {
                house: HouseId(0),
                entities: vec![swimmer],
                target,
                append: false,
            }])
            .unwrap();
        for _ in 0..20 {
            h.sim.step(&[]).unwrap();
        }
        assert_eq!(
            h.sim.spatial_pose(swimmer).unwrap().position.cell_floor(),
            target,
            "amphibious unit must cross and return: {:?}",
            h.sim.diagnostics()
        );
    }
    let boat = spawn(&mut h, lander_template, 0, 4, 5);
    h.sim
        .step(&[Command::Move {
            house: HouseId(0),
            entities: vec![boat],
            target: CellCoord { x: 2, y: 5 },
            append: false,
        }])
        .unwrap();
    for _ in 0..10 {
        h.sim.step(&[]).unwrap();
    }
    assert!(
        h.sim
            .spatial_pose(boat)
            .is_some_and(|pose| pose.position.cell_floor().x >= 4),
        "water-only boat must not enter land"
    );
}

#[test]
fn watercraft_sails_under_bridge_while_deck_above_stays_separate() {
    use engine_map::{SurfaceId, SurfaceNode};
    use engine_sim::{InitialEntitySpawn, InitialScene};
    let ini = "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=1,0\nTo=3,0\nHeight=1\nLandType=Clear\n\
[Locomotor:DestroyerHull]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Water\n\
[Locomotor:DeckDrive]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Ground\n\
[Entity:Boat]\nLocomotor=DestroyerHull\n\
[Entity:DeckMover]\nLocomotor=DeckDrive\n";
    let compiled = compile_ini("bridge.ini", ini).unwrap();
    let boat_template = compiled.symbols.template("Boat").unwrap();
    let deck_template = compiled.symbols.template("DeckMover").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..5)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 3,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let spawn = |template: TemplateId, surface_id: u16, x: i32| InitialEntitySpawn {
        cell: CellCoord { x, y: 0 },
        template,
        house: HouseId(0),
        surface_id,
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn(boat_template, 0, 0), spawn(deck_template, 7, 1)],
        ..Default::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &scene,
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (boat, deck) = (ids[0], ids[1]);
    sim.step(&[
        Command::MoveOnSurface {
            house: HouseId(0),
            entities: vec![boat],
            target: SurfaceNode {
                cell: CellCoord { x: 4, y: 0 },
                surface: SurfaceId(0),
            },
            append: false,
        },
        Command::MoveOnSurface {
            house: HouseId(0),
            entities: vec![deck],
            target: SurfaceNode {
                cell: CellCoord { x: 3, y: 0 },
                surface: SurfaceId(7),
            },
            append: false,
        },
    ])
    .unwrap();
    let mut crossed = false;
    let mut deck_crossed = false;
    for _ in 0..120 {
        sim.step(&[]).unwrap();
        let pose = sim.spatial_pose(boat).unwrap();
        assert_eq!(pose.surface_id, 0, "boat stays on the water surface");
        assert_eq!(pose.z.to_bits(), 0, "boat stays below the deck");
        if pose.position.cell_floor().x == 4 {
            crossed = true;
        }
        let deck_pose = sim.spatial_pose(deck).unwrap();
        if sim.movement_status(deck).unwrap().arrivals > 0
            && deck_pose.surface_id == 7
            && deck_pose.position.cell_floor().x == 3
        {
            assert!(deck_pose.z.to_bits() > 0, "deck is above water");
            deck_crossed = true;
        }
        if crossed && deck_crossed {
            break;
        }
    }
    assert!(crossed, "boat should pass under the bridge span");
    assert!(deck_crossed, "deck unit should cross above the span");
}

#[test]
fn destruction_only_releases_riders_with_distinct_legal_landings() {
    for blocked in 0..=3 {
        let mut h = setup();
        let (boat, rider, rock) = (h.lander, h.passenger, h.rock);
        let host = spawn(&mut h, boat, 0, 4, 3);
        let riders = [1, 2, 3].map(|y| {
            let passenger = spawn(&mut h, rider, 0, 1, y);
            assert!(board(&mut h, 0, passenger, host));
            passenger
        });
        for y in 2..2 + blocked {
            spawn(&mut h, rock, 0, 3, y);
        }
        let ability = compile_ini("transport.ini", INI)
            .unwrap()
            .symbols
            .ability("Scuttle")
            .unwrap();
        h.sim
            .step(&[Command::RequestAbility {
                house: HouseId(0),
                caster: host.into(),
                ability,
            }])
            .unwrap();
        assert!(!h.sim.is_alive(host));
        let mut landed = Vec::new();
        for id in riders {
            if h.sim.is_alive(id) {
                let cell = h.sim.position(id).unwrap().cell_floor();
                assert_eq!(cell.x, 3);
                assert!(!landed.contains(&cell));
                landed.push(cell);
            }
        }
        assert_eq!(landed.len(), (3 - blocked) as usize);
        let fresh = spawn(&mut h, boat, 0, 4, 3);
        assert_eq!(h.sim.container_templates(fresh).count(), 0);
    }
    assert!(compile_ini("bad.ini", &INI.replace("Blocked=Stay", "Blocked=Anywhere")).is_err());
}
