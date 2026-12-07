// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{HouseId, MAX_DERIVED_EVENTS, ScopeTarget};
use pr3_support::{setup, spawn};

#[test]
fn charged_weapon_budget_rejection_rolls_back_effect_and_escrow() {
    let counters: String = (0..MAX_DERIVED_EVENTS)
        .map(|i| format!("[Counter:C{i}]\nScope=Global\nMin=0\nMax=1\nInitial=0\n"))
        .collect();
    let effects = (0..MAX_DERIVED_EVENTS)
        .map(|i| format!("Eff_AddCounter(Global,C{i},1)"))
        .collect::<Vec<_>>()
        .join(",");
    let ini = format!(
        "[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\n\
[Ability:Shot]\nTriggerMode=Auto\nChargeTime=2\nCooldown=30\nCostMode=Prepay\nCost=Wallet(30)\nEffects=Eff_DealDamage(Target,10),{effects}\n{counters}"
    );
    let (mut sim, symbols) = setup(&ini);
    let shooter = symbols.template("Shooter").unwrap();
    let target = symbols.template("Target").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    let first = symbols.counter("C0").unwrap();
    sim.step(&[spawn(shooter, 0, 1, 1), spawn(target, 1, 3, 1)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(70)
    );
    let mut rejected = false;
    for _ in 0..8 {
        sim.step(&[]).unwrap();
        if !sim.diagnostics().is_empty()
            || !sim.ability_diagnostics().is_empty()
            || !sim.weapon_diagnostics().is_empty()
        {
            rejected = true;
            break;
        }
    }
    assert!(rejected, "budget refusal is diagnosed");
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(100)
    );
    assert_eq!(sim.counter(ScopeTarget::Global, first), Some(0));
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
}
