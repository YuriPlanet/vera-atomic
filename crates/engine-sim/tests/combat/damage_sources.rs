// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};

fn spawn(template: TemplateId, house: u32, x: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

#[test]
fn simultaneous_hits_preserve_each_source_and_its_generation() {
    let ini = "[Tag:Weak]\n[Tag:Strong]\n\
[Entity:WeakCaster]\nTags=Weak\nEvents=Attack\n\
[Entity:StrongCaster]\nTags=Strong\nEvents=Attack,Boost\n\
[Entity:Replacement]\n[Entity:Victim]\nVitality.MaxHP=1000\nEvents=WeakHit,StrongHit,PulseWeak,PulseStrong\n\
[Event:Attack]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Find,Hit)\n\
[Event:Boost]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,WeaponDamage,2)\n\
[SearchArea:Find]\nRadius=5\nTargetFilter=VictimFilter\n\
[Filter:VictimFilter]\nRequireTags=Victim\n\
[Effect:Hit]\nOp=Eff_DealDamage(Target,1)\n\
[Event:WeakHit]\nEvent=OnPreTakeDamage\nCondition=Cond_HasTag(Source,Weak,true)\nEffect=Eff_SignalAfter(Self,PulseWeak,3)\n\
[Event:StrongHit]\nEvent=OnPreTakeDamage\nCondition=Cond_HasTag(Source,Strong,true)\nEffect=Eff_SignalAfter(Self,PulseStrong,3)\n\
[Event:PulseWeak]\nEvent=OnCustomSignal(PulseWeak)\nEffect=Eff_DealDamage(Self,10)\n\
[Event:PulseStrong]\nEvent=OnCustomSignal(PulseStrong)\nEffect=Eff_DealDamage(Self,10)\n";
    for reuse_weak in [false, true] {
        let c = compile_ini("distinct-damage-sources.ini", ini).unwrap();
        let weak = c.symbols.template("WeakCaster").unwrap();
        let strong = c.symbols.template("StrongCaster").unwrap();
        let victim = c.symbols.template("Victim").unwrap();
        let replacement = c.symbols.template("Replacement").unwrap();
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
        let houses = vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ];
        let mut sim = Sim::try_new_on_map(c.rules, houses, map).unwrap();
        sim.step(&[spawn(weak, 0, 0), spawn(strong, 0, 1), spawn(victim, 1, 3)])
            .unwrap();
        let weak_id = sim
            .entities()
            .find(|&id| sim.template(id) == Some(weak))
            .unwrap();
        let victim_id = sim
            .entities()
            .find(|&id| sim.template(id) == Some(victim))
            .unwrap();
        let initial_hp = sim.health(victim_id).unwrap().0;
        if reuse_weak {
            sim.step(&[
                Command::Despawn { entity: weak_id },
                spawn(replacement, 0, 0),
            ])
            .unwrap();
        } else {
            sim.step(&[]).unwrap();
        }
        sim.step(&[]).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.health(victim_id).unwrap().0,
            initial_hp - 30,
            "reuse_weak={reuse_weak}"
        );
    }
}

#[test]
fn periodic_and_self_signal_share_the_same_effective_source() {
    let ini = "[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Entity:Unit]\nVitality.MaxHP=100\nEvents=Start,Periodic,Signal,Count\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Signal,1)\n\
[Event:Periodic]\nEvent=OnPeriodicTick(1)\nEffect=Eff_DealDamage(Self,10)\n\
[Event:Signal]\nEvent=OnCustomSignal(Signal)\nEffect=Eff_DealDamage(Self,10)\n\
[Event:Count]\nEvent=OnPostTakeDamage\nEffect=Eff_AddCounter(Self,Hits,1)\n";
    let c = compile_ini("same-effective-source.ini", ini).unwrap();
    let unit = c.symbols.template("Unit").unwrap();
    let hits = c.symbols.counter("Hits").unwrap();
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[spawn(unit, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(entity), Some((80, 100)));
    assert_eq!(
        sim.counter(engine_sim::ScopeTarget::Entity(entity), hits),
        Some(1)
    );
}

#[test]
fn explicit_and_inherited_source_merge_when_their_effective_hit_is_the_same() {
    let ini = "[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[ValueExpr:Amount]\nExpr=5\n\
[Entity:Unit]\nVitality.MaxHP=100\nEvents=Start,Count\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,Amount),Eff_DealDamage(Self,Amount,Source=Self)\n\
[Event:Count]\nEvent=OnPostTakeDamage\nEffect=Eff_AddCounter(Self,Hits,1)\n";
    let c = compile_ini("merged-explicit-source.ini", ini).unwrap();
    let unit = c.symbols.template("Unit").unwrap();
    let hits = c.symbols.counter("Hits").unwrap();
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[spawn(unit, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.health(entity), Some((90, 100)));
    assert_eq!(
        sim.counter(engine_sim::ScopeTarget::Entity(entity), hits),
        Some(1)
    );
}
