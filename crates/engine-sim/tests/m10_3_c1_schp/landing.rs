// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn schp_ownership_change_during_descent_commits_for_current_owner() {
    let extra = r#"
[Entity:TestStealRound]
Locomotor=MissileLauncher_Flight
Events=TestStealReach
[Event:TestStealReach]
Event=OnReachTarget
Effect=Eff_TransferOwner(Target,OwnerHouse),Eff_DestroyEntity(Self)
[Filter:TestStealTargets]
AllowRelation=Enemy
[SearchArea:TestStealRange]
Layer=Air
Radius=5
TargetFilter=TestStealTargets
[Ability:TestSteal]
TriggerMode=Auto
SearchArea=TestStealRange
Cooldown=1
Effects=Eff_SpawnEntity(TestStealRound)
[Entity:TestStealer]
@Preset=YRGroundVehicle(Motion=Motion_Drive4Turn5)
Vitality.MaxHP=1000
Vision.Radius=8
Tags=Combat_Unit
Abilities=TestSteal
"#;
    let (mut sim, symbols) = scenario_with_layer(&[], extra);
    let schp_template = symbols.template("SCHP").unwrap();
    let ground_template = symbols.template("SCHP_FormDeployed").unwrap();
    let stealer_template = symbols.template("TestStealer").unwrap();
    let deploy = symbols.ability("SCHP_Deploy").unwrap();
    let at = CellCoord { x: 10, y: 10 };
    spawn(&mut sim, schp_template, 0, at);
    let schp = owned_entity(&sim, schp_template, 0).unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: schp.into(),
        ability: deploy,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.template(schp), Some(schp_template));
    spawn(&mut sim, stealer_template, 1, CellCoord { x: 14, y: 10 });
    let stealer = owned_entity(&sim, stealer_template, 1).unwrap();
    sim.step(&[Command::Attack {
        house: HouseId(1),
        entities: vec![stealer],
        target: schp,
    }])
    .unwrap();
    let mut changed = false;
    let mut changed_mid_descent = false;
    for _ in 0..60 {
        if sim.owner(schp) == Some(HouseId(1)) {
            changed = true;
            changed_mid_descent = sim.template(schp) == Some(schp_template);
            break;
        }
        sim.step(&[]).unwrap();
        if sim.owner(schp) == Some(HouseId(1)) {
            changed = true;
            changed_mid_descent = sim.template(schp) == Some(schp_template);
            break;
        }
    }
    assert!(
        changed,
        "test stealer should transfer descending SCHP: {:?}",
        sim.diagnostics()
    );
    assert!(changed_mid_descent, "transfer must happen before landing");
    assert_eq!(
        sim.template(schp),
        Some(schp_template),
        "ownership change must not skip/duplicate landing"
    );
    let mut landed = false;
    for _ in 0..240 {
        sim.step(&[]).unwrap();
        if sim.template(schp) == Some(ground_template) {
            landed = true;
            break;
        }
    }
    assert!(
        landed,
        "descent should continue under new owner: {:?}",
        sim.diagnostics()
    );
    assert_eq!(sim.owner(schp), Some(HouseId(1)));
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(ground_template))
            .count(),
        1
    );
}

#[test]
fn schp_blocked_landing_keeps_one_entity_and_retries_after_clear() {
    let (mut sim, symbols) = scenario();
    let schp_template = symbols.template("SCHP").unwrap();
    let ground_template = symbols.template("SCHP_FormDeployed").unwrap();
    let blocker_template = symbols.template("HTNK").unwrap();
    let at = CellCoord { x: 10, y: 10 };
    spawn(&mut sim, schp_template, 0, at);
    let schp = owned_entity(&sim, schp_template, 0).unwrap();
    spawn(&mut sim, blocker_template, 1, at);
    let blocker = owned_entity(&sim, blocker_template, 1).unwrap();
    let deploy = symbols.ability("SCHP_Deploy").unwrap();
    // Duplicate deploy requests must not reserve more than one destination.
    sim.step(&[
        Command::RequestAbility {
            house: HouseId(0),
            caster: schp.into(),
            ability: deploy,
        },
        Command::RequestAbility {
            house: HouseId(0),
            caster: schp.into(),
            ability: deploy,
        },
    ])
    .unwrap();
    for _ in 0..240 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.template(schp), Some(schp_template));
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(ground_template))
            .count(),
        0
    );
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(schp_template))
            .count(),
        1
    );

    sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: schp.into(),
        ability: deploy,
    }])
    .unwrap();
    let mut landed = false;
    for _ in 0..240 {
        sim.step(&[]).unwrap();
        if sim.template(schp) == Some(ground_template) {
            landed = true;
            break;
        }
    }
    assert!(
        landed,
        "cleared landing cell should accept one retry: {:?}",
        sim.diagnostics()
    );
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(ground_template))
            .count(),
        1
    );
    assert_eq!(sim.position(schp).unwrap().cell_floor(), at);
}
