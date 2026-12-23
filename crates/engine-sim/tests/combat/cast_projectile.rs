// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

#[test]
fn entity_targeted_skill_launches_with_caster_firepower() {
    let ini = "\
[Entity:Caster]
Abilities=Fire
Statuses=Powered
[Status:Powered]
Modifiers=WeaponDamage(2)
[Entity:Target]
Vitality.MaxHP=30
[Ability:Fire]
TriggerMode=Active
CastSteps=Aim
[CastStep:Aim]
Input=Entity
Effects=Eff_SpawnEntity(Bolt)
[Entity:Bolt]
Locomotor=Arc
Events=Impact,Timeout
[Locomotor:Arc]
Mode=Ballistic
Arc.Frames=3
Arc.Height=1
[Event:Impact]
Event=OnReachTarget
Effect=Eff_DealDamage(Target,5),Eff_DestroyEntity(Self)
[Event:Timeout]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)";
    let compiled = compile_ini("ability-projectile.ini", ini).unwrap();
    let caster_type = compiled.symbols.template("Caster").unwrap();
    let target_type = compiled.symbols.template("Target").unwrap();
    let bolt = compiled.symbols.template("Bolt").unwrap();
    let ability = compiled.symbols.ability("Fire").unwrap();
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
    let house = HouseId(0);
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let spawn = |template, x: i32| Command::Spawn {
        template,
        house,
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    sim.step(&[spawn(caster_type, 1), spawn(target_type, 4)])
        .unwrap();
    let units: Vec<_> = sim.entities().collect();
    let (caster, target) = (units[0], units[1]);
    sim.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    assert!(sim.entities().any(|id| sim.template(id) == Some(bolt)));
    assert_eq!(sim.health(target), Some((30, 30)));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(target), Some((20, 30)));
    assert!(sim.entities().all(|id| sim.template(id) != Some(bolt)));
}
