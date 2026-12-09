// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const INI: &str = "[Tag:Target]\n[Warhead:Blast]\n\
[SearchArea:BlastArea]\nRadius=2\nShape=Cylinder\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\nSampleFootprints=yes\n\
[ValueExpr:BlastDamage]\nExpr=Mul(20,Sub(1,Mul(0.5,Div(Distance(AreaCenter,Target),2))))\n\
[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,BlastDamage,Warhead=Blast)\n\
[Locomotor:Shell]\nMode=Ballistic\nTrajectory=Arc\nHeight=1\nFlightTime=4\n\
[Entity:Shooter]\nVitality.MaxHP=100\nAbilities=Fire\nEvents=Boost,Expire\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=Target\n\
[Entity:Shot]\nLocomotor=Shell\nEvents=Impact,ProjectileTimeout\n\
[SearchArea:Acquisition]\nRadius=8\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n\
[Ability:Fire]\nSearchArea=Acquisition\nTargetFilter=Enemy\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(Shot)\n\
[Event:Boost]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,WeaponDamage,2)\n\
[Event:Expire]\nEvent=OnPeriodicTick(1)\nEffect=Eff_RemoveModifier(Self,Self,WeaponDamage)\n\
[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Target,20),Eff_DestroyEntity(Self)\n\
[Event:ProjectileTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n";

fn map() -> Arc<StaticMap> {
    Arc::new(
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
    )
}
fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits(1_i64 << 31),
    }
}
fn setup(input: &str) -> (Sim, Vec<engine_sim::EntityId>) {
    let compiled = compile_ini("snapshot.ini", input).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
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
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: shooter,
            house: HouseId(0),
            position: position(0),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: position(2),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: position(3),
        },
    ])
    .unwrap();
    let ids = sim.entities().collect();
    (sim, ids)
}

#[test]
fn impact_uses_launch_firepower_after_source_modifier_expires_or_source_despawns() {
    for despawn in [false, true] {
        let (mut sim, ids) = setup(INI);
        if despawn {
            sim.step(&[Command::Despawn { entity: ids[0] }]).unwrap();
        } else {
            sim.step(&[]).unwrap();
        }
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(ids[1]), Some((60, 100)));
        assert_eq!(sim.health(ids[2]), Some((100, 100)));
    }
}

#[test]
fn impact_splash_shares_the_launch_snapshot_for_all_contacts() {
    let ini = INI.replace(
        "Eff_DealDamage(Target,20)",
        "Eff_SearchArea(Self,BlastArea,BlastLeaf)",
    );
    for despawn in [false, true] {
        let (mut sim, ids) = setup(&ini);
        if despawn {
            sim.step(&[Command::Despawn { entity: ids[0] }]).unwrap();
        } else {
            sim.step(&[]).unwrap();
        }
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(ids[1]), Some((60, 100)));
        assert_eq!(sim.health(ids[2]), Some((70, 100)));
    }
}

#[test]
fn later_derived_eca_damage_keeps_its_own_dynamic_source() {
    let ini = format!(
        "[Counter:C]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n{}[Event:TargetBoost]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,WeaponDamage,3)\n[Event:Changed]\nEvent=OnCounterChanged(C)\nEffect=Eff_DealDamage(Self,10)\n",
        INI.replace(
            "[Entity:Victim]\nVitality.MaxHP=100\nTags=Target",
            "[Entity:Victim]\nVitality.MaxHP=100\nTags=Target\nEvents=TargetBoost,Changed"
        )
        .replace(
            "Eff_DealDamage(Target,20),Eff_DestroyEntity(Self)",
            "Eff_AddCounter(Target,C,1),Eff_DealDamage(Target,20),Eff_DestroyEntity(Self)"
        )
    );
    let (mut sim, ids) = setup(&ini);
    sim.step(&[Command::Despawn { entity: ids[0] }]).unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    // 40 from the launch snapshot, then 30 from the victim's own 3x modifier.
    assert_eq!(sim.health(ids[1]), Some((30, 100)));
}
