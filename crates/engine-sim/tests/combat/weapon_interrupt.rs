// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support::{setup, spawn};
use engine_map::CellCoord;
use engine_sim::{Command, HouseId, ScopeTarget};

const RULES: &str = "[Tag:Enabled]\n\
[Counter:Wallet]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Shooter]\nLocomotor=Track\nAbilities=Shot\nCounters=Wallet,Switch\nTags=Enabled\nEvents=Disable,Fired\n\
[Entity:Target]\nLocomotor=Track\nVitality.MaxHP=100\n\
[Event:Disable]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_SetTag(Self,Enabled,false)\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=3\n\
[Ability:Shot]\nSearchArea=Aim\nTriggerMode=Auto\nChargeTime=20\nCooldown=30\nStartCondition=Cond_HasTag(Self,Enabled)\nCostMode=Prepay\nCost=Wallet(30)\nEffects=Eff_DealDamage(Target,10)\n";

#[test]
fn repeated_attack_keeps_the_paid_cast_and_changing_target_restarts_it() {
    use engine_sim::AbilityTarget;
    for forced in [false, true] {
        let (mut sim, symbols) = setup(RULES);
        let shooter = symbols.template("Shooter").unwrap();
        let target = symbols.template("Target").unwrap();
        let wallet = symbols.counter("Wallet").unwrap();
        let fired = symbols.counter("Fired").unwrap();
        sim.step(&[
            spawn(shooter, 0, 1, 1),
            spawn(target, 1, 3, 1),
            spawn(target, 1, 1, 3),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let order = |target| {
            if forced {
                Command::ForceAttack {
                    house: HouseId(0),
                    entities: vec![ids[0]],
                    target: AbilityTarget::Entity(target),
                }
            } else {
                Command::Attack {
                    house: HouseId(0),
                    entities: vec![ids[0]],
                    target,
                }
            }
        };
        sim.step(&[order(ids[1])]).unwrap();
        let first = sim.cast_sessions(ids[0])[0].id;
        for _ in 0..4 {
            sim.step(&[order(ids[1])]).unwrap();
            assert!(sim.cast_session(ids[0], first).is_some());
        }
        sim.step(&[order(ids[2])]).unwrap();
        assert!(sim.cast_session(ids[0], first).is_none());
        let second = sim.cast_sessions(ids[0])[0].id;
        for _ in 1..20 {
            sim.step(&[order(ids[2])]).unwrap();
            assert!(sim.cast_session(ids[0], second).is_some());
            assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(70));
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(0));
        }
        sim.step(&[order(ids[2])]).unwrap();
        assert_eq!(sim.health(ids[1]), Some((100, 100)));
        assert_eq!(sim.health(ids[2]), Some((90, 100)));
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(1));
        assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(70));
    }
}

#[test]
fn rejected_orders_keep_charging_and_accepted_orders_cancel_and_refund() {
    for kind in ["stop", "move", "append", "surface", "surface-append"] {
        let moving = kind != "stop";
        let (mut sim, symbols) = setup(RULES);
        let shooter = symbols.template("Shooter").unwrap();
        let target = symbols.template("Target").unwrap();
        let wallet = symbols.counter("Wallet").unwrap();
        let switch = symbols.counter("Switch").unwrap();
        let fired = symbols.counter("Fired").unwrap();
        sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
            .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let session = sim
            .cast_sessions(ids[0])
            .into_iter()
            .next()
            .expect("weapon charging");
        assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(70));
        let order = |house| {
            if kind.starts_with("surface") {
                Command::MoveOnSurface {
                    house,
                    entities: vec![ids[0]],
                    target: engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(0),
                        cell: CellCoord { x: 1, y: 5 },
                    },
                    append: kind == "surface-append",
                }
            } else if moving {
                Command::Move {
                    house,
                    entities: vec![ids[0]],
                    target: CellCoord { x: 1, y: 5 },
                    append: kind == "append",
                }
            } else {
                Command::Stop {
                    house,
                    entities: vec![ids[0]],
                }
            }
        };
        sim.step(&[order(HouseId(1))]).unwrap();
        assert!(
            sim.cast_session(ids[0], session.id).is_some(),
            "foreign input cannot cancel charging"
        );
        assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(70));
        sim.step(&[
            Command::AddCounter {
                target: ScopeTarget::Entity(ids[0]),
                counter: switch,
                delta: 1,
            },
            order(HouseId(0)),
        ])
        .unwrap();
        assert!(
            sim.cast_sessions(ids[0]).is_empty(),
            "accepted order cancels the weapon"
        );
        assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(100));
        assert_eq!(sim.health(ids[1]), Some((100, 100)));
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(0));
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(100));
        assert_eq!(sim.health(ids[1]), Some((100, 100)));
        if moving {
            assert_ne!(
                sim.position(ids[0]),
                Some(crate::test_support::position(1, 1))
            );
        }
    }
}

#[test]
fn target_death_and_reused_slot_cancel_and_refund_without_hitting_replacement() {
    let (mut sim, symbols) = setup(RULES);
    let shooter = symbols.template("Shooter").unwrap();
    let target = symbols.template("Target").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let switch = symbols.counter("Switch").unwrap();
    let fired = symbols.counter("Fired").unwrap();
    sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(70));
    sim.step(&[
        Command::AddCounter {
            target: ScopeTarget::Entity(ids[0]),
            counter: switch,
            delta: 1,
        },
        Command::Despawn { entity: ids[1] },
        spawn(target, 1, 3, 1),
    ])
    .unwrap();
    let replacement = sim
        .entities()
        .find(|&id| sim.template(id) == Some(target))
        .unwrap();
    assert_ne!(replacement, ids[1]);
    assert!(sim.cast_sessions(ids[0]).is_empty());
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(100));
    for _ in 0..25 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(replacement), Some((100, 100)));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), fired), Some(0));
}

#[test]
fn target_leaving_range_cancels_inflight_charge_and_refunds() {
    let (mut sim, symbols) = setup(RULES);
    let shooter = symbols.template("Shooter").unwrap();
    let target = symbols.template("Target").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![ids[1]],
        target: CellCoord { x: 14, y: 1 },
        append: false,
    }])
    .unwrap();
    assert!(
        !sim.cast_sessions(ids[0]).is_empty(),
        "target is still in range"
    );
    for _ in 0..8 {
        if sim.cast_sessions(ids[0]).is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(sim.position(ids[1]).unwrap().cell_floor().x > 4);
    assert!(sim.cast_sessions(ids[0]).is_empty());
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(100));
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
}

#[test]
fn target_changing_to_friendly_cancels_the_charged_shot() {
    let ini = RULES.to_owned()
        + "\n[Entity:Captor]\nAbilities=Capture\n\
[Ability:Capture]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse)\n";
    let (mut sim, symbols) = setup(&ini);
    let shooter = symbols.template("Shooter").unwrap();
    let target = symbols.template("Target").unwrap();
    let captor = symbols.template("Captor").unwrap();
    let capture = symbols.ability("Capture").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    sim.step(&[
        spawn(shooter, 0, 1, 1),
        spawn(target, 1, 3, 1),
        spawn(captor, 0, 7, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(70));
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[2].into(),
        ability: capture,
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[2]).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: ids[2].into(),
        cast,
        target: engine_sim::AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    assert_eq!(sim.owner(ids[1]), Some(HouseId(0)));
    for _ in 0..3 {
        if sim.cast_sessions(ids[0]).is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(sim.cast_sessions(ids[0]).is_empty());
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), wallet), Some(100));
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
}
