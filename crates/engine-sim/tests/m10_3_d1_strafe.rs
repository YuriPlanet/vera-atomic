// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 D1: fixed-wing service flight and one-payment strafing.
use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    Command, EntityId, HouseId, HouseSetup, OperationId, Position, PresentationEvent, ScopeTarget,
    Sim,
};

const RULES: &str = "\
[Tag:Worker]
[Tag:Victim]
[Counter:Energy]
Scope=Entity
Min=0
Max=1
Initial=1
[Counter:Payload]
Scope=Entity
Min=0
Max=1
Initial=1
[Counter:Credits]
Scope=House
Min=0
Max=100
Initial=100
[Counter:Shots]
Scope=House
Min=0
Max=100
Initial=0
[Filter:Enemy]
AllowRelation=Enemy
RequireTags=Victim
[SearchArea:Aim]
Radius=5
TargetFilter=Enemy
[QueueManager:Bays]
Scope=Entity
Capacity=1
ExitOffsets=Offset(0,0)
Service.ClientTag=Worker
Service.Offset=Offset3(0,0,1)
Service.Facing=0
Service.Period=3
Service.Pulse=Replenish
Service.Resource=Payload
[Event:Replenish]
Event=OnCustomSignal(Replenish)
Effect=Eff_AddCounter(Self,Payload,1)
[Event:Fired]
Event=OnFire
Condition=Cond_HasTag(Target,Victim)
Effect=Eff_AddCounter(OwnerHouse,Shots,1)
[Entity:Hub]
Abilities=Dispatch
[Ability:Dispatch]
TriggerMode=Active
ChargeTime=2
QueueManager=Bays
ProductPlacement=Exit
StartCondition=Cond_ValueLT(Side(OwnerHouse),1)
CostMode=Prepay
Cost=Credits(10)
ProduceEntity=Drone
[Locomotor:Hover]
Mode=Flight
SpeedPerTick=0.25
TurnSpeed=0.03125
MinSpeedPerTick=0.015625
FlightGuidance=Course
ApproachTolerance=0.5
ApproachAlignment=0.98
PreferredHeight=2
LiftRate=0.25
Thrust=0.015625
GroundContact=HoverClamp
[Entity:Drone]
Tags=Worker
Locomotor=Hover
Counters=Payload
Events=Fired,Replenish
Abilities=Strike
[Ability:Strike]
TriggerMode=Auto
SearchArea=Aim
Burst=5
BurstDelay=3
Cooldown=76
CostMode=PayOnCast
CostScope=Operation
Cost=Payload(1)
Effects=Eff_DealDamage(Target,1)
[Entity:Target]
Vitality.MaxHP=500
Tags=Victim
";

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|x| {
                    (0..16).map(move |y| {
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

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn setup_rules(rules: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("d1-strafe.ini", rules).unwrap();
    let sim = Sim::try_new_on_map(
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
        map(),
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn setup(extra: &str) -> (Sim, Symbols) {
    setup_rules(&format!("{RULES}\n{extra}"))
}

fn setup_charging() -> (Sim, Symbols) {
    setup_rules(&RULES.replace("Burst=5\n", "ChargeTime=5\nBurst=5\n"))
}

fn setup_projectile() -> (Sim, Symbols) {
    let rules = format!(
        "{}\n{}",
        RULES.replace(
            "Effects=Eff_DealDamage(Target,1)",
            "Effects=Eff_SpawnEntity(Round)",
        ),
        r"
[Locomotor:Shell]
Mode=Ballistic
SpeedPerTick=1.5625
[Entity:Round]
Locomotor=Shell
Events=Intercepted,Timeout
[Event:Intercepted]
Event=OnSpawn
Effect=Eff_DestroyEntity(Self)
[Event:Timeout]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)
"
    );
    setup_rules(&rules)
}

fn deploy_drone(sim: &mut Sim, symbols: &Symbols) -> (EntityId, EntityId) {
    sim.step(&[
        spawn(symbols, "Hub", 0, 1, 1),
        spawn(symbols, "Target", 1, 8, 1),
    ])
    .unwrap();
    let hub = template_of(sim, symbols, "Hub").unwrap();
    let target = template_of(sim, symbols, "Target").unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: hub.into(),
        ability: symbols.ability("Dispatch").unwrap(),
    }])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    let drone = template_of(sim, symbols, "Drone").unwrap();
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(drone),
            symbols.counter("Payload").unwrap()
        ),
        Some(1)
    );
    (drone, target)
}

fn start_attack(sim: &mut Sim, _symbols: &Symbols, drone: EntityId, target: EntityId) {
    sim.step(&[Command::Attack {
        house: HouseId(0),
        entities: vec![drone],
        target,
    }])
    .unwrap();
}

fn shots(sim: &Sim, symbols: &Symbols) -> i64 {
    sim.counter(
        ScopeTarget::House(HouseId(0)),
        symbols.counter("Shots").unwrap(),
    )
    .unwrap_or(0)
}

fn credits(sim: &Sim, symbols: &Symbols) -> Option<i64> {
    sim.counter(
        ScopeTarget::House(HouseId(0)),
        symbols.counter("Credits").unwrap(),
    )
}

fn payload(sim: &Sim, symbols: &Symbols, drone: EntityId) -> Option<i64> {
    sim.counter(
        ScopeTarget::Entity(drone),
        symbols.counter("Payload").unwrap(),
    )
}

fn step_until_shots(sim: &mut Sim, symbols: &Symbols, wanted: i64) {
    for _ in 0..180 {
        sim.step(&[]).unwrap();
        if shots(sim, symbols) >= wanted {
            return;
        }
    }
    panic!("expected {wanted} shots, observed {}", shots(sim, symbols));
}

fn step_expecting_no_weapon_fired(sim: &mut Sim, frames: usize) {
    for _ in 0..frames {
        sim.step(&[]).unwrap();
        assert!(
            sim.presentation_events()
                .iter()
                .all(|event| !matches!(event, PresentationEvent::WeaponFired { .. })),
            "weapon presentation fired before a committed shot"
        );
    }
}

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: position(x, y),
    }
}

fn template_of(sim: &Sim, symbols: &Symbols, name: &str) -> Option<EntityId> {
    let template = symbols.template(name).unwrap();
    sim.entities()
        .find(|&id| sim.template(id) == Some(template))
}

fn distance_cells(sim: &Sim, left: EntityId, right: EntityId) -> i64 {
    let a = sim.position(left).unwrap();
    let b = sim.position(right).unwrap();
    (a.x.to_bits() - b.x.to_bits())
        .abs()
        .max((a.y.to_bits() - b.y.to_bits()).abs())
        >> 32
}

#[test]
fn service_strafe_enters_passes_fires_five_and_returns_to_rearm() {
    let (mut sim, symbols) = setup("");
    sim.step(&[
        spawn(&symbols, "Hub", 0, 1, 1),
        spawn(&symbols, "Target", 1, 8, 1),
    ])
    .unwrap();
    let hub = template_of(&sim, &symbols, "Hub").unwrap();
    let target = template_of(&sim, &symbols, "Target").unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: hub.into(),
        ability: symbols.ability("Dispatch").unwrap(),
    }])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    let drone = template_of(&sim, &symbols, "Drone").unwrap();
    let payload = symbols.counter("Payload").unwrap();
    let shots = symbols.counter("Shots").unwrap();
    let wallet = ScopeTarget::House(HouseId(0));
    let pad = sim.spatial_pose(drone).unwrap().position;
    assert_eq!(sim.counter(ScopeTarget::Entity(drone), payload), Some(1));

    sim.step(&[Command::Attack {
        house: HouseId(0),
        entities: vec![drone],
        target,
    }])
    .unwrap();
    let mut shot_frames = Vec::new();
    let mut max_target_distance = 0;
    let mut last_shots = 0;
    let mut checked_zero_payload = false;
    let mut returned = false;
    for frame in 1..=360 {
        sim.step(&[]).unwrap();
        let count = sim.counter(wallet, shots).unwrap_or(0);
        if count != last_shots {
            for _ in last_shots..count {
                shot_frames.push(frame);
                max_target_distance = max_target_distance.max(distance_cells(&sim, drone, target));
            }
            last_shots = count;
        }
        if count == 1 && !checked_zero_payload {
            assert_eq!(sim.counter(ScopeTarget::Entity(drone), payload), Some(0));
            assert!(
                !sim.cast_sessions(drone).is_empty(),
                "payload zero must not end the already-paid operation"
            );
            checked_zero_payload = true;
        }
        if count == 5 && sim.spatial_pose(drone).unwrap().position == pad {
            returned = true;
            break;
        }
    }
    assert!(checked_zero_payload);
    assert_eq!(last_shots, 5, "five strafe releases");
    assert_eq!(shot_frames.len(), 5);
    assert!(
        shot_frames.windows(2).all(|pair| pair[1] - pair[0] >= 3),
        "{shot_frames:?}"
    );
    assert!(
        (4..=5).contains(&max_target_distance),
        "entered own range before passing: {max_target_distance}"
    );
    assert!(returned, "returned to its pad");
    assert_eq!(
        sim.counter(ScopeTarget::Entity(drone), payload),
        Some(0),
        "single payment per strafing operation"
    );
    assert_eq!(
        sim.counter(wallet, symbols.counter("Credits").unwrap()),
        Some(90)
    );
    assert_eq!(sim.health(target), Some((495, 500)));
    let mut rearmed = false;
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        if sim.counter(ScopeTarget::Entity(drone), payload) == Some(1) {
            rearmed = true;
            break;
        }
    }
    assert!(rearmed, "service pulse rearmed the payload after landing");
}
#[test]
fn stop_before_first_shot_does_not_fire_charge_or_emit_weapon_presentation() {
    let (mut sim, symbols) = setup("");
    sim.set_presentation_enabled(true);
    let (drone, target) = deploy_drone(&mut sim, &symbols);
    start_attack(&mut sim, &symbols, drone, target);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
        assert_eq!(shots(&sim, &symbols), 0);
    }
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![drone],
    }])
    .unwrap();
    step_expecting_no_weapon_fired(&mut sim, 60);
    assert_eq!(shots(&sim, &symbols), 0);
    assert_eq!(payload(&sim, &symbols, drone), Some(1));
    assert_eq!(credits(&sim, &symbols), Some(90));
    assert_eq!(sim.health(target), Some((500, 500)));
    assert!(sim.cast_sessions(drone).is_empty());
}

#[test]
fn target_loss_before_first_shot_spends_nothing_and_cancels_the_operation() {
    let (mut sim, symbols) = setup("");
    sim.set_presentation_enabled(true);
    let (drone, target) = deploy_drone(&mut sim, &symbols);
    start_attack(&mut sim, &symbols, drone, target);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
        assert_eq!(shots(&sim, &symbols), 0);
    }
    sim.step(&[Command::Despawn { entity: target }]).unwrap();
    step_expecting_no_weapon_fired(&mut sim, 60);
    assert_eq!(shots(&sim, &symbols), 0);
    assert_eq!(payload(&sim, &symbols, drone), Some(1));
    assert_eq!(credits(&sim, &symbols), Some(90));
    assert!(sim.cast_sessions(drone).is_empty());
}

#[test]
fn intercepted_first_projectile_still_consumes_the_single_operation_payment() {
    let (mut sim, symbols) = setup_projectile();
    sim.set_presentation_enabled(true);
    let (drone, target) = deploy_drone(&mut sim, &symbols);
    let round = symbols.template("Round").unwrap();
    start_attack(&mut sim, &symbols, drone, target);
    let mut fired = 0usize;
    for _ in 0..180 {
        sim.step(&[]).unwrap();
        fired += sim
            .presentation_events()
            .iter()
            .filter(|event| matches!(event, PresentationEvent::WeaponFired { .. }))
            .count();
        if shots(&sim, &symbols) >= 1 {
            break;
        }
    }
    assert_eq!(shots(&sim, &symbols), 1);
    assert_eq!(fired, 1, "weapon presentation follows a committed launch");
    assert_eq!(payload(&sim, &symbols, drone), Some(0));
    assert_eq!(credits(&sim, &symbols), Some(90));
    assert_eq!(sim.health(target), Some((500, 500)));
    let mut intercepted = false;
    for _ in 0..3 {
        sim.step(&[]).unwrap();
        if sim.entities().all(|id| sim.template(id) != Some(round)) {
            intercepted = true;
            break;
        }
    }
    assert!(intercepted, "OnSpawn interception destroyed the projectile");
    assert_eq!(sim.health(target), Some((500, 500)));
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![drone],
    }])
    .unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        assert_eq!(shots(&sim, &symbols), 1);
    }
    assert_eq!(payload(&sim, &symbols, drone), Some(0));
    assert_eq!(credits(&sim, &symbols), Some(90));
}

#[test]
fn target_loss_before_second_shot_ends_round_without_refund_or_retargeting() {
    let (mut sim, symbols) = setup("");
    let (drone, target) = deploy_drone(&mut sim, &symbols);
    start_attack(&mut sim, &symbols, drone, target);
    step_until_shots(&mut sim, &symbols, 1);
    assert_eq!(payload(&sim, &symbols, drone), Some(0));
    assert_eq!(credits(&sim, &symbols), Some(90));
    assert_eq!(sim.health(target), Some((499, 500)));
    sim.step(&[
        Command::Despawn { entity: target },
        spawn(&symbols, "Target", 1, 8, 1),
    ])
    .unwrap();
    let replacement = template_of(&sim, &symbols, "Target").unwrap();
    assert_ne!(replacement, target);
    assert_eq!(
        payload(&sim, &symbols, drone),
        Some(0),
        "invalidating the round must not refund the paid shot"
    );
    for _ in 0..100 {
        sim.step(&[]).unwrap();
        assert_eq!(
            shots(&sim, &symbols),
            1,
            "an invalidated strafe must not start another round"
        );
    }
    assert_eq!(sim.health(replacement), Some((500, 500)));
    assert_eq!(credits(&sim, &symbols), Some(90));
    assert!(sim.cast_sessions(drone).is_empty());
}

#[test]
fn hold_freezes_remaining_shots_and_resumes_without_another_charge() {
    let (mut sim, symbols) = setup("");
    let (drone, target) = deploy_drone(&mut sim, &symbols);
    start_attack(&mut sim, &symbols, drone, target);
    step_until_shots(&mut sim, &symbols, 1);
    let cast = sim.cast_sessions(drone)[0].id;
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation: OperationId::Cast {
            caster: drone.into(),
            cast,
        },
        held: true,
    }])
    .unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        assert_eq!(shots(&sim, &symbols), 1);
    }
    assert_eq!(payload(&sim, &symbols, drone), Some(0));
    assert_eq!(credits(&sim, &symbols), Some(90));
    assert!(!sim.cast_sessions(drone).is_empty());
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation: OperationId::Cast {
            caster: drone.into(),
            cast,
        },
        held: false,
    }])
    .unwrap();
    step_until_shots(&mut sim, &symbols, 5);
    assert_eq!(payload(&sim, &symbols, drone), Some(0));
    assert_eq!(credits(&sim, &symbols), Some(90));
    assert_eq!(sim.health(target), Some((495, 500)));
}

fn interruption_ends_remaining_shots(kind: &str) {
    let (mut sim, symbols) = setup("");
    let (drone, target) = deploy_drone(&mut sim, &symbols);
    start_attack(&mut sim, &symbols, drone, target);
    step_until_shots(&mut sim, &symbols, 1);
    assert_eq!(payload(&sim, &symbols, drone), Some(0));
    assert_eq!(credits(&sim, &symbols), Some(90));
    match kind {
        "move" => {
            sim.step(&[Command::Move {
                house: HouseId(0),
                entities: vec![drone],
                target: CellCoord { x: 15, y: 14 },
                append: false,
            }])
            .unwrap();
        }
        "stop" => {
            sim.step(&[Command::Stop {
                house: HouseId(0),
                entities: vec![drone],
            }])
            .unwrap();
        }
        "platform" => {
            let hub = template_of(&sim, &symbols, "Hub").unwrap();
            sim.step(&[Command::Despawn { entity: hub }]).unwrap();
        }
        _ => unreachable!(),
    }
    if kind == "platform" {
        assert!(!sim.is_alive(drone), "platform loss invalidates its client");
        assert_eq!(payload(&sim, &symbols, drone), None);
    } else {
        assert_eq!(
            payload(&sim, &symbols, drone),
            Some(0),
            "{kind}: interruption must not refund the paid operation"
        );
    }
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        assert_eq!(
            shots(&sim, &symbols),
            1,
            "{kind}: remaining burst after interruption"
        );
    }
    assert_eq!(credits(&sim, &symbols), Some(90), "{kind}");
    assert_eq!(sim.health(target), Some((499, 500)), "{kind}");
    assert!(sim.cast_sessions(drone).is_empty(), "{kind}");
    if kind == "platform" {
        assert!(!sim.is_alive(drone), "platform loss invalidates its client");
    }
}

#[test]
fn move_stop_and_platform_loss_end_the_remaining_strafe_round() {
    for kind in ["move", "stop", "platform"] {
        interruption_ends_remaining_shots(kind);
    }
}

#[test]
fn explicit_cancel_before_first_shot_spends_nothing() {
    let (mut sim, symbols) = setup_charging();
    sim.set_presentation_enabled(true);
    let (drone, target) = deploy_drone(&mut sim, &symbols);
    start_attack(&mut sim, &symbols, drone, target);
    let mut cast = None;
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        assert_eq!(shots(&sim, &symbols), 0);
        if let Some(session) = sim.cast_sessions(drone).into_iter().next() {
            cast = Some(session.id);
            break;
        }
    }
    let cast = cast.expect("charged weapon operation starts before its first shot");
    assert_eq!(payload(&sim, &symbols, drone), Some(1));
    sim.step(&[
        Command::CancelOperation {
            house: HouseId(0),
            operation: OperationId::Cast {
                caster: drone.into(),
                cast,
            },
        },
        Command::Stop {
            house: HouseId(0),
            entities: vec![drone],
        },
    ])
    .unwrap();
    assert!(sim.cast_sessions(drone).is_empty());
    assert_eq!(payload(&sim, &symbols, drone), Some(1));
    step_expecting_no_weapon_fired(&mut sim, 60);
    assert_eq!(shots(&sim, &symbols), 0);
    assert_eq!(payload(&sim, &symbols, drone), Some(1));
    assert_eq!(credits(&sim, &symbols), Some(90));
    assert_eq!(sim.health(target), Some((500, 500)));
}
