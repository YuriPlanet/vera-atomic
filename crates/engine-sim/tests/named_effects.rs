// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, MAX_FRAME_EFFECT_WORK, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

fn pos(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits(1_i64 << 31),
    }
}
fn map() -> Arc<StaticMap> {
    rectangular_map(8, 1)
}
fn rectangular_map(width: i32, height: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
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
fn houses() -> Vec<HouseSetup> {
    vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ]
}

#[test]
fn aliased_leaves_keep_same_bucket_rules_and_ignore_event_names() {
    let ini = "[Tag:Flag]\n[Counter:C]\nScope=Entity\nMin=0\nMax=9\nInitial=0\n\
[Entity:Unit]\nEvents=First,Second\n\
[Event:First]\nEvent=OnSpawn\nEffect=Inc,Mark\n\
[Event:Second]\nEvent=OnSpawn\nEffect=Inc,Clear\n\
[Effect:Inc]\nOp=IncLeaf\n[Effect:IncLeaf]\nOp=Eff_AddCounter(Self,C,1)\n\
[Effect:Mark]\nOp=Eff_SetTag(Self,Flag,true)\n[Effect:Clear]\nOp=Eff_SetTag(Self,Flag,false)\n";
    for input in [
        ini.to_owned(),
        ini.replace("First", "Zulu").replace("Second", "Alpha"),
    ] {
        let c = compile_ini("aliases.ini", &input).unwrap();
        let template = c.symbols.template("Unit").unwrap();
        let counter = c.symbols.counter("C").unwrap();
        let flag = c.symbols.tag("Flag").unwrap();
        let mut sim = Sim::new(c.rules, 1);
        sim.step(&[Command::Spawn {
            template,
            house: HouseId(0),
            position: pos(0),
        }])
        .unwrap();
        let id = sim.entities().next().unwrap();
        assert_eq!(sim.counter(ScopeTarget::Entity(id), counter), Some(2));
        assert!(!sim.has_tag(ScopeTarget::Entity(id), flag));
    }
}

#[test]
fn aliased_house_tag_initializes_storage_and_isolates_houses() {
    let ini = "[Tag:Flag]\n[Entity:Unit]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nEffect=Alias\n[Effect:Alias]\nOp=Eff_SetTag(OwnerHouse,Flag,true)\n";
    let c = compile_ini("house-alias.ini", ini).unwrap();
    let unit = c.symbols.template("Unit").unwrap();
    let flag = c.symbols.tag("Flag").unwrap();
    let mut sim = Sim::new(c.rules, 2);
    sim.step(&[Command::Spawn {
        template: unit,
        house: HouseId(1),
        position: pos(0),
    }])
    .unwrap();
    assert!(!sim.has_tag(ScopeTarget::House(HouseId(0)), flag));
    assert!(sim.has_tag(ScopeTarget::House(HouseId(1)), flag));
}

#[test]
fn ability_and_damage_hooks_share_aliases_and_preserve_source_and_target() {
    let ini = "[Tag:Marked]\n[Counter:Hits]\nScope=Entity\nMin=0\nMax=9\nInitial=0\n\
[Entity:Shooter]\nVitality.MaxHP=100\nWeapons.Slots=Gun\n\
[Entity:Victim]\nVitality.MaxHP=100\nEvents=Hurt\n\
[SearchArea:Acquisition]\nRadius=8\n[WeaponSlot:Gun]\nSearchArea=Acquisition\nAbility=Fire\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Shot\n\
[Effect:Shot]\nOp=ShotLeaf\n[Effect:ShotLeaf]\nOp=Eff_DealDamage(Target,20)\n\
[Event:Hurt]\nEvent=OnPostTakeDamage\nEffect=MarkSource,CountTarget\n\
[Effect:MarkSource]\nOp=Eff_SetTag(Source,Marked,true)\n\
[Effect:CountTarget]\nOp=Eff_AddCounter(Target,Hits,1)\n";
    let c = compile_ini("weapon-alias.ini", ini).unwrap();
    let shooter = c.symbols.template("Shooter").unwrap();
    let victim = c.symbols.template("Victim").unwrap();
    let marked = c.symbols.tag("Marked").unwrap();
    let hits = c.symbols.counter("Hits").unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
    sim.step(&[
        Command::Spawn {
            template: shooter,
            house: HouseId(0),
            position: pos(0),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: pos(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
    assert!(sim.has_tag(ScopeTarget::Entity(ids[0]), marked));
    assert!(!sim.has_tag(ScopeTarget::Entity(ids[1]), marked));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), hits), Some(1));
}

#[test]
fn timer_aliases_recover_only_at_the_due_frame() {
    let ini = "[Counter:Energy]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Entity:Unit]\nEvents=Start,Pulse\n[Event:Start]\nEvent=OnSpawn\nEffect=Schedule\n\
[Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nEffect=Restore\n\
[Effect:Schedule]\nOp=Eff_SignalAfter(Self,Pulse,2)\n[Effect:Restore]\nOp=Eff_AddCounter(Self,Energy,3)\n";
    let c = compile_ini("timer-alias.ini", ini).unwrap();
    let template = c.symbols.template("Unit").unwrap();
    let counter = c.symbols.counter("Energy").unwrap();
    let mut sim = Sim::new(c.rules, 2);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: pos(0),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(id), counter), Some(0));
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(id), counter), Some(3));
}

#[test]
fn reference_work_is_bounded_and_failed_bucket_is_atomic() {
    let nodes = 4096usize;
    let mut ini = String::from(
        "[Tag:Done]\n[Tag:Other]\n[Entity:Unit]\nEvents=Spawn\n[Event:Spawn]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Other,true),E0000\n",
    );
    for i in 0..nodes {
        let op = if i + 1 == nodes {
            "Eff_SetTag(Self,Done,true)".to_owned()
        } else {
            format!("E{:04}", i + 1)
        };
        ini.push_str(&format!("[Effect:E{i:04}]\nOp={op}\n"));
    }
    let c = compile_ini("budget.ini", &ini).unwrap();
    let unit = c.symbols.template("Unit").unwrap();
    let done = c.symbols.tag("Done").unwrap();
    let other = c.symbols.tag("Other").unwrap();
    let mut sim = Sim::new(c.rules, 1);
    let spawn = Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: pos(0),
    };
    let accepted = MAX_FRAME_EFFECT_WORK / nodes;
    sim.step(&vec![spawn.clone(); accepted + 1]).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert!(
        ids[..accepted]
            .iter()
            .all(|&id| sim.has_tag(ScopeTarget::Entity(id), done))
    );
    assert!(!sim.has_tag(ScopeTarget::Entity(ids[accepted]), done));
    assert!(!sim.has_tag(ScopeTarget::Entity(ids[accepted]), other));
    assert_eq!(sim.diagnostics()[0].kind, DiagnosticKind::EffectWorkLimit);
    sim.step(&[spawn]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(sim.entities().last().unwrap()), done));
}

#[test]
fn unordered_false_conditions_exhaust_effect_work_and_discard_the_whole_bucket() {
    use std::fmt::Write;

    let mut read = "HP(Self)".to_owned();
    for _ in 0..5 {
        read = format!("Add({read},{read})");
    }
    for mark_event in ["First", "Last"] {
        let mut ini = format!(
            "[Tag:Marked]\n[ValueExpr:Work]\nExpr={read}\n[Effect:Mark]\nOp=Eff_SetTag(Self,Marked,true)\n\
             [Entity:Light]\nEvents={mark_event}\n[Entity:Guarded]\nVitality.MaxHP=100\nEvents={mark_event}"
        );
        for i in 0..1100 {
            write!(ini, ",Guard{i:04}").unwrap();
        }
        write!(ini, "\n[Event:{mark_event}]\nEvent=OnSpawn\nEffect=Mark\n").unwrap();
        for i in 0..1100 {
            write!(
                ini,
                "[Event:Guard{i:04}]\nEvent=OnSpawn\nCondition=Cond_ValueLT(Work,0)\nEffect=Mark\n"
            )
            .unwrap();
        }
        let c = compile_ini("budget-conditions.ini", &ini).unwrap();
        let spawn = |template| Command::Spawn {
            template: c.symbols.template(template).unwrap(),
            house: HouseId(0),
            position: pos(0),
        };
        let marked = c.symbols.tag("Marked").unwrap();
        let mut sim = Sim::new(c.rules, 1);
        sim.step(&[spawn("Guarded"), spawn("Light")]).unwrap();
        assert_eq!(sim.diagnostics().len(), 2);
        assert!(
            sim.diagnostics()
                .iter()
                .all(|d| d.kind == DiagnosticKind::EffectWorkLimit)
        );
        assert!(
            sim.entities()
                .all(|id| !sim.has_tag(ScopeTarget::Entity(id), marked))
        );

        sim.step(&[spawn("Light")]).unwrap();
        assert!(sim.has_tag(ScopeTarget::Entity(sim.entities().last().unwrap()), marked));
    }
}

#[test]
fn ability_exceeding_effect_work_with_direct_leaves_rejects_the_entire_shot() {
    use engine_sim::WeaponDiagnosticKind;

    let mut ini = "[Tag:Marked]\n[Entity:Shooter]\nWeapons.Slots=Gun\n\
[Entity:Victim]\nVitality.MaxHP=100\n[SearchArea:Acquisition]\nRadius=1\n\
[WeaponSlot:Gun]\nSearchArea=Acquisition\nAbility=Fire\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects="
        .to_owned();
    ini.push_str(&"Eff_SetTag(Target,Marked,true),".repeat(MAX_FRAME_EFFECT_WORK));
    ini.push_str("Eff_DealDamage(Target,20)\n");
    let c = compile_ini("weapon-effects-budget.ini", &ini).unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
    let commands: Vec<_> = [("Shooter", 0, 0), ("Victim", 1, 1)]
        .into_iter()
        .map(|(template, house, x)| Command::Spawn {
            template: c.symbols.template(template).unwrap(),
            house: HouseId(house),
            position: pos(x),
        })
        .collect();
    sim.step(&commands).unwrap();
    let target = sim.entities().nth(1).unwrap();
    assert_eq!(sim.health(target), Some((100, 100)));
    assert!(!sim.has_tag(
        ScopeTarget::Entity(target),
        c.symbols.tag("Marked").unwrap()
    ));
    assert_eq!(
        sim.weapon_diagnostics()[0].kind,
        WeaponDiagnosticKind::EffectRejected(DiagnosticKind::EffectWorkLimit)
    );
}

#[test]
fn ordered_direct_effect_exhaustion_rolls_back_earlier_rewrite_and_timer() {
    let mut ini = "[Tag:TimerFired]\n[Counter:Charge]\nScope=Entity\nMin=0\nMax=10\nInitial=10\n\
[Entity:Victim]\nVitality.MaxHP=100\nCounters=Charge\nEvents=Injury,First,Later,Pulse\n\
[Event:Injury]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,20)\n\
[Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nEffect=Eff_SetTag(Self,TimerFired,true)\n\
[Event:First]\nEvent=OnPreArmorDamage\nOrder=1\n\
Effect=Eff_SetCounter(Self,Charge,0),Eff_SetDamage(0),Eff_SignalAfter(Self,Pulse,1)\n\
[Event:Later]\nEvent=OnPreArmorDamage\nOrder=2\nEffect="
        .to_owned();
    ini.push_str(&"Eff_AddCounter(Self,Charge,0),".repeat(MAX_FRAME_EFFECT_WORK));
    ini.push_str("Eff_AddCounter(Self,Charge,0)\n");
    let c = compile_ini("ordered-direct-budget.ini", &ini).unwrap();
    let template = c.symbols.template("Victim").unwrap();
    let charge = c.symbols.counter("Charge").unwrap();
    let timer_fired = c.symbols.tag("TimerFired").unwrap();
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: pos(0),
    }])
    .unwrap();
    let victim = sim.entities().next().unwrap();
    assert_eq!(sim.health(victim), Some((80, 100)));
    assert_eq!(sim.counter(ScopeTarget::Entity(victim), charge), Some(10));
    assert_eq!(sim.diagnostics()[0].kind, DiagnosticKind::EffectWorkLimit);
    sim.step(&[]).unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(victim), timer_fired));
}

#[test]
fn automatic_reference_limit_matches_the_event_executor() {
    fn input(nodes: usize) -> String {
        let mut ini = String::from(
            "[Entity:Shooter]\nVitality.MaxHP=100\nWeapons.Slots=Gun\n[Entity:Victim]\nVitality.MaxHP=100\n[SearchArea:Acquisition]\nRadius=1\n[WeaponSlot:Gun]\nSearchArea=Acquisition\nAbility=Fire\n[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=E0000\n",
        );
        for i in 0..nodes {
            let op = if i + 1 == nodes {
                "Eff_DealDamage(Target,20)".to_owned()
            } else {
                format!("E{:04}", i + 1)
            };
            ini.push_str(&format!("[Effect:E{i:04}]\nOp={op}\n"));
        }
        ini
    }
    let accepted = compile_ini("boundary.ini", &input(4096)).unwrap();
    let shooter = accepted.symbols.template("Shooter").unwrap();
    let victim = accepted.symbols.template("Victim").unwrap();
    let mut sim = Sim::try_new_on_map(accepted.rules, houses(), map()).unwrap();
    sim.step(&[
        Command::Spawn {
            template: shooter,
            house: HouseId(0),
            position: pos(0),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: pos(1),
        },
    ])
    .unwrap();
    assert_eq!(sim.health(sim.entities().nth(1).unwrap()), Some((80, 100)));
    assert!(sim.weapon_diagnostics().is_empty());

    let rejected = compile_ini("overlong.ini", &input(4097)).unwrap();
    let shooter = rejected.symbols.template("Shooter").unwrap();
    let error = match Sim::try_new_on_map(rejected.rules, houses(), map()) {
        Ok(_) => panic!("unexecutable reference must be rejected"),
        Err(error) => error,
    };
    assert!(
        error
            .unsupported_operations
            .contains(&engine_sim::RuntimeUnsupported::Entity(shooter))
    );
}

#[test]
fn automatic_weapon_sequence_settles_hit_and_derived_events_before_area_followup() {
    let ini = "[Tag:Marked]\n[Counter:Hits]\nScope=Entity\nMin=0\nMax=9\nInitial=0\n\
[Counter:Observed]\nScope=Entity\nMin=0\nMax=9\nInitial=0\n\
[Entity:Shooter]\nVitality.MaxHP=100\nWeapons.Slots=Gun\n\
[Entity:Victim]\nVitality.MaxHP=100\nEvents=Hurt\n[Entity:Bystander]\nVitality.MaxHP=100\n\
[SearchArea:Acquisition]\nRadius=3\n[WeaponSlot:Gun]\nSearchArea=Acquisition\nAbility=Fire\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Shot\n\
[Status:Resistant]\nModifiers=DamageTaken(0.5)\n\
[Effect:Shot]\nSequence=First,After\n[Effect:First]\nSet=Grant,Hit\n\
[Effect:Grant]\nOp=Eff_ApplyStatus(Target,Resistant)\n[Effect:Hit]\nOp=Eff_DealDamage(Target,20)\n\
[Event:Hurt]\nEvent=OnPostTakeDamage\nEffect=Eff_AddCounter(Self,Hits,1)\n\
[Effect:After]\nSet=Area,Observe\n[Effect:Observe]\nOp=Eff_AddCounter(Self,Observed,Counter(Target,Hits))\n\
[Effect:Area]\nOp=Eff_SearchArea(Target,Neighbors,Mark)\n[Effect:Mark]\nOp=Eff_SetTag(Target,Marked,true)\n\
[SearchArea:Neighbors]\nRadius=1\nMaxTargets=2\nTargetFilter=Enemy\n\
[Filter:Enemy]\nAllowRelation=Enemy\n";
    let c = compile_ini("weapon-sequence.ini", ini).unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
    let commands: Vec<_> = [("Shooter", 0, 0), ("Victim", 1, 2), ("Bystander", 1, 3)]
        .into_iter()
        .map(|(template, house, x)| Command::Spawn {
            template: c.symbols.template(template).unwrap(),
            house: HouseId(house),
            position: pos(x),
        })
        .collect();
    sim.step(&commands).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let marked = c.symbols.tag("Marked").unwrap();
    assert_eq!(sim.health(ids[1]), Some((90, 100)));
    assert_eq!(sim.health(ids[2]), Some((100, 100)));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(ids[0]),
            c.symbols.counter("Observed").unwrap()
        ),
        Some(1)
    );
    assert!(!sim.has_tag(ScopeTarget::Entity(ids[0]), marked));
    assert!(sim.has_tag(ScopeTarget::Entity(ids[1]), marked));
    assert!(sim.has_tag(ScopeTarget::Entity(ids[2]), marked));
    assert!(sim.weapon_diagnostics().is_empty());
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn weapon_sequence_retries_when_its_first_set_cannot_fit_entity_capacity() {
    use engine_sim::{MAX_ENTITIES, WeaponDiagnosticKind};

    let ini = "[Tag:Marked]\n[Entity:Shooter]\nWeapons.Slots=Gun\n\
[Entity:Victim]\nVitality.MaxHP=100\n[Entity:Scenery]\n\
[Entity:Bolt]\nLocomotor=Flight\nEvents=FlightArrived,FlightTimeout\n[Locomotor:Flight]\nMode=Ballistic\nSpeed=1\n\
[Event:FlightArrived]\nEvent=OnReachTarget\nEffect=Eff_DestroyEntity(Self)\n\
[Event:FlightTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
[SearchArea:Acquisition]\nRadius=1\n[WeaponSlot:Gun]\nSearchArea=Acquisition\nAbility=Fire\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Staged\n\
[Effect:Staged]\nSequence=Shot\n\
[Effect:Shot]\nSet=Launch,FireAgain,Mark\n\
[Effect:Launch]\nOp=Eff_SpawnEntity(Bolt)\n[Effect:FireAgain]\nOp=Launch\n\
[Effect:Mark]\nOp=Eff_SetTag(Target,Marked,true)\n";
    let c = compile_ini("weapon-capacity.ini", ini).unwrap();
    let width = 200;
    let height = MAX_ENTITIES.div_ceil(width as usize) as i32;
    let mut sim = Sim::try_new_on_map(c.rules, houses(), rectangular_map(width, height)).unwrap();
    let spawn = |template, house, x| Command::Spawn {
        template: c.symbols.template(template).unwrap(),
        house: HouseId(house),
        position: pos(x),
    };
    let mut commands = vec![spawn("Shooter", 0, 0), spawn("Victim", 1, 1)];
    let scenery = c.symbols.template("Scenery").unwrap();
    for index in 2..(MAX_ENTITIES - 1) as i32 {
        commands.push(Command::Spawn {
            template: scenery,
            house: HouseId(1),
            position: Position {
                x: pos(index % width).x,
                y: pos(index / width).x,
            },
        });
    }
    sim.step(&commands).unwrap();
    let victim = sim.entities().nth(1).unwrap();
    let scenery = sim.entities().nth(2).unwrap();
    let bolt = c.symbols.template("Bolt").unwrap();
    let marked = c.symbols.tag("Marked").unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(victim), marked));
    assert!(!sim.entities().any(|id| sim.template(id) == Some(bolt)));
    assert_eq!(
        sim.weapon_diagnostics()[0].kind,
        WeaponDiagnosticKind::EntityCapacity
    );

    sim.step(&[Command::Despawn { entity: scenery }]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(victim), marked));
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(bolt))
            .count(),
        2
    );
    assert!(sim.weapon_diagnostics().is_empty());
}

#[test]
fn newly_launched_projectile_validates_status_after_the_entire_bucket_commits() {
    let ini = "[Counter:Ready]\nScope=Global\nMin=0\nMax=1\nInitial=0\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n[Entity:Victim]\nVitality.MaxHP=100\n\
[Entity:Bolt]\nLocomotor=Flight\nStatuses=Mounted\nEvents=FlightArrived,FlightTimeout\n[Locomotor:Flight]\nMode=Ballistic\nSpeed=1\n\
[Event:FlightArrived]\nEvent=OnReachTarget\nEffect=Eff_DestroyEntity(Self)\n\
[Event:FlightTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
[Status:Mounted]\nRemoveValidator=Keep\n[Condition:Keep]\nOp=Cond_CounterGTE(Global,Ready,1)\n\
[SearchArea:Acquisition]\nRadius=1\n[WeaponSlot:Gun]\nSearchArea=Acquisition\nAbility=Fire\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(Bolt),Eff_AddCounter(Global,Ready,1)\n";
    let c = compile_ini("weapon-status-birth.ini", ini).unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
    let commands: Vec<_> = [("Shooter", 0, 0), ("Victim", 1, 1)]
        .into_iter()
        .map(|(template, house, x)| Command::Spawn {
            template: c.symbols.template(template).unwrap(),
            house: HouseId(house),
            position: pos(x),
        })
        .collect();
    sim.step(&commands).unwrap();
    let bolt = c.symbols.template("Bolt").unwrap();
    let launched = sim
        .entities()
        .find(|&id| sim.template(id) == Some(bolt))
        .unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::Global, c.symbols.counter("Ready").unwrap()),
        Some(1)
    );
    assert_eq!(sim.status_count(launched), Some(1));
    assert!(sim.weapon_diagnostics().is_empty());
}

#[test]
fn automatic_ability_timer_guard_reads_the_shared_trigger_count() {
    let ini = "[Tag:PulseSeen]\n[Tag:Marked]\n\
[Entity:Shooter]\nWeapons.Slots=Gun\nEvents=Start,Pulse,Outcome\n\
[Entity:Victim]\nVitality.MaxHP=100\n[SearchArea:Acquisition]\nRadius=1\n\
[WeaponSlot:Gun]\nSearchArea=Acquisition\nAbility=Fire\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=2\nEffects=Eff_SignalAfterIf(Self,Outcome,1,Triggered)\n\
[Condition:Triggered]\nOp=Cond_TriggeredTimesGTE(Self,Pulse,1)\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Pulse,1)\n\
[Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nEffect=Eff_SetTag(Self,PulseSeen,true)\n\
[Event:Outcome]\nEvent=OnCustomSignal(Outcome)\nEffect=Eff_SetTag(Self,Marked,true)\n";
    let c = compile_ini("weapon-timer-condition.ini", ini).unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
    let commands: Vec<_> = [("Shooter", 0, 0), ("Victim", 1, 1)]
        .into_iter()
        .map(|(template, house, x)| Command::Spawn {
            template: c.symbols.template(template).unwrap(),
            house: HouseId(house),
            position: pos(x),
        })
        .collect();
    sim.step(&commands).unwrap();
    let shooter = ScopeTarget::Entity(sim.entities().next().unwrap());
    let pulse_seen = c.symbols.tag("PulseSeen").unwrap();
    let marked = c.symbols.tag("Marked").unwrap();
    assert!(!sim.has_tag(shooter, pulse_seen));
    sim.step(&[]).unwrap();
    assert!(sim.has_tag(shooter, pulse_seen));
    sim.step(&[]).unwrap();
    assert!(!sim.has_tag(shooter, marked));
    sim.step(&[]).unwrap();
    assert!(sim.has_tag(shooter, marked));
    assert!(sim.weapon_diagnostics().is_empty());
}
