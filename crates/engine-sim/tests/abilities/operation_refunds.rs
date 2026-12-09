// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! INI regression for overlapping operation refunds in a single event bucket.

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

#[test]
fn overlapping_invalidations_refund_each_operation_once_and_rollback_on_conflict() {
    for (maximum, deposit, conflict) in [(200, 0, false), (100, 45, false), (200, 0, true)] {
        let conflicting = if conflict {
            ",Eff_SetCounter(OwnerHouse,Money,1),Eff_SetCounter(OwnerHouse,Money,2)"
        } else {
            ""
        };
        let ini = format!(
            "\
[Counter:Money]\nScope=House\nMin=0\nMax={maximum}\nInitial=100\n\
[Counter:Marks]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Tag:Capturable]\n\
[Entity:EntityFactory]\nAbilities=EntityOperation\nTags=Capturable\n\
[Entity:HouseFactory]\nAbilities=HouseOperation\n\
[Entity:Caster]\nAbilities=DirectOperation\n\
[Entity:Victim]\nTags=Capturable\n\
[Entity:Bomb]\nAbilities=Blast\n\
[QueueManager:EntityQueue]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[QueueManager:HouseQueue]\nScope=House\nMode=SingleThread\nCapacity=1\n\
[SearchArea:Victims]\nRadius=1\nMaxTargets=8\nIndexTag=Capturable\n\
[Ability:EntityOperation]\nTriggerMode=Active\nQueueManager=EntityQueue\nChargeTime=1\nCostMode=Prepay\nCost=Money(20)\nCastSteps=Mark,Wait\n\
[Ability:HouseOperation]\nTriggerMode=Active\nQueueManager=HouseQueue\nChargeTime=1\nCostMode=Prepay\nCost=Money(20)\nCastSteps=Mark,Wait\n\
[Ability:DirectOperation]\nTriggerMode=Active\nChargeTime=1\nCostMode=Prepay\nCost=Money(20)\nCastSteps=Mark,Wait\n\
[Ability:Blast]\nTriggerMode=Active\nCastSteps=Destroy\n\
[CastStep:Mark]\nInput=Cell\nCaptureArea=Victims\nEffects=Eff_AddCounter(OwnerHouse,Marks,1)\n\
[CastStep:Wait]\nInput=Cell\n\
[CastStep:Destroy]\nInput=Cell\nCaptureArea=Victims\nEffects=Eff_DestroyEntity(TargetGroup){conflicting}\n"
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
        let map = Arc::new(
            StaticMap::from_cells(
                (0..8)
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
        );
        let mut sim = Sim::try_new_on_map(
            c.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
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
                sim.step_with_ability_receipt(&[Command::RequestAbility {
                    house: HouseId(0),
                    caster: ids[i],
                    ability: abilities[i],
                }])
                .unwrap()
                .1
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
            house: HouseId(0),
            caster,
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
            caster: ids[4],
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
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), money),
                Some(100)
            );
        } else {
            assert!(!sim.is_alive(ids[0]) && !sim.is_alive(ids[3]));
            assert!(
                ids[..3]
                    .iter()
                    .all(|&id| sim.cast_sessions(id).into_iter().next().is_none())
            );
            let after = (40 + deposit + 60).min(maximum);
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
                .step_with_ability_receipt(&[Command::RequestAbility {
                    house: HouseId(0),
                    caster: ids[2],
                    ability: abilities[2],
                }])
                .unwrap()
                .1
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
