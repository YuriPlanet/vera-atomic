// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn spawn(template: TemplateId, house: u32, x: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits(1_i64 << 31),
        },
    }
}

#[test]
fn unrelated_command_sequence_does_not_advance_an_earlier_roots_damage() {
    let input = "[Tag:Finished]\n[Tag:Observed]\n[Tag:OwnHit]\n[Tag:OwnObserved]\n\
[Entity:A]\nVitality.MaxHP=100\nEvents=AStart,AHit\n\
[Entity:B]\nVitality.MaxHP=100\nEvents=BStart,BHit\n\
[Event:AStart]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,10)\n\
[Event:AHit]\nEvent=OnPostTakeDamage\nCondition=Cond_HasTag(Global,Finished)\nEffect=Eff_SetTag(Global,Observed,true)\n\
[Event:BStart]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,10),Main\n\
[Event:BHit]\nEvent=OnPostTakeDamage\nEffect=Child\n\
[Event:Confirmed]\nGlobal=yes\nEvent=OnCustomSignal(Confirmed)\nEffect=Eff_SetTag(Global,OwnObserved,true)\n\
[Condition:HitReady]\nOp=Cond_HasTag(Global,OwnHit)\n\
[Effect:Child]\nSequence=MarkOwn\n[Effect:MarkOwn]\nOp=Eff_SetTag(Global,OwnHit,true)\n\
[Effect:Main]\nSequence=Finish,Check\n[Effect:Finish]\nOp=Eff_SetTag(Global,Finished,true)\n\
[Effect:Check]\nOp=Eff_SignalAfterIf(Global,Confirmed,1,HitReady)\n";
    for input in [
        input.to_owned(),
        input.replace("AHit", "Zulu").replace("BHit", "Alpha"),
    ] {
        let compiled = compile_ini("root-isolation.ini", &input).unwrap();
        let a = compiled.symbols.template("A").unwrap();
        let b = compiled.symbols.template("B").unwrap();
        let observed = compiled.symbols.tag("Observed").unwrap();
        let own = compiled.symbols.tag("OwnObserved").unwrap();
        let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
        sim.step(&[spawn(a, 0, 0), spawn(b, 0, 1)]).unwrap();
        let ids: Vec<_> = sim.entities().collect();
        assert_eq!(sim.health(ids[0]), Some((90, 100)));
        assert_eq!(sim.health(ids[1]), Some((90, 100)));
        assert!(sim.has_tag(ScopeTarget::Global, observed));
        sim.step(&[]).unwrap();
        assert!(sim.has_tag(ScopeTarget::Global, own));
        assert!(sim.diagnostics().is_empty());
    }
}

#[test]
fn ordinary_roots_keep_their_damage_fifo_at_the_normal_frame_phase() {
    let input = "[Tag:EarlierHit]\n[Tag:LaterHit]\n\
[Entity:A]\nVitality.MaxHP=100\nEvents=AStart,AHit\n\
[Entity:B]\nVitality.MaxHP=100\nEvents=BStart,BHit\n\
[Event:AStart]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,10)\n\
[Event:BStart]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,10)\n\
[Event:AHit]\nEvent=OnPostTakeDamage\nEffect=Eff_SetTag(Global,EarlierHit,true)\n\
[Event:BHit]\nEvent=OnPostTakeDamage\nCondition=Cond_HasTag(Global,EarlierHit)\nEffect=Eff_SetTag(Global,LaterHit,true)\n";
    let compiled = compile_ini("ordinary-root-fifo.ini", input).unwrap();
    let a = compiled.symbols.template("A").unwrap();
    let b = compiled.symbols.template("B").unwrap();
    let later = compiled.symbols.tag("LaterHit").unwrap();
    let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
    sim.step(&[spawn(a, 0, 0), spawn(b, 0, 1)]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Global, later));
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn middle_projectile_sequence_settles_before_later_root_without_advancing_earlier_hit() {
    let input = "[Tag:Target]\n[Tag:Ready]\n[Warhead:Acquire]\n\
[Locomotor:Flight]\nMode=Ballistic\nTrajectory=Arc\nHeight=1\nFlightTime=4\n\
[Entity:Victim]\nComponents=Transform,Vitality\nVitality.MaxHP=100\nTags=Target\n\
[Entity:LA]\nComponents=Transform,Vitality,Weapons\nVitality.MaxHP=100\nWeapons.Slots=WA\n\
[Entity:LB]\nComponents=Transform,Vitality,Weapons\nVitality.MaxHP=100\nWeapons.Slots=WB\n\
[Entity:LC]\nComponents=Transform,Vitality,Weapons\nVitality.MaxHP=100\nWeapons.Slots=WC\n\
[Entity:PA]\nComponents=Transform,EcaHost\nLocomotor=Flight\nEvents=ArrivalA,FlightTimeout\n\
[Entity:PB]\nComponents=Transform,EcaHost\nLocomotor=Flight\nEvents=ArrivalB,FlightTimeout\n\
[Entity:PC]\nComponents=Transform,EcaHost\nLocomotor=Flight\nEvents=ArrivalC,ArrivalCCleanup,FlightTimeout\n\
[SearchArea:WAAcquisition]\nRadius=8\n[WeaponSlot:WA]\nSearchArea=WAAcquisition\nAbility=FireA\nTargetFilter=Enemy\n\
[SearchArea:WBAcquisition]\nRadius=8\n[WeaponSlot:WB]\nSearchArea=WBAcquisition\nAbility=FireB\nTargetFilter=Enemy\n\
[SearchArea:WCAcquisition]\nRadius=8\n[WeaponSlot:WC]\nSearchArea=WCAcquisition\nAbility=FireC\nTargetFilter=Enemy\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n\
[Ability:FireA]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(PA)\n\
[Ability:FireB]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(PB)\n\
[Ability:FireC]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(PC)\n\
[Event:ArrivalA]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Target,10),Eff_DestroyEntity(Self)\n\
[Event:ArrivalB]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Target,10),Main\n\
[Event:ArrivalC]\nEvent=OnReachTarget\nCondition=Cond_HasTag(Global,Ready)\nEffect=Eff_DealDamage(Target,10)\n\
[Event:ArrivalCCleanup]\nEvent=OnReachTarget\nEffect=Eff_DestroyEntity(Self)\n\
[Event:FlightTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
[Effect:Main]\nSequence=Boost,Mark,Release\n\
[Effect:Boost]\nOp=Eff_SetModifier(Target,Target,DamageTaken,2)\n\
[Effect:Mark]\nOp=Eff_SetTag(Global,Ready,true)\n\
[Effect:Release]\nOp=Eff_DestroyEntity(Self)\n";
    for input in [
        input.to_owned(),
        input
            .replace("ArrivalA", "Zulu")
            .replace("ArrivalB", "Alpha"),
    ] {
        let compiled = compile_ini("projectile-root-isolation.ini", &input).unwrap();
        let commands: Vec<_> = ["LA", "LB", "LC", "Victim"]
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                spawn(
                    compiled.symbols.template(name).unwrap(),
                    u32::from(index == 3),
                    index as i32,
                )
            })
            .collect();
        let map = Arc::new(
            StaticMap::from_cells(
                (0..8)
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
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 0,
                    alliance: 1,
                },
            ],
            map,
        )
        .unwrap();
        sim.step(&commands).unwrap();
        let victim = sim.entities().nth(3).unwrap();
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        // B settles at 1x. A remains queued and C sees B's completed sequence;
        // both settle at 2x in the normal frame phase.
        assert_eq!(sim.health(victim), Some((50, 100)));
        assert!(sim.diagnostics().is_empty());
        assert!(sim.weapon_diagnostics().is_empty());
    }
}
