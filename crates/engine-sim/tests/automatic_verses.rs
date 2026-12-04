// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, PresentationEvent, Sim,
};
use std::sync::Arc;

const RULES: &str = "\
[Armor:Base]\n[Armor:Immune]\nParent=Base\n[Armor:Effective]\nParent=Base\n\
[Warhead:Round]\nVerses=Base(0%),Effective(100%)\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n\
[Entity:ImmuneUnit]\nVitality.MaxHP=100\nVitality.Armor=Immune\n\
[Entity:EffectiveUnit]\nVitality.MaxHP=100\nVitality.Armor=Effective\n\
[SearchArea:Range]\nRadius=8\n\
[WeaponSlot:Gun]\nSearchArea=Range\nAbility=Shot\n\
[Ability:Shot]\nTriggerMode=Auto\nCooldown=1\nEffects=Eff_DealDamage(Target,20,Warhead=Round)\n";

fn setup(input: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("automatic-verses.ini", input).unwrap();
    let cells = (0..12)
        .map(|x| {
            (
                CellCoord { x, y: 0 },
                TerrainCell {
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            )
        })
        .collect();
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        houses,
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    (sim, compiled.symbols)
}

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn fired_at(sim: &Sim, target: EntityId) -> bool {
    sim.presentation_events().iter().any(|event| matches!(event, PresentationEvent::WeaponFired { target: Some(id), .. } if *id == target))
}

#[test]
fn automatic_skips_inherited_immunity_but_force_attack_still_fires() {
    let (mut sim, symbols) = setup(RULES);
    sim.step(&[
        spawn(&symbols, "Shooter", 0, 0),
        spawn(&symbols, "ImmuneUnit", 1, 1),
        spawn(&symbols, "EffectiveUnit", 1, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(sim.health(ids[2]), Some((80, 100)));
    assert!(fired_at(&sim, ids[2]));
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    assert!(fired_at(&sim, ids[1]));
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
}

#[test]
fn explicit_warhead_is_resolved_independently_of_the_damage_expression() {
    let ini = RULES.replace(
        "Eff_DealDamage(Target,20,Warhead=Round)",
        "Eff_DealDamage(Target,ShotPower,Warhead=Round)",
    ) + "[ValueExpr:ShotPower]\nExpr=20\n";
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[
        spawn(&symbols, "Shooter", 0, 0),
        spawn(&symbols, "ImmuneUnit", 1, 1),
        spawn(&symbols, "EffectiveUnit", 1, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert!(fired_at(&sim, ids[2]));
    assert_eq!(sim.health(ids[2]), Some((80, 100)));
}

#[test]
fn explicit_projectile_impact_warhead_uses_the_same_inheritance() {
    let ini = RULES.replace(
        "Eff_DealDamage(Target,20,Warhead=Round)",
        "Eff_SpawnEntity(Bolt)",
    ) + "[Entity:Bolt]\nLocomotor=Flight\nEvents=Impact,ProjectileTimeout\n[Locomotor:Flight]\nMode=Ballistic\nSpeed=1\n[Event:Impact]\nEvent=OnReachTarget\nEffect=Hit,Eff_DestroyEntity(Self)\n[Event:ProjectileTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n[Effect:Hit]\nOp=Eff_DealDamage(Target,20,Warhead=Round)\n";
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[
        spawn(&symbols, "Shooter", 0, 0),
        spawn(&symbols, "ImmuneUnit", 1, 1),
        spawn(&symbols, "EffectiveUnit", 1, 3),
    ])
    .unwrap();
    let immune = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("ImmuneUnit"))
        .unwrap();
    let effective = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("EffectiveUnit"))
        .unwrap();
    assert!(!fired_at(&sim, immune));
    assert!(fired_at(&sim, effective));
}

#[test]
fn missing_warhead_uses_damage_pipeline_default() {
    let ini = RULES.replace(
        "Eff_DealDamage(Target,20,Warhead=Round)",
        "Eff_DealDamage(Target,20)",
    );
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[
        spawn(&symbols, "Shooter", 0, 0),
        spawn(&symbols, "ImmuneUnit", 1, 1),
    ])
    .unwrap();
    let target = sim.entities().nth(1).unwrap();
    assert!(fired_at(&sim, target));
    assert_eq!(sim.health(target), Some((80, 100)));
}

#[test]
fn unspecified_armor_entry_falls_back_to_full_damage() {
    let ini =
        RULES.replace("Vitality.Armor=Effective", "Vitality.Armor=Unlisted") + "[Armor:Unlisted]\n";
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[
        spawn(&symbols, "Shooter", 0, 0),
        spawn(&symbols, "ImmuneUnit", 1, 1),
        spawn(&symbols, "EffectiveUnit", 1, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(sim.health(ids[2]), Some((80, 100)));
    assert!(fired_at(&sim, ids[2]));
}

#[test]
fn immune_trigger_target_still_allows_an_effectful_earlier_cast_stage() {
    let ini = RULES
        .replace("[Entity:Shooter]\nWeapons.Slots=Gun", "[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired")
        .replace(
            "Cooldown=1\nEffects=Eff_DealDamage(Target,20,Warhead=Round)",
            "ChargeTime=1\nCooldown=100\nCastSteps=Mark\nEffects=Eff_DealDamage(Target,20,Warhead=Round)\n\
[CastStep:Mark]\nInput=Entity\nEffects=Eff_SetTag(Target,Marked,true)",
        )
        + "\n[Tag:Marked]\n[Counter:FireCount]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,FireCount,1)\n";
    let (mut sim, symbols) = setup(&ini);
    let marked = symbols.tag("Marked").unwrap();
    let fired = symbols.counter("FireCount").unwrap();
    sim.step(&[
        spawn(&symbols, "Shooter", 0, 0),
        spawn(&symbols, "ImmuneUnit", 1, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..8 {
        if sim.counter(engine_sim::ScopeTarget::House(HouseId(0)), fired) == Some(1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(sim.has_tag(engine_sim::ScopeTarget::Entity(ids[1]), marked));
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(
        sim.counter(engine_sim::ScopeTarget::House(HouseId(0)), fired),
        Some(1)
    );
}

#[test]
fn immune_trigger_target_does_not_hide_a_search_stage_that_retargets_damage() {
    let ini = RULES
        .replace("[Entity:Shooter]\nWeapons.Slots=Gun", "[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired")
        .replace("[Entity:ImmuneUnit]\nVitality", "[Entity:ImmuneUnit]\nTags=ImmuneTag\nVitality")
        .replace("[Entity:EffectiveUnit]\nVitality", "[Entity:EffectiveUnit]\nTags=Allowed\nVitality")
        .replace("SearchArea=Range\nAbility=Shot", "SearchArea=Range\nAbility=Shot\nTargetFilter=OnlyImmune")
        .replace(
            "Cooldown=1\nEffects=Eff_DealDamage(Target,20,Warhead=Round)",
            "ChargeTime=1\nCooldown=100\nCastSteps=Pick\nEffects=Eff_DealDamage(Target,20,Warhead=Round)\n\
[CastStep:Pick]\nInput=Entity\nAutoSearchArea=Other",
        )
        + "\n[Tag:ImmuneTag]\n[Tag:Allowed]\n[Filter:OnlyImmune]\nRequireTags=ImmuneTag\n\
[SearchArea:Other]\nRadius=8\nIndexTag=Allowed\n\
[Counter:FireCount]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,FireCount,1)\n";
    let (mut sim, symbols) = setup(&ini);
    let fired = symbols.counter("FireCount").unwrap();
    sim.step(&[
        spawn(&symbols, "Shooter", 0, 0),
        spawn(&symbols, "ImmuneUnit", 1, 1),
        spawn(&symbols, "EffectiveUnit", 1, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..8 {
        if sim.counter(engine_sim::ScopeTarget::House(HouseId(0)), fired) == Some(1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(sim.health(ids[2]), Some((80, 100)));
    assert_eq!(
        sim.counter(engine_sim::ScopeTarget::House(HouseId(0)), fired),
        Some(1)
    );
}

#[test]
fn immune_trigger_target_does_not_hide_product_only_or_composite_birth() {
    for composite in [false, true] {
        let effects = if composite {
            "Effects=Eff_DealDamage(Target,20,Warhead=Round)\n"
        } else {
            ""
        };
        let ability =
            format!("ChargeTime=1\nCooldown=100\nQueueManager=Q\nProduceEntity=Child\n{effects}");
        let ini = RULES
            .replace(
                "[Entity:Shooter]\nWeapons.Slots=Gun",
                "[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Fired",
            )
            .replace(
                "Cooldown=1\nEffects=Eff_DealDamage(Target,20,Warhead=Round)\n",
                &ability,
            )
            + "\n[Entity:Child]\n[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Counter:FireCount]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,FireCount,1)\n";
        let (mut sim, symbols) = setup(&ini);
        let child = symbols.template("Child").unwrap();
        let fired = symbols.counter("FireCount").unwrap();
        sim.step(&[
            spawn(&symbols, "Shooter", 0, 0),
            spawn(&symbols, "ImmuneUnit", 1, 3),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        for _ in 0..8 {
            if sim.counter(engine_sim::ScopeTarget::House(HouseId(0)), fired) == Some(1) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        let born = sim
            .entities()
            .find(|&id| sim.template(id) == Some(child))
            .expect("immune trigger still yields a product");
        assert_eq!(
            sim.position(born).unwrap().cell_floor(),
            CellCoord { x: 1, y: 0 }
        );
        assert_eq!(sim.health(ids[1]), Some((100, 100)));
        assert_eq!(
            sim.counter(engine_sim::ScopeTarget::House(HouseId(0)), fired),
            Some(1)
        );
    }
}
