// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

const INPUT: &str = "[Tag:Destination]\n[Tag:Package]\n[Tag:Delivered]\n\
\
[Locomotor:Delivery]\nMode=Ballistic\nTrajectory=Arc\nHeight=2\nFlightTime=4\n\
[Entity:Launcher]\nComponents=Transform,Vitality,Weapons\nVitality.MaxHP=100\nWeapons.Slots=Launch\n\
[Entity:Recipient]\nComponents=Transform,Vitality\nVitality.MaxHP=100\nTags=Destination\n\
[Entity:Payload]\nComponents=Transform,Vitality,EcaHost\nVitality.MaxHP=10\nTags=Package\nLocomotor=Delivery\nEvents=Arrival,ProjectileTimeout\n\
[Entity:Interceptor]\nComponents=Transform,Vitality,Weapons\nVitality.MaxHP=100\nWeapons.Slots=Intercept\n\
[SearchArea:Acquisition]\nRadius=8\n[WeaponSlot:Launch]\nAbility=Deliver\nSearchArea=Acquisition\nTargetFilter=DeliveryTarget\n\
[WeaponSlot:Intercept]\nAbility=Stop\nSearchArea=Acquisition\nTargetFilter=PayloadTarget\n\
[Filter:DeliveryTarget]\nAllowRelation=Enemy\nRequireTags=Destination\n\
[Filter:PayloadTarget]\nAllowRelation=Enemy\nRequireTags=Package\n\
[Ability:Deliver]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(Payload)\n\
[Ability:Stop]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,10)\n\
[Event:Arrival]\nEvent=OnReachTarget\nEffect=Eff_SetTag(Target,Delivered,true),Eff_DestroyEntity(Self)\n\
[Event:ProjectileTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n";

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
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
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1_i64 << 31)),
    }
}
fn setup(interceptor: bool) -> (Sim, engine_sim::EntityId, engine_schema::TagId) {
    setup_input(INPUT, interceptor)
}
fn setup_input(
    input: &str,
    interceptor: bool,
) -> (Sim, engine_sim::EntityId, engine_schema::TagId) {
    let compiled = compile_ini("combinations.ini", input).unwrap();
    let delivered = compiled.symbols.tag("Delivered").unwrap();
    let mut commands = vec![
        Command::Spawn {
            template: compiled.symbols.template("Launcher").unwrap(),
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: compiled.symbols.template("Recipient").unwrap(),
            house: HouseId(1),
            position: position(6, 0),
        },
    ];
    if interceptor {
        commands.push(Command::Spawn {
            template: compiled.symbols.template("Interceptor").unwrap(),
            house: HouseId(1),
            position: position(3, 2),
        });
    }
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
        map(),
    )
    .unwrap();
    sim.step(&commands).unwrap();
    let recipient = sim.entities().nth(1).unwrap();
    (sim, recipient, delivered)
}

#[test]
fn delayed_delivery_and_status_use_the_same_generic_arrival_event() {
    let (mut sim, recipient, delivered) = setup(false);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
        assert!(!sim.has_tag(ScopeTarget::Entity(recipient), delivered));
    }
    sim.step(&[]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(recipient), delivered));
    assert_eq!(sim.health(recipient), Some((100, 100)));
}

#[test]
fn ordinary_targeting_and_damage_can_intercept_a_flying_payload() {
    let (mut sim, recipient, delivered) = setup(true);
    sim.step(&[]).unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.has_tag(ScopeTarget::Entity(recipient), delivered));
    assert_eq!(sim.health(recipient), Some((100, 100)));
    assert_eq!(sim.entities().count(), 3);
}

#[test]
fn only_projectiles_with_vitality_are_eligible_for_weapon_acquisition() {
    let without_vitality = INPUT.replace(
        "Components=Transform,Vitality,EcaHost\nVitality.MaxHP=10\nTags=Package",
        "Components=Transform,EcaHost\nTags=Package",
    );
    for (input, should_deliver) in [(INPUT, false), (without_vitality.as_str(), true)] {
        let (mut sim, recipient, delivered) = setup_input(input, true);
        for _ in 0..6 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.has_tag(ScopeTarget::Entity(recipient), delivered),
            should_deliver
        );
        assert_eq!(sim.health(recipient), Some((100, 100)));
        assert!(sim.weapon_diagnostics().is_empty());
    }
}

#[test]
fn arrival_can_deliver_a_counter_without_damage_or_status_tags() {
    let input = format!(
        "[Counter:Cargo]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n{}",
        INPUT.replace(
            "Eff_SetTag(Target,Delivered,true)",
            "Eff_AddCounter(Target,Cargo,7)"
        )
    );
    let compiled = compile_ini("delivery.ini", &input).unwrap();
    let launcher = compiled.symbols.template("Launcher").unwrap();
    let recipient = compiled.symbols.template("Recipient").unwrap();
    let cargo = compiled.symbols.counter("Cargo").unwrap();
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
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: launcher,
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: recipient,
            house: HouseId(1),
            position: position(6, 0),
        },
    ])
    .unwrap();
    let target = sim.entities().nth(1).unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
        assert_eq!(sim.counter(ScopeTarget::Entity(target), cargo), Some(0));
    }
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(target), cargo), Some(7));
    assert_eq!(sim.health(target), Some((100, 100)));
}
