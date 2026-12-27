// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};

const INI: &str = r#"
[Counter:Kills]
Scope=House
Min=0
Max=10
Initial=0
[Tag:FieldService]
[Tag:IvanBomb]
[Entity:Engineer]
Tags=FieldService
Abilities=DefuseBomb
[Entity:Victim]
Vitality.MaxHP=100
Events=PlantBomb
[Event:PlantBomb]
Event=OnSpawn
Effect=Eff_ApplyStatus(Self,IvanBomb),Eff_SetTag(Self,IvanBomb,true)
[Filter:IvanBombedTargets]
AllowRelation=Ally
RequireTags=IvanBomb
Condition=Cond_SameOwner(Self,Target)
[Ability:DefuseBomb]
TriggerMode=Active
StartCondition=Cond_HasTag(Self,FieldService)
CastSteps=DefuseBombStep
[CastStep:DefuseBombStep]
Input=Entity
Context=yes
Approach=Adjacent
TargetFilter=IvanBombedTargets
Effects=Eff_RemoveStatus(Target,IvanBomb),Eff_SetTag(Target,IvanBomb,false)
[Status:IvanBomb]
Period=20
Pulse=IvanBombPulse
[Event:IvanBombPulse]
Event=OnCustomSignal(IvanBombPulse)
Effect=Eff_DealDamage(Self,100),Eff_RemoveStatus(Self,IvanBomb),Eff_SetTag(Self,IvanBomb,false)
"#;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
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

fn pos(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    }
}

fn run(
    defuse: bool,
) -> (
    Sim,
    engine_schema::Symbols,
    engine_sim::EntityId,
    engine_sim::EntityId,
) {
    let compiled = compile_ini("ivan-defuse.ini", INI).unwrap();
    let s = compiled.symbols;
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: s.template("Engineer").unwrap(),
            house: HouseId(0),
            position: pos(2, 2),
        },
        Command::Spawn {
            template: s.template("Victim").unwrap(),
            house: HouseId(0),
            position: pos(3, 2),
        },
    ])
    .unwrap();
    let engineer = sim
        .entities()
        .find(|&id| sim.template(id) == s.template("Engineer"))
        .unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.template(id) == s.template("Victim"))
        .unwrap();
    if defuse {
        let _ = sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: engineer.into(),
            ability: s.ability("DefuseBomb").unwrap(),
        }]);
        if let Some(cast) = sim.cast_sessions(engineer).first().map(|v| v.id) {
            let _ = sim.step(&[Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house: HouseId(0),
                caster: engineer.into(),
                cast,
                target: AbilityTarget::Entity(victim),
            }]);
        }
    }
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    (sim, s, engineer, victim)
}

#[test]
fn engineer_defuses_own_ivan_bomb_before_deadline() {
    let (sim, s, _engineer, victim) = run(true);
    assert!(sim.is_alive(victim));
    assert!(!sim.has_tag(ScopeTarget::Entity(victim), s.tag("IvanBomb").unwrap()));
    assert_eq!(sim.health(victim).unwrap().0, 100);
}

#[test]
fn undefused_ivan_bomb_still_detonates_once() {
    let (sim, s, _engineer, victim) = run(false);
    assert!(!sim.is_alive(victim));
    assert!(!sim.has_tag(ScopeTarget::Entity(victim), s.tag("IvanBomb").unwrap()));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), s.counter("Kills").unwrap()),
        Some(0)
    );
}
