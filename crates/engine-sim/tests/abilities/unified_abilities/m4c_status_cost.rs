// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, OperationId, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

#[test]
fn paid_status_operations_ignore_noops_but_refresh_timed_status() {
    let ini = "
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=100
[Status:Permanent]
[Status:Timed]
Duration=30
[Entity:Caster]
Abilities=Apply,Remove,Refresh
[Ability:Apply]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(10)
Effects=Eff_ApplyStatus(Self,Permanent)
[Ability:Remove]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(10)
Effects=Eff_RemoveStatus(Self,Permanent)
[Ability:Refresh]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(10)
Effects=Eff_ApplyStatus(Self,Timed)
";
    let c = compile_ini("status-cost.ini", ini).unwrap();
    let template = c.symbols.template("Caster").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let apply = c.symbols.ability("Apply").unwrap();
    let remove = c.symbols.ability("Remove").unwrap();
    let refresh = c.symbols.ability("Refresh").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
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
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let caster = sim.entities().next().unwrap();
    for (ability, expected) in [
        (remove, 100),
        (apply, 90),
        (apply, 90),
        (remove, 80),
        (refresh, 70),
        (refresh, 60),
    ] {
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: caster.into(),
            ability,
        }])
        .unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), money),
            Some(expected)
        );
    }
}

#[test]
fn paid_modifier_uses_exact_target_source_and_kind_for_noop_detection() {
    let ini = "
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=100
[Entity:Caster]
Abilities=Set,Change,Remove
[Entity:Target]
[Ability:Set]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(10)
CastSteps=Select
Effects=Eff_SetModifier(Target,Self,WeaponDamage,2)
[Ability:Change]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(10)
CastSteps=Select
Effects=Eff_SetModifier(Target,Self,WeaponDamage,3)
[Ability:Remove]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(10)
Cooldown=10
CastSteps=Select
Effects=Eff_RemoveModifier(Target,Self,WeaponDamage)
[CastStep:Select]
Input=Entity
";
    let c = compile_ini("modifier-cost.ini", ini).unwrap();
    let caster_type = c.symbols.template("Caster").unwrap();
    let target_type = c.symbols.template("Target").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let set = c.symbols.ability("Set").unwrap();
    let change = c.symbols.ability("Change").unwrap();
    let remove = c.symbols.ability("Remove").unwrap();
    let map = Arc::new(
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
    let position = |x: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template: caster_type,
            house: HouseId(0),
            position: position(0),
        },
        Command::Spawn {
            template: caster_type,
            house: HouseId(0),
            position: position(1),
        },
        Command::Spawn {
            template: target_type,
            house: HouseId(0),
            position: position(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    fn cast(sim: &mut Sim, caster: EntityId, target: EntityId, ability: engine_schema::AbilityId) {
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: caster.into(),
            ability,
        }])
        .unwrap();
        let id = sim
            .cast_sessions(caster)
            .into_iter()
            .next()
            .expect("requested cast")
            .id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: caster.into(),
            cast: id,
            target: AbilityTarget::Entity(target),
        }])
        .unwrap();
        if sim.cast_sessions(caster).into_iter().next().is_some() {
            sim.step(&[Command::CancelOperation {
                house: HouseId(0),
                operation: OperationId::Cast {
                    caster: caster.into(),
                    cast: id,
                },
            }])
            .unwrap();
        }
    }
    for (caster, ability, expected) in [
        (ids[0], remove, 100),
        (ids[1], set, 90),
        (ids[0], remove, 90),
        (ids[0], set, 80),
        (ids[0], set, 80),
        (ids[0], change, 70),
        (ids[0], remove, 60),
    ] {
        cast(&mut sim, caster, ids[2], ability);
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), money),
            Some(expected)
        );
        if ability == remove && expected >= 90 {
            assert_eq!(sim.ability_cooldown_until(caster, remove), None);
        }
    }
    assert!(sim.ability_cooldown_until(ids[0], remove).is_some());
}
