// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    AbilityTarget, Command, HouseId, HouseSetup, Position, RuntimeUnsupportedReason, ScopeTarget,
    Sim,
};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..3)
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

#[test]
fn ability_filter_applies_to_entity_step_not_later_cell_step() {
    let ini = "
[Tag:Allowed]
[Counter:Result]
Scope=House
Min=0
Max=10
Initial=0
[Entity:Caster]
Abilities=Cast
[Entity:Target]
Tags=Allowed
[Filter:Eligible]
AllowRelation=Ally,Self
RequireTags=Allowed
[Ability:Cast]
TriggerMode=Active
TargetFilter=Eligible
CastSteps=Pick,Place
[CastStep:Pick]
Input=Entity
[CastStep:Place]
Input=Cell
Effects=Eff_AddCounter(OwnerHouse,Result,1)
";
    let c = compile_ini("cast-context.ini", ini).unwrap();
    let caster_type = c.symbols.template("Caster").unwrap();
    let target_type = c.symbols.template("Target").unwrap();
    let ability = c.symbols.ability("Cast").unwrap();
    let result = c.symbols.counter("Result").unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    let pos = |x: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template: caster_type,
            house: HouseId(0),
            position: pos(0),
        },
        Command::Spawn {
            template: target_type,
            house: HouseId(0),
            position: pos(1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0],
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[0]).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        house: HouseId(0),
        caster: ids[0],
        cast,
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        house: HouseId(0),
        caster: ids[0],
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 2, y: 0 }),
    }])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), result), Some(1));
}

#[test]
fn admission_target_condition_is_rejected_explicitly() {
    let c = compile_ini(
        "bad-admission.ini",
        "
[Tag:Allowed]
[Entity:Caster]
Abilities=Cast
[Ability:Cast]
TriggerMode=Active
StartCondition=Cond_HasTag(Target,Allowed)
Effects=Eff_SetTag(Self,Allowed,true)
",
    )
    .unwrap();
    let ability = c.symbols.ability("Cast").unwrap();
    let error = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .err()
    .unwrap();
    assert!(error.details.iter().any(|detail| matches!(detail.reason,
        RuntimeUnsupportedReason::Ability(id, field) if id == ability && field.contains("target unavailable"))));
}

#[test]
fn nonfinal_destroy_of_caster_or_captured_member_refunds_queue_once() {
    for scope in ["Entity", "House"] {
        for effect in ["Eff_DestroyEntity(Self)", "Eff_DestroyEntity(TargetGroup)"] {
            let ini = format!(
                "
[Tag:Victim]
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=100
[Counter:Result]
Scope=House
Min=0
Max=10
Initial=0
[Entity:Caster]
Abilities=Cast
[Entity:Target]
Tags=Victim
[SearchArea:Capture]
Radius=1
MaxTargets=8
IndexTag=Victim
[QueueManager:Queue]
Scope={scope}
Mode=SingleThread
Capacity=1
[Ability:Cast]
TriggerMode=Active
QueueManager=Queue
ChargeTime=1
CostMode=Prepay
Cost=Money(30)
CastSteps=First,Last
[CastStep:First]
Input=Cell
CaptureArea=Capture
Effects={effect}
[CastStep:Last]
Input=Cell
Effects=Eff_AddCounter(OwnerHouse,Result,1)
"
            );
            let c = compile_ini("nonfinal-destroy.ini", &ini).unwrap();
            let caster_type = c.symbols.template("Caster").unwrap();
            let target_type = c.symbols.template("Target").unwrap();
            let ability = c.symbols.ability("Cast").unwrap();
            let money = c.symbols.counter("Money").unwrap();
            let result = c.symbols.counter("Result").unwrap();
            let mut sim = Sim::try_new_on_map(
                c.rules,
                vec![HouseSetup {
                    side: 0,
                    alliance: 0,
                }],
                map(),
            )
            .unwrap();
            let pos = |x: i64| Position {
                x: SimFixed::from_bits((x << 32) + (1 << 31)),
                y: SimFixed::from_bits(1 << 31),
            };
            sim.step(&[
                Command::Spawn {
                    template: caster_type,
                    house: HouseId(0),
                    position: pos(0),
                },
                Command::Spawn {
                    template: target_type,
                    house: HouseId(0),
                    position: pos(2),
                },
            ])
            .unwrap();
            let ids: Vec<_> = sim.entities().collect();
            sim.step(&[Command::RequestAbility {
                house: HouseId(0),
                caster: ids[0],
                ability,
            }])
            .unwrap();
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(70));
            for _ in 0..3 {
                if sim.cast_sessions(ids[0]).into_iter().next().is_some() {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            let cast = sim
                .cast_sessions(ids[0])
                .into_iter()
                .next()
                .expect("queued session ready")
                .id;
            sim.step(&[Command::SelectAbilityTarget {
                house: HouseId(0),
                caster: ids[0],
                cast,
                target: AbilityTarget::Cell(CellCoord { x: 2, y: 0 }),
            }])
            .unwrap();
            assert!(
                sim.cast_sessions(ids[0]).into_iter().next().is_none(),
                "{scope} {effect}"
            );
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), money),
                Some(100),
                "{scope} {effect}"
            );
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), result), Some(0));
            sim.step(&[]).unwrap();
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), money),
                Some(100)
            );
        }
    }
}
