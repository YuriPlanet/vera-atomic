// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! An operation's wind-up is sampled once, independently of start permission.
use super::*;

const INI: &str = "[Counter:Ready]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Shots]
Scope=Entity
Min=0
Max=10
Initial=0
[Counter:Coins]
Scope=House
Min=0
Max=20
Initial=20
[Condition:NeedsCharge]
Op=Cond_ValueLT(Counter(Self,Ready),1)
[Entity:Unit]
Counters=Ready,Shots
Abilities=Fire
[Entity:Target]
Vitality.MaxHP=100
[SearchArea:Range]
Radius=5
[Ability:Fire]
TriggerMode=Active,Auto
SearchArea=Range
ChargeCondition=NeedsCharge
ChargeTime=3
CostMode=Prepay
Cost=Coins(2)
Cooldown=12
Effects=Eff_AddCounter(Self,Shots,1)
";

#[test]
fn charge_condition_preserves_a_single_weapon_clock_and_payer() {
    for (manual, skip) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut sim, s) = setup_sample(INI);
        sim.step(&[spawn_at(&s, "Unit", 0, 0)]).unwrap();
        let unit = sim.entities().next().unwrap();
        let ability = s.ability("Fire").unwrap();
        let scope = ScopeTarget::Entity(unit);
        let ready = |delta| Command::AddCounter {
            target: scope,
            counter: s.counter("Ready").unwrap(),
            delta,
        };
        let shots = |sim: &Sim| sim.counter(scope, s.counter("Shots").unwrap()).unwrap();
        if skip {
            sim.step(&[ready(1)]).unwrap();
        }
        let cmd = if manual {
            Command::RequestAbility {
                house: HouseId(0),
                caster: unit.into(),
                ability,
            }
        } else {
            spawn_at(&s, "Target", 1, 3)
        };
        sim.step(&[cmd]).unwrap();
        if !skip {
            assert_eq!(shots(&sim), 0);
            assert!(sim.charge_elapsed(unit, ability).is_some());
            assert_eq!(sim.ability_cooldown_until(unit, ability), None);
            sim.step(&[ready(1)]).unwrap();
            sim.step(&[]).unwrap();
            assert_eq!(
                shots(&sim),
                0,
                "changing the gate cannot shorten a running clock"
            );
            sim.step(&[]).unwrap();
        }
        assert_eq!(shots(&sim), 1, "manual={manual} skip={skip}");
        assert!(sim.charge_elapsed(unit, ability).is_none());
        assert!(sim.ability_cooldown_until(unit, ability).is_some());
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), s.counter("Coins").unwrap()),
            Some(18)
        );
    }
}

#[test]
fn charge_condition_requires_a_valid_direct_clock_and_acyclic_reference() {
    assert!(compile_ini("charge.ini", INI).is_ok());
    for bad in [
        INI.replace("ChargeTime=3", "ChargeTime=0"),
        INI.replace("ChargeTime=3", ""),
        INI.replace("ChargeCondition=NeedsCharge", "ChargeCondition=Missing"),
        INI.replace("Op=Cond_ValueLT(Counter(Self,Ready),1)", "Op=NeedsCharge"),
        INI.replace("ChargeTime=3", "ChargeTime=3\nQueueManager=Lane")
            + "\n[QueueManager:Lane]\nCapacity=1\n",
    ] {
        assert!(compile_ini("invalid.ini", &bad).is_err(), "accepted {bad}");
    }
}
