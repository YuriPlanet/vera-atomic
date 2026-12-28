// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, CounterId, LandType, QueueManagerId, TemplateId, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, OperationId, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const INI: &str = "\
[Counter:Money]
Scope=House
Min=0
Max=10000
Initial=500
[Counter:Placed]
Scope=Entity
Min=0
Max=1
Initial=0
[Tag:Online]
[Locomotor:Boat]
Mode=Ground
SpeedPerTick=0.5
Surfaces=Water
[Entity:Dock]
Blueprint=yes
Footprint=Rect(2,2)
Footprint.Surfaces=Water
Footprint.Adjacent=Ground
ExitSurfaces=Water
Counters=Placed
Abilities=Place,BuildShip
Events=Activate
[Entity:Ship]
@PublicBinding=yes
Locomotor=Boat
[Entity:Rock]
Footprint.Surfaces=Water
[Entity:Claim]
@PublicBinding=yes
Abilities=Take
[QueueManager:ShipQueue]
Scope=House
Capacity=1
ExitOffsets=Offset(2,0)
[Ability:Place]
TriggerMode=Active
Effects=Eff_PlaceBlueprint(Self),Eff_SetCounter(Self,Placed,1)
[Condition:BuildingPlaced]
Op=Cond_ValueGTE(Counter(Self,Placed),1)
[Event:Activate]
Event=OnCounterChanged(Placed)
Condition=BuildingPlaced
Effect=Eff_SetTag(Self,Online,true)
[Ability:BuildShip]
TriggerMode=Active
QueueManager=ShipQueue
ProduceEntity=Ship
ChargeTime=4
CostMode=Prepay
Cost=Money(100)
StartCondition=BuildingPlaced
[Ability:Take]
TriggerMode=Active
CastSteps=Pick
[CastStep:Pick]
Input=Entity
Effects=Eff_TransferOwner(Target,CasterHouse)
";

struct Harness {
    sim: Sim,
    dock: TemplateId,
    ship: TemplateId,
    rock: TemplateId,
    claim: TemplateId,
    place: AbilityId,
    build: AbilityId,
    take: AbilityId,
    money: CounterId,
    queue: QueueManagerId,
}

fn setup() -> Harness {
    custom(INI, coast(LandType::Clear))
}

fn coast(shore: LandType) -> impl Fn(i32, i32) -> LandType + Copy {
    move |x, _| if x < 4 { shore } else { LandType::Water }
}

fn custom(ini: &str, land: impl Fn(i32, i32) -> LandType + Copy) -> Harness {
    let compiled = compile_ini("naval.ini", ini).unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let build = compiled.symbols.ability("BuildShip").unwrap();
    let queue = compiled.rules.abilities[build.0 as usize]
        .queue_manager
        .unwrap();
    let cells = (0..10)
        .flat_map(|y| {
            (0..10).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        land_type: land(x, y) as u8,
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
        dock: compiled.symbols.template("Dock").unwrap(),
        ship: compiled.symbols.template("Ship").unwrap(),
        rock: compiled.symbols.template("Rock").unwrap(),
        claim: compiled.symbols.template("Claim").unwrap(),
        place: compiled.symbols.ability("Place").unwrap(),
        build,
        take: compiled.symbols.ability("Take").unwrap(),
        money,
        queue,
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

fn request(h: &Harness, caster: EntityId) -> Command {
    Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: h.build,
    }
}

fn money(h: &Harness, house: u32) -> i64 {
    h.sim
        .counter(ScopeTarget::House(HouseId(house)), h.money)
        .unwrap_or_default()
}

fn place_dock(h: &mut Harness, anchor: (i32, i32)) -> (EntityId, bool) {
    let dock = spawn(h, h.dock, 0, anchor.0, anchor.1);
    h.sim
        .step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: dock.into(),
            ability: h.place,
        }])
        .unwrap();
    let placed = h.sim.is_blueprint_pending(dock) == Some(false);
    (dock, placed)
}

fn ships(h: &Harness) -> Vec<EntityId> {
    h.sim
        .entities()
        .filter(|&e| h.sim.template(e) == Some(h.ship))
        .collect()
}

#[test]
fn blueprint_requires_water_adjacent_to_ground() {
    let mut h = setup();
    let dock_template = h.dock;
    let offshore = spawn(&mut h, dock_template, 0, 6, 2);
    let preview = h
        .sim
        .preview_blueprint_at(HouseId(0), offshore, CellCoord { x: 6, y: 2 })
        .unwrap();
    assert!(
        !preview.valid,
        "open water without a shore must be rejected"
    );
    assert!(preview.cells.iter().all(|cell| !cell.available));
    let preview = h
        .sim
        .preview_blueprint_at(HouseId(0), offshore, CellCoord { x: 1, y: 1 })
        .unwrap();
    assert!(!preview.valid, "land footprint must be rejected");
    // Confirmation rejects the same anchor as the preview.
    h.sim
        .step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: offshore.into(),
            ability: h.place,
        }])
        .unwrap();
    assert_eq!(h.sim.is_blueprint_pending(offshore), Some(true));
    let (shore, placed) = place_dock(&mut h, (4, 2));
    assert!(placed, "{:?}", h.sim.diagnostics());
    assert_eq!(h.sim.is_blueprint_pending(shore), Some(false));
}

#[test]
fn shipyard_produces_to_water_exit_and_waits_when_blocked() {
    let mut h = setup();
    let (dock, placed) = place_dock(&mut h, (4, 2));
    assert!(placed, "{:?}", h.sim.diagnostics());
    h.sim.step(&[request(&h, dock)]).unwrap();
    for _ in 0..6 {
        h.sim.step(&[]).unwrap();
    }
    let first = ships(&h);
    assert_eq!(first.len(), 1, "{:?}", h.sim.diagnostics());
    let cell = h.sim.spatial_pose(first[0]).unwrap().position.cell_floor();
    assert_eq!(cell, CellCoord { x: 6, y: 2 }, "ship must exit onto water");
    assert_eq!(money(&h, 0), 400);

    let first = first[0];
    h.sim.step(&[Command::Despawn { entity: first }]).unwrap();
    let rock_template = h.rock;
    let mut blockers = Vec::new();
    for (x, y) in [(6, 2), (5, 1), (6, 1), (7, 1), (7, 2), (6, 3), (7, 3)] {
        blockers.push(spawn(&mut h, rock_template, 0, x, y));
    }
    h.sim.step(&[request(&h, dock)]).unwrap();
    for _ in 0..8 {
        h.sim.step(&[]).unwrap();
    }
    assert!(
        ships(&h).is_empty(),
        "blocked exit must retain the finished product"
    );
    // Free the water exit cell itself; the waiting product leaves there.
    let exit_blocker = blockers[0];
    h.sim
        .step(&[Command::Despawn {
            entity: exit_blocker,
        }])
        .unwrap();
    for _ in 0..3 {
        h.sim.step(&[]).unwrap();
    }
    let after = ships(&h);
    assert_eq!(after.len(), 1, "{:?}", h.sim.diagnostics());
    assert_eq!(
        h.sim.spatial_pose(after[0]).unwrap().position.cell_floor(),
        CellCoord { x: 6, y: 2 },
        "waiting product must spawn at the freed water exit"
    );
}

#[test]
fn naval_orders_refund_on_cancel_owner_change_and_factory_loss() {
    let mut h = setup();
    let (dock, placed) = place_dock(&mut h, (4, 2));
    assert!(placed, "{:?}", h.sim.diagnostics());
    h.sim.step(&[request(&h, dock)]).unwrap();
    let orders = h.sim.house_production_queue(HouseId(0), h.queue);
    assert_eq!(orders.len(), 1);
    assert_eq!(money(&h, 0), 400);
    h.sim
        .step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: OperationId::HouseProduction {
                manager: h.queue,
                order: orders[0].id,
            },
        }])
        .unwrap();
    assert_eq!(money(&h, 0), 500);
    assert!(h.sim.house_production_queue(HouseId(0), h.queue).is_empty());

    // Ownership transfer returns paid orders to the original payer.
    h.sim.step(&[request(&h, dock)]).unwrap();
    assert_eq!(money(&h, 0), 400);
    let claim_template = h.claim;
    let claim = spawn(&mut h, claim_template, 1, 1, 5);
    h.sim
        .step(&[Command::RequestAbility {
            house: HouseId(1),
            caster: claim.into(),
            ability: h.take,
        }])
        .unwrap();
    let cast = h.sim.cast_sessions(claim)[0].id;
    h.sim
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(1),
            caster: claim.into(),
            cast,
            target: AbilityTarget::Entity(dock),
        }])
        .unwrap();
    h.sim.step(&[]).unwrap();
    assert_eq!(h.sim.owner(dock), Some(HouseId(1)));
    // The old owner's paid order is paused because its shipyard changed hands.
    for _ in 0..8 {
        h.sim.step(&[]).unwrap();
    }
    assert!(
        ships(&h).is_empty(),
        "transferred shipyard must not serve the old owner"
    );
    assert_eq!(h.sim.house_production_queue(HouseId(0), h.queue).len(), 1);
    assert_eq!(money(&h, 0), 400);
    // The new owner can operate the captured shipyard from its own queue.
    h.sim
        .step(&[Command::RequestAbility {
            house: HouseId(1),
            caster: dock.into(),
            ability: h.build,
        }])
        .unwrap();
    for _ in 0..6 {
        h.sim.step(&[]).unwrap();
    }
    let built = ships(&h);
    assert_eq!(built.len(), 1, "{:?}", h.sim.diagnostics());
    assert_eq!(h.sim.owner(built[0]), Some(HouseId(1)));
    // Cancel the original owner's stale order and refund its prepayment.
    let stale = h.sim.house_production_queue(HouseId(0), h.queue);
    h.sim
        .step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: OperationId::HouseProduction {
                manager: h.queue,
                order: stale[0].id,
            },
        }])
        .unwrap();
    assert_eq!(money(&h, 0), 500);
    // Factory loss pauses a pending order and spawns nothing elsewhere.
    let (yard, placed) = place_dock(&mut h, (4, 5));
    assert!(placed, "{:?}", h.sim.diagnostics());
    h.sim.step(&[request(&h, yard)]).unwrap();
    assert_eq!(money(&h, 0), 400);
    h.sim.step(&[Command::Despawn { entity: yard }]).unwrap();
    for _ in 0..8 {
        h.sim.step(&[]).unwrap();
    }
    assert_eq!(
        ships(&h).len(),
        1,
        "destroyed shipyard must not spawn another"
    );
    let orders = h.sim.house_production_queue(HouseId(0), h.queue);
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].due_frame, None);
    let view = h
        .sim
        .observe_production(
            HouseId(0),
            engine_sim::UiQueueRef::House { manager: h.queue },
        )
        .unwrap();
    assert_eq!(view.orders[0].phase, engine_sim::UiProductionPhase::Paused);
}

#[test]
fn amphibious_products_cannot_take_the_dry_first_exit() {
    let mut h = custom(
        &INI.replace(
            "Surfaces=Water\n[Entity:Dock]",
            "Surfaces=Ground|Water\n[Entity:Dock]",
        )
        .replace(
            "ExitOffsets=Offset(2,0)",
            "ExitOffsets=Offset(-1,0),Offset(2,0)",
        ),
        coast(LandType::Clear),
    );
    let (dock, placed) = place_dock(&mut h, (4, 2));
    assert!(placed);
    h.sim.step(&[request(&h, dock)]).unwrap();
    for _ in 0..6 {
        h.sim.step(&[]).unwrap();
    }
    assert_eq!(
        h.sim
            .spatial_pose(ships(&h)[0])
            .unwrap()
            .position
            .cell_floor(),
        CellCoord { x: 6, y: 2 }
    );
}

#[test]
fn beach_birth_requires_both_factory_and_product_permission_or_waits_for_water() {
    // src/building.cpp::Find_Exit_Cell asks the product about each candidate.
    // Atomic additionally allows the factory to restrict its own exit cells.
    let mut dry = custom(INI, coast(LandType::Beach));
    assert!(
        !place_dock(&mut dry, (4, 2)).1,
        "Ground alone cannot count a beach as adjacent"
    );
    let dual = "Ground|Beach|Water";
    for (factory, product, beach_exit) in [
        (dual, dual, true),
        ("Ground|Water", dual, false),
        (dual, "Ground|Water", false),
        (dual, "Ground|Beach|Water\nSpeedByLand=Beach(0)", false),
    ] {
        let input = INI
            .replace(
                "Footprint.Adjacent=Ground",
                "Footprint.Adjacent=Ground|Beach",
            )
            .replace("ExitSurfaces=Water", &format!("ExitSurfaces={factory}"))
            .replace(
                "Surfaces=Water\n[Entity:Dock]",
                &format!("Surfaces={product}\n[Entity:Dock]"),
            )
            .replace(
                "ExitOffsets=Offset(2,0)",
                "ExitOffsets=Offset(-1,0),Offset(2,0)",
            );
        let mut h = custom(&input, coast(LandType::Beach));
        let (yard, placed) = place_dock(&mut h, (4, 2));
        assert!(placed);
        let rock = h.rock;
        let blocker = spawn(&mut h, rock, 0, 6, 2);
        h.sim.step(&[request(&h, yard)]).unwrap();
        for _ in 0..8 {
            h.sim.step(&[]).unwrap();
        }
        assert_eq!(money(&h, 0), 400);
        assert_eq!(
            ships(&h).len(),
            usize::from(beach_exit),
            "{factory} / {product}"
        );
        assert_eq!(
            h.sim.house_production_queue(HouseId(0), h.queue).len(),
            usize::from(!beach_exit)
        );
        h.sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
        for _ in 0..3 {
            h.sim.step(&[]).unwrap();
        }
        let delivered = ships(&h);
        assert_eq!(delivered.len(), 1);
        let x = if beach_exit { 3 } else { 6 };
        assert_eq!(
            h.sim.position(delivered[0]),
            Some(pos(x, 2)),
            "{factory} / {product}"
        );
        assert!(h.sim.house_production_queue(HouseId(0), h.queue).is_empty());
        assert_eq!(money(&h, 0), 400, "retry must not charge a second time");
    }
}

#[test]
fn adjacent_surface_must_touch_an_occupied_cell_of_a_sparse_plan() {
    let mut h = custom(
        &INI.replace("Rect(2,2)", "Offset(0,0),Offset(4,0)"),
        |x, y| {
            if (x, y) == (3, 1) {
                LandType::Clear
            } else {
                LandType::Water
            }
        },
    );
    let dock = h.dock;
    let plan = spawn(&mut h, dock, 0, 1, 1);
    // Two isolated patches on either side of one interior land tile.
    let preview = h
        .sim
        .preview_blueprint_at(HouseId(0), plan, CellCoord { x: 1, y: 1 })
        .unwrap();
    assert!(!preview.valid);
}
