// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, PresentationEvent, ScopeTarget, Sim};
use std::sync::Arc;

fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    }
}
fn world(rules: engine_schema::Rules) -> Sim {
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
    Sim::try_new_on_map(
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap()
}

#[test]
fn lethal_committed_hit_carries_its_warhead_without_changing_hash() {
    let ini = "[Counter:Pulse]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n\
        [Warhead:Round]\n[Entity:Subject]\nVitality.MaxHP=10\nEvents=Hurt\n\
        [Event:Hurt]\nEvent=OnCounterChanged(Pulse)\nEffect=Eff_DealDamage(Self,10,Warhead=Round)\n";
    let c = compile_ini("lethal-warhead.ini", ini).unwrap();
    let template = c.symbols.template("Subject").unwrap();
    let pulse = c.symbols.counter("Pulse").unwrap();
    let warhead = c
        .symbols
        .iter()
        .find(|s| s.kind == engine_schema::RuleKind::Warhead && s.name == "Round")
        .unwrap()
        .id;
    let mut observed = world(c.rules.clone());
    let mut plain = world(c.rules);
    observed.set_presentation_enabled(true);
    let spawn = [Command::Spawn {
        template,
        house: HouseId(0),
        position: position(0),
    }];
    observed.step(&spawn).unwrap();
    plain.step(&spawn).unwrap();
    let entity = observed.entities().next().unwrap();
    let hit = [Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter: pulse,
        delta: 1,
    }];
    observed.step(&hit).unwrap();
    plain.step(&hit).unwrap();
    assert_eq!(observed.state_hash(), plain.state_hash());
    assert!(observed.presentation_events().iter().any(|event| matches!(event,
        PresentationEvent::EntityDestroyed { entity: target, warhead: Some(id), .. } if *target == entity && id.0 == warhead)));
}

#[test]
fn lethal_damage_and_death_hook_emit_once_at_their_actual_commits() {
    let ini = "[Counter:Pulse]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n\
        [Warhead:Round]\n[Entity:Subject]\nVitality.MaxHP=10\nEvents=Hurt,Death\n\
        [Event:Hurt]\nEvent=OnCounterChanged(Pulse)\nEffect=Eff_DealDamage(Self,10,Warhead=Round)\n\
        [Event:Death]\nEvent=OnDeath\nEffect=Eff_DestroyEntity(Self)\n";
    let c = compile_ini("presentation-death.ini", ini).unwrap();
    let template = c.symbols.template("Subject").unwrap();
    let pulse = c.symbols.counter("Pulse").unwrap();
    let mut observed = world(c.rules.clone());
    let mut plain = world(c.rules);
    observed.set_presentation_enabled(true);
    let spawn = [Command::Spawn {
        template,
        house: HouseId(0),
        position: position(0),
    }];
    observed.step(&spawn).unwrap();
    plain.step(&spawn).unwrap();
    let entity = observed.entities().next().unwrap();
    let hit = [Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter: pulse,
        delta: 1,
    }];
    observed.step(&hit).unwrap();
    plain.step(&hit).unwrap();
    assert_eq!(observed.state_hash(), plain.state_hash());
    assert!(matches!(observed.presentation_events(), [
        PresentationEvent::DamageApplied { environmental: false, alert_owner: None, entity: damaged, template: dt, pose: Some(_), warhead: Some(hit), previous: 10, current: 0, maximum: 10 },
        PresentationEvent::EntityDestroyed { entity: removed, template: rt, pose: Some(_), warhead: Some(warhead), .. },
    ] if *damaged == entity && *removed == entity && *dt == template && *rt == template && hit == warhead && warhead.0 == 0));
    assert!(!observed.is_alive(entity));
    assert!(plain.presentation_events().is_empty());
}

#[test]
fn produced_cue_precedes_spawn_effect_destruction_and_is_not_replayed() {
    let ini = "[Entity:Factory]\nAbilities=Build\n[Entity:Child]\nEvents=Born\n\
        [Event:Born]\nEvent=OnSpawn\nEffect=Eff_DestroyEntity(Self)\n\
        [QueueManager:Q]\nExitOffsets=Offset(1,0)\n\
        [Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=1\nProduceEntity=Child\n";
    let c = compile_ini("presentation-produced.ini", ini).unwrap();
    let factory_type = c.symbols.template("Factory").unwrap();
    let child_type = c.symbols.template("Child").unwrap();
    let ability = c.symbols.ability("Build").unwrap();
    let mut observed = world(c.rules.clone());
    let mut plain = world(c.rules);
    observed.set_presentation_enabled(true);
    let spawn = [Command::Spawn {
        template: factory_type,
        house: HouseId(0),
        position: position(0),
    }];
    observed.step(&spawn).unwrap();
    plain.step(&spawn).unwrap();
    let factory = observed.entities().next().unwrap();
    let request = [Command::RequestAbility {
        house: HouseId(0),
        caster: factory.into(),
        ability,
    }];
    observed.step(&request).unwrap();
    plain.step(&request).unwrap();
    observed.step(&[]).unwrap();
    plain.step(&[]).unwrap();
    assert_eq!(observed.state_hash(), plain.state_hash());
    assert!(matches!(observed.presentation_events(), [
        PresentationEvent::UnitProduced { entity, template, factory: source, pose },
        PresentationEvent::EntityDestroyed { entity: removed, template: removed_type, pose: Some(_), warhead: None, .. },
    ] if entity == removed && *template == child_type && removed_type == template && *source == factory && pose.position == position(1)));
    observed.step(&[]).unwrap();
    plain.step(&[]).unwrap();
    assert_eq!(observed.state_hash(), plain.state_hash());
    assert!(observed.presentation_events().is_empty());
}

#[test]
fn absorbed_damage_transform_and_controlled_despawn_do_not_report_destruction() {
    let ini = "[Counter:Pulse]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n\
        [Armor:Immune]\n[Warhead:Round]\nVerses=Immune(0%)\n\
        [Entity:Subject]\nVitality.MaxHP=10\nVitality.Armor=Immune\nEvents=Hurt,Morph\n\
        [Entity:Replacement]\nVitality.MaxHP=8\n\
        [Event:Hurt]\nEvent=OnCounterChanged(Pulse)\nCondition=Cond_ValueLT(Counter(Self,Pulse),2)\nEffect=Eff_DealDamage(Self,10,Warhead=Round)\n\
        [Event:Morph]\nEvent=OnCounterChanged(Pulse)\nCondition=Cond_ValueGTE(Counter(Self,Pulse),2)\nEffect=Eff_TransformEntity(Self,Replacement)\n";
    let c = compile_ini("presentation-removal.ini", ini).unwrap();
    let subject = c.symbols.template("Subject").unwrap();
    let replacement = c.symbols.template("Replacement").unwrap();
    let pulse = c.symbols.counter("Pulse").unwrap();
    let mut sim = world(c.rules);
    sim.set_presentation_enabled(true);
    sim.step(&[Command::Spawn {
        template: subject,
        house: HouseId(0),
        position: position(0),
    }])
    .unwrap();
    let old = sim.entities().next().unwrap();
    let increment = Command::AddCounter {
        target: ScopeTarget::Entity(old),
        counter: pulse,
        delta: 1,
    };
    sim.step(std::slice::from_ref(&increment)).unwrap();
    assert_eq!(sim.health(old), Some((10, 10)));
    assert!(sim.presentation_events().is_empty());
    sim.step(&[increment]).unwrap();
    let new = sim.entities().next().unwrap();
    assert_ne!(old, new);
    assert_eq!(sim.template(new), Some(replacement));
    assert!(matches!(sim.presentation_events(), [
        PresentationEvent::EntityTransformed { old_entity, old_template, old_pose, new_entity, new_template, new_pose }
    ] if *old_entity == old && *old_template == subject && old_pose.position == position(0)
        && *new_entity == new && *new_template == replacement && new_pose.position == position(0)));
    sim.step(&[Command::Despawn { entity: new }]).unwrap();
    assert!(sim.presentation_events().is_empty());
}

#[test]
fn active_self_removal_has_commit_provenance_without_hash_changes() {
    let c=compile_ini("retire.ini","[Entity:Subject]\nAbilities=Retire\n[Ability:Retire]\nTriggerMode=Active\nEffects=Eff_DestroyEntity(Self)\n").unwrap();
    let template = c.symbols.template("Subject").unwrap();
    let ability = c.symbols.ability("Retire").unwrap();
    let mut observed = world(c.rules.clone());
    let mut plain = world(c.rules);
    observed.set_presentation_enabled(true);
    let spawn = [Command::Spawn {
        template,
        house: HouseId(0),
        position: position(0),
    }];
    observed.step(&spawn).unwrap();
    plain.step(&spawn).unwrap();
    let caster = observed.entities().next().unwrap();
    let cmd = [Command::RequestAbility {
        caster: caster.into(),
        house: HouseId(0),
        ability,
    }];
    observed.step(&cmd).unwrap();
    plain.step(&cmd).unwrap();
    assert_eq!(observed.state_hash(), plain.state_hash());
    assert!(
        matches!(observed.presentation_events(),[PresentationEvent::EntityDestroyed{ability:Some(id),entity,..}] if *id==ability && *entity==caster)
    );
}
