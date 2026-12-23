// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! INI regression for operation prepayment locking and refunds.

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    AbilityTarget, CastPhase, Command, HouseId, HouseSetup, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

fn pos(x: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    }
}

fn row_map(cells: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..cells)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn prepaid_ini(maximum: i64) -> String {
    format!(
        "\
[Counter:Money]\nScope=House\nMin=0\nMax={maximum}\nInitial=100\n\
[Counter:Marks]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Tag:Capturable]\n\
[Entity:EntityFactory]\nAbilities=EntityOperation\nTags=Capturable\n\
[Entity:HouseFactory]\nAbilities=HouseOperation\n\
[Entity:Caster]\nAbilities=DirectOperation\n\
[Entity:Victim]\nTags=Capturable\n\
[Entity:Bomb]\nAbilities=Blast\n\
[QueueManager:EntityQueue]\nScope=Entity\nCapacity=1\n\
[QueueManager:HouseQueue]\nScope=House\nCapacity=1\n\
[SearchArea:Victims]\nRadius=1\nMaxTargets=8\nIndexTag=Capturable\n\
[Ability:EntityOperation]\nTriggerMode=Active\nQueueManager=EntityQueue\nChargeTime=1\nCostMode=Prepay\nCost=Money(20)\nCastSteps=Mark,Wait\n\
[Ability:HouseOperation]\nTriggerMode=Active\nQueueManager=HouseQueue\nChargeTime=1\nCostMode=Prepay\nCost=Money(20)\nCastSteps=Mark,Wait\n\
[Ability:DirectOperation]\nTriggerMode=Active\nChargeTime=1\nCostMode=Prepay\nCost=Money(20)\nCastSteps=Mark,Wait\n\
[Ability:Blast]\nTriggerMode=Active\nCastSteps=Destroy\n\
[CastStep:Mark]\nInput=Cell\nCaptureArea=Victims\nEffects=Eff_AddCounter(OwnerHouse,Marks,1)\n\
[CastStep:Wait]\nInput=Cell\n\
[CastStep:Destroy]\nInput=Cell\nCaptureArea=Victims\nEffects=Eff_DestroyEntity(TargetGroup)\n"
    )
}

fn setup_prepaid(maximum: i64) -> (Sim, Vec<engine_sim::EntityId>) {
    let c = compile_ini("prepaid-refunds.ini", &prepaid_ini(maximum)).unwrap();
    let types = ["EntityFactory", "HouseFactory", "Caster", "Victim", "Bomb"]
        .map(|name| c.symbols.template(name).unwrap());
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        row_map(8),
    )
    .unwrap();
    let setup: Vec<_> = types
        .into_iter()
        .zip([1, 0, 3, 2, 6])
        .map(|(template, x)| Command::Spawn {
            template,
            house: HouseId(0),
            position: pos(x),
        })
        .collect();
    sim.step(&setup).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    (sim, ids)
}

#[test]
fn prepaid_operations_refund_only_uncommitted_work() {
    let c = compile_ini("prepaid.ini", &prepaid_ini(200)).unwrap();
    let abilities = ["EntityOperation", "HouseOperation", "DirectOperation"]
        .map(|name| c.symbols.ability(name).unwrap());
    let money = c.symbols.counter("Money").unwrap();
    let marks = c.symbols.counter("Marks").unwrap();
    for effective in [0, 1, 3] {
        let (mut sim, ids) = setup_prepaid(200);
        let mut operations = Vec::new();
        for i in 0..3 {
            operations.push(
                sim.step_with_ability_receipts(&[Command::RequestAbility {
                    house: HouseId(0),
                    caster: ids[i].into(),
                    ability: abilities[i],
                }])
                .unwrap()
                .1
                .single(0)
                .unwrap(),
            );
        }
        for _ in 0..8 {
            if ids[..3].iter().all(|&id| {
                sim.cast_sessions(id)
                    .into_iter()
                    .next()
                    .is_some_and(|cast| cast.phase == CastPhase::WaitingForTarget)
            }) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(40));
        let choices: Vec<_> = ids[..effective]
            .iter()
            .map(|&caster| Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house: HouseId(0),
                caster: engine_sim::AbilityCaster::Entity(caster),
                cast: sim.cast_sessions(caster).into_iter().next().unwrap().id,
                target: AbilityTarget::Cell(CellCoord { x: 2, y: 0 }),
            })
            .collect();
        if !choices.is_empty() {
            sim.step(&choices).unwrap();
        }
        // The Mark step is the effective result and proves the counter write.
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), marks),
            Some(effective as i64),
            "effective={effective}"
        );
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(40));
        let cancel: Vec<_> = operations
            .iter()
            .map(|&operation| Command::CancelOperation {
                house: HouseId(0),
                operation,
            })
            .collect();
        sim.step(&cancel).unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), money),
            Some(40 + 20 * (3 - effective) as i64),
            "effective={effective}"
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), marks),
            Some(effective as i64)
        );
        // Stale receipts cannot refund twice.
        sim.step(&cancel).unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), money),
            Some(40 + 20 * (3 - effective) as i64)
        );
    }
}

#[test]
fn overlapping_invalidations_refund_each_operation_once_and_rollback_on_conflict() {
    for (maximum, deposit, conflict) in [(200, 0, false), (100, 45, false), (200, 0, true)] {
        let conflicting = if conflict {
            ",Eff_SetCounter(OwnerHouse,Money,1),Eff_SetCounter(OwnerHouse,Money,2)"
        } else {
            ""
        };
        let ini = prepaid_ini(maximum).replace(
            "Eff_DestroyEntity(TargetGroup)",
            &format!("Eff_DestroyEntity(TargetGroup){conflicting}"),
        );
        let c = compile_ini("overlapping-refunds.ini", &ini).unwrap();
        let types = ["EntityFactory", "HouseFactory", "Caster", "Victim", "Bomb"]
            .map(|name| c.symbols.template(name).unwrap());
        let abilities = [
            "EntityOperation",
            "HouseOperation",
            "DirectOperation",
            "Blast",
        ]
        .map(|name| c.symbols.ability(name).unwrap());
        let money = c.symbols.counter("Money").unwrap();
        let marks = c.symbols.counter("Marks").unwrap();
        let mut sim = Sim::try_new_on_map(
            c.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            row_map(8),
        )
        .unwrap();
        let setup: Vec<_> = types
            .into_iter()
            .zip([1, 0, 3, 2, 6])
            .map(|(template, x)| Command::Spawn {
                template,
                house: HouseId(0),
                position: pos(x),
            })
            .collect();
        sim.step(&setup).unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let mut operations = Vec::new();
        for i in 0..3 {
            operations.push(
                sim.step_with_ability_receipts(&[Command::RequestAbility {
                    house: HouseId(0),
                    caster: ids[i].into(),
                    ability: abilities[i],
                }])
                .unwrap()
                .1
                .single(0)
                .unwrap(),
            );
        }
        for _ in 0..8 {
            if ids[..3].iter().all(|&id| {
                sim.cast_sessions(id)
                    .into_iter()
                    .next()
                    .is_some_and(|cast| cast.phase == CastPhase::WaitingForTarget)
            }) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        for &caster in &ids[..3] {
            assert_eq!(
                sim.cast_sessions(caster).into_iter().next().unwrap().phase,
                CastPhase::WaitingForTarget
            );
        }
        let select = |caster, cast| Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(caster),
            cast,
            target: AbilityTarget::Cell(CellCoord { x: 2, y: 0 }),
        };
        let choices: Vec<_> = ids[..3]
            .iter()
            .map(|&caster| {
                select(
                    caster,
                    sim.cast_sessions(caster).into_iter().next().unwrap().id,
                )
            })
            .collect();
        sim.step(&choices).unwrap();
        for &caster in &ids[..3] {
            assert_eq!(
                sim.cast_sessions(caster).into_iter().next().unwrap().stage,
                1
            );
        }
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), marks), Some(3));
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(40));
        if deposit > 0 {
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: money,
                delta: deposit,
            }])
            .unwrap();
        }
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: ids[4].into(),
            ability: abilities[3],
        }])
        .unwrap();
        let bomb = sim.cast_sessions(ids[4]).into_iter().next().unwrap().id;
        sim.step(&[select(ids[4], bomb)]).unwrap();
        if conflict {
            assert!(sim.is_alive(ids[0]) && sim.is_alive(ids[3]));
            assert!(
                ids[..3]
                    .iter()
                    .all(|&id| sim.cast_sessions(id).into_iter().next().is_some())
            );
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(40));
            let cancel: Vec<_> = operations
                .iter()
                .map(|&operation| Command::CancelOperation {
                    house: HouseId(0),
                    operation,
                })
                .collect();
            sim.step(&cancel).unwrap();
            // All three operations already committed their Mark step, so the
            // rollback of the conflicting destroy bucket refunds nothing.
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(40));
        } else {
            assert!(!sim.is_alive(ids[0]) && !sim.is_alive(ids[3]));
            assert!(
                ids[..3]
                    .iter()
                    .all(|&id| sim.cast_sessions(id).into_iter().next().is_none())
            );
            let after = 40 + deposit;
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), money),
                Some(after)
            );
            sim.step(&[Command::Spawn {
                template: types[0],
                house: HouseId(0),
                position: pos(1),
            }])
            .unwrap();
            let new_direct = sim
                .step_with_ability_receipts(&[Command::RequestAbility {
                    house: HouseId(0),
                    caster: ids[2].into(),
                    ability: abilities[2],
                }])
                .unwrap()
                .1
                .single(0)
                .unwrap();
            let stale: Vec<_> = operations
                .iter()
                .map(|&operation| Command::CancelOperation {
                    house: HouseId(0),
                    operation,
                })
                .collect();
            sim.step(&stale).unwrap();
            assert!(sim.cast_sessions(ids[2]).into_iter().next().is_some());
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), money),
                Some(after - 20)
            );
            sim.step(&[Command::CancelOperation {
                house: HouseId(0),
                operation: new_direct,
            }])
            .unwrap();
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), money),
                Some(after)
            );
        }
    }
}

#[test]
fn caster_destroyed_by_its_own_effective_step_keeps_locked_fee() {
    let ini = "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Marks]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Caster]\nAbilities=Detonate\nVitality.MaxHP=10\n\
[Ability:Detonate]\nTriggerMode=Active\nCostMode=Prepay\nCost=Money(20)\nCastSteps=Boom\n\
[CastStep:Boom]\nInput=Cell\nEffects=Eff_AddCounter(OwnerHouse,Marks,1),Eff_DealDamage(Self,10)\n";
    let c = compile_ini("self-destruct-cast.ini", ini).unwrap();
    let caster_type = c.symbols.template("Caster").unwrap();
    let ability = c.symbols.ability("Detonate").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let marks = c.symbols.counter("Marks").unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        row_map(4),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: caster_type,
        house: HouseId(0),
        position: pos(1),
    }])
    .unwrap();
    let caster = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(caster),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 2, y: 0 }),
    }])
    .unwrap();
    assert!(!sim.is_alive(caster));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), marks), Some(1));
    // The effective write and self-destruction settle in one bucket; the fee
    // is locked and cannot be refunded by the caster's retirement.
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(80));
}

#[test]
fn two_captured_operations_refund_in_one_bucket_without_locking_on_capture() {
    let ini = "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Tag:Capturable]\n\
[Entity:Caster]\nAbilities=CaptureWait\n\
[Entity:Bomb]\nAbilities=Blast\n\
[Entity:Victim]\nTags=Capturable\n\
[SearchArea:Victims]\nRadius=2\nMaxTargets=8\nIndexTag=Capturable\n\
[Ability:CaptureWait]\nTriggerMode=Active\nCostMode=Prepay\nCost=Money(20)\nCastSteps=Capture,Wait\n\
[CastStep:Capture]\nInput=Cell\nCaptureArea=Victims\n\
[CastStep:Wait]\nInput=Cell\n\
[Ability:Blast]\nTriggerMode=Active\nCastSteps=Destroy\n\
[CastStep:Destroy]\nInput=Cell\nCaptureArea=Victims\nEffects=Eff_DestroyEntity(TargetGroup)\n";
    let c = compile_ini("capture-refund.ini", ini).unwrap();
    let caster = c.symbols.template("Caster").unwrap();
    let bomb = c.symbols.template("Bomb").unwrap();
    let victim = c.symbols.template("Victim").unwrap();
    let capture = c.symbols.ability("CaptureWait").unwrap();
    let blast = c.symbols.ability("Blast").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        row_map(12),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: caster,
            house: HouseId(0),
            position: pos(1),
        },
        Command::Spawn {
            template: caster,
            house: HouseId(0),
            position: pos(5),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(0),
            position: pos(2),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(0),
            position: pos(6),
        },
        Command::Spawn {
            template: bomb,
            house: HouseId(0),
            position: pos(4),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let house = HouseId(0);
    for &id in &ids[..2] {
        sim.step(&[Command::RequestAbility {
            house,
            caster: id.into(),
            ability: capture,
        }])
        .unwrap();
    }
    for _ in 0..8 {
        if ids[..2].iter().all(|&id| {
            sim.cast_sessions(id)
                .into_iter()
                .next()
                .is_some_and(|cast| cast.phase == CastPhase::WaitingForTarget)
        }) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let choices: Vec<_> = ids[..2]
        .iter()
        .enumerate()
        .map(|(i, &caster)| Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house,
            caster: engine_sim::AbilityCaster::Entity(caster),
            cast: sim.cast_sessions(caster).into_iter().next().unwrap().id,
            target: AbilityTarget::Cell(CellCoord {
                x: if i == 0 { 2 } else { 6 },
                y: 0,
            }),
        })
        .collect();
    sim.step(&choices).unwrap();
    // Pure capture stages carry the prepayment forward without locking it.
    assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(60));
    for &id in &ids[..2] {
        assert_eq!(sim.cast_sessions(id).into_iter().next().unwrap().stage, 1);
    }
    sim.step(&[Command::RequestAbility {
        house,
        caster: ids[4].into(),
        ability: blast,
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[4]).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: engine_sim::AbilityCaster::Entity(ids[4]),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 4, y: 0 }),
    }])
    .unwrap();
    assert!(!sim.is_alive(ids[2]) && !sim.is_alive(ids[3]));
    assert!(
        ids[..2]
            .iter()
            .all(|&id| sim.cast_sessions(id).into_iter().next().is_none())
    );
    // Both uncommitted operations refund exactly once in the same bucket.
    assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(100));
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(100));
}

#[test]
fn fee_and_reward_on_the_same_account_settle_once() {
    let ini = "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Marks]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Caster]\nAbilities=Grant\n\
[Ability:Grant]\nTriggerMode=Active\nCostMode=Prepay\nCost=Money(20)\nEffects=Eff_AddCounter(OwnerHouse,Money,10),Eff_AddCounter(OwnerHouse,Marks,1)\n";
    let c = compile_ini("fee-reward.ini", ini).unwrap();
    let caster = c.symbols.template("Caster").unwrap();
    let ability = c.symbols.ability("Grant").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let marks = c.symbols.counter("Marks").unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        row_map(4),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: caster,
        house: HouseId(0),
        position: pos(1),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    let receipt = sim
        .step_with_ability_receipts(&[Command::RequestAbility {
            house: HouseId(0),
            caster: id.into(),
            ability,
        }])
        .unwrap()
        .1
        .single(0)
        .unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), marks), Some(1));
    // 100 - 20 fee + 10 reward on the same account, each settled exactly once.
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(90));
    sim.step(&[Command::CancelOperation {
        house: HouseId(0),
        operation: receipt,
    }])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(90));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), marks), Some(1));
}
