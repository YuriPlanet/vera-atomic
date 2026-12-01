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
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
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
[WeaponSlot:Gun]\nRange=8\nAbility=Fire\n\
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
fn sequence_is_explicitly_rejected_until_serial_commit_is_supported() {
    let ini = "[Entity:Unit]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\nEffect=Sequence\n[Effect:Sequence]\nSequence=Mark\n[Effect:Mark]\nOp=Eff_SetTag(Self,Unit,true)\n";
    let c = compile_ini("sequence.ini", ini).unwrap();
    let event = c
        .symbols
        .iter()
        .find(|symbol| symbol.kind == engine_schema::RuleKind::Event && symbol.name == "Start")
        .unwrap()
        .id;
    let error = match Sim::try_new(c.rules, 1) {
        Ok(_) => panic!("sequence must be rejected"),
        Err(error) => error,
    };
    assert_eq!(
        error.unsupported_operations,
        vec![engine_sim::RuntimeUnsupported::Event(
            engine_schema::EventId(event)
        )]
    );
}

#[test]
fn automatic_reference_limit_reserves_minimum_selection_work() {
    fn input(nodes: usize) -> String {
        let mut ini = String::from(
            "[Entity:Shooter]\nVitality.MaxHP=100\nWeapons.Slots=Gun\n[Entity:Victim]\nVitality.MaxHP=100\n[WeaponSlot:Gun]\nRange=1\nAbility=Fire\n[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=E0000\n",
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
    // 2048 shooter work minus one slot, one chunk, and two candidate visits.
    let accepted = compile_ini("boundary.ini", &input(2044)).unwrap();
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

    let rejected = compile_ini("overlong.ini", &input(2045)).unwrap();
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
