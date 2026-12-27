// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, PresentationEvent, Sim};

const RULES: &str = "[Tag:Target]\n\
[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=0.5\n\
[Entity:Shooter]\nVitality.MaxHP=100\nAbilities=Fire\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=Target\n\
[Entity:Shot]\nLocomotor=Shell\nEvents=Impact,ProjectileTimeout\n\
[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Target,1),Eff_DestroyEntity(Self)\n\
[Event:ProjectileTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
[SearchArea:Acquisition]\nRadius=8\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n\
[Ability:Fire]\nSearchArea=Acquisition\nTargetFilter=Enemy\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(Shot)\n";

fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    }
}

fn setup(rules: &str) -> (Sim, TemplateId, TemplateId, TemplateId) {
    let compiled = compile_ini("presentation.ini", rules).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..5)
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
    let houses = [0, 1]
        .map(|alliance| HouseSetup { side: 0, alliance })
        .to_vec();
    (
        Sim::try_new_on_map(compiled.rules, houses, map).unwrap(),
        shooter,
        victim,
        shot,
    )
}

fn spawn(template: TemplateId, house: u32, x: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: position(x),
    }
}

#[test]
fn observed_and_unobserved_worlds_match_with_launch_and_arrival() {
    let (mut observed, shooter, victim, shot) = setup(RULES);
    let (mut plain, _, _, _) = setup(RULES);
    observed.set_presentation_enabled(true);
    let commands = [spawn(shooter, 0, 0), spawn(victim, 1, 2)];
    observed.step(&commands).unwrap();
    plain.step(&commands).unwrap();
    assert_eq!(observed.state_hash(), plain.state_hash());
    assert!(plain.presentation_events().is_empty());
    let source = observed
        .entities()
        .find(|&id| observed.template(id) == Some(shooter))
        .unwrap();
    let target = observed
        .entities()
        .find(|&id| observed.template(id) == Some(victim))
        .unwrap();
    let (projectile, launch_source, launch_target, aim) = match observed.presentation_events() {
        [
            PresentationEvent::ProjectileLaunched {
                projectile,
                template,
                source,
                target,
                aim,
                ..
            },
            PresentationEvent::WeaponFired {
                source: fired,
                source_template,
                target: Some(fired_target),
                ..
            },
        ] => {
            assert_eq!(*template, shot);
            assert_eq!(*source_template, shooter);
            assert_eq!(*source, *fired);
            assert_eq!(*target, Some(*fired_target));
            (*projectile, *source, *target, *aim)
        }
        other => panic!("expected committed launch and weapon fire: {other:?}"),
    };
    assert_eq!(
        (launch_source, launch_target, aim),
        (source, Some(target), position(2))
    );
    let mut arrived_at = None;
    for _ in 0..5 {
        observed.step(&[]).unwrap();
        plain.step(&[]).unwrap();
        assert_eq!(observed.state_hash(), plain.state_hash());
        if let Some(PresentationEvent::ProjectileArrived {
            contact_land,
            projectile: id,
            template,
            pose,
            target: bound,
        }) = observed
            .presentation_events()
            .iter()
            .find(|event| matches!(event, PresentationEvent::ProjectileArrived { .. }))
        {
            assert_eq!(
                (*id, *template, pose.position, *bound),
                (projectile, shot, position(2), Some(target))
            );
            assert_eq!(*contact_land, Some(0));
            arrived_at = Some(observed.frame());
        }
    }
    assert_eq!(arrived_at, Some(5));
    assert_eq!(observed.presentation_dropped(), 0);
    assert!(!observed.is_alive(projectile));
}

#[test]
fn weapon_fire_captures_source_even_if_dispatch_kills_it() {
    let rules = RULES.replace("Eff_SpawnEntity(Shot)", "Eff_DestroyEntity(Self)");
    let (mut sim, shooter, victim, _) = setup(&rules);
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(shooter, 0, 0), spawn(victim, 1, 2)])
        .unwrap();
    let Some(PresentationEvent::WeaponFired {
        source,
        source_pose,
        ..
    }) = sim
        .presentation_events()
        .iter()
        .find(|event| matches!(event, PresentationEvent::WeaponFired { .. }))
    else {
        panic!(
            "expected accepted weapon fire: {:?}",
            sim.presentation_events()
        );
    };
    assert!(!sim.is_alive(*source));
    assert_eq!(source_pose.position, position(0));
}

#[test]
fn selected_shooter_killed_by_an_earlier_shot_does_not_fire() {
    let rules = RULES
        .replace(
            "Vitality.MaxHP=100\nAbilities=Fire",
            "Vitality.MaxHP=100\nAbilities=Fire\nTags=Target",
        )
        .replace("Eff_SpawnEntity(Shot)", "Eff_DestroyEntity(Target)");
    let (mut sim, shooter, _, _) = setup(&rules);
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(shooter, 0, 0), spawn(shooter, 1, 2)])
        .unwrap();
    assert_eq!(
        sim.presentation_events()
            .iter()
            .filter(|event| matches!(event, PresentationEvent::WeaponFired { .. }))
            .count(),
        1
    );
    assert_eq!(
        sim.presentation_events()
            .iter()
            .filter(|event| matches!(event, PresentationEvent::EntityDestroyed { .. }))
            .count(),
        1
    );
    assert_eq!(sim.entities().count(), 1);
}

#[test]
fn projectile_destroyed_by_spawn_event_has_no_arrival_observation() {
    let rules = RULES
        .replace("SpeedPerTick=0.78125", "SpeedPerTick=1.5625")
        .replace("Events=Impact", "Events=Impact,Born")
        + "[Event:Born]\nEvent=OnSpawn\nEffect=Eff_DestroyEntity(Self)\n";
    let (mut sim, shooter, victim, _) = setup(&rules);
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(shooter, 0, 0), spawn(victim, 1, 1)])
        .unwrap();
    sim.step(&[]).unwrap();
    assert!(
        !sim.presentation_events()
            .iter()
            .any(|event| matches!(event, PresentationEvent::ProjectileArrived { .. }))
    );
}

#[test]
fn failed_frame_clears_the_previous_completed_outbox() {
    let (mut sim, shooter, victim, _) = setup(RULES);
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(shooter, 0, 0), spawn(victim, 1, 2)])
        .unwrap();
    assert!(!sim.presentation_events().is_empty());
    let invalid = engine_sim::EntityId::from_wire(19_999).unwrap();
    assert!(sim.step(&[Command::Despawn { entity: invalid }]).is_err());
    assert!(sim.presentation_events().is_empty());
    assert_eq!(sim.presentation_dropped(), 0);
}
