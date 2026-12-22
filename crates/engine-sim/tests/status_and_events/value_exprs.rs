// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, RuntimeUnsupported, ScopeTarget, Sim};

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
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

#[test]
fn damage_expressions_drive_leech_and_reflect_from_the_lost_hp() {
    let input = include_str!("../fixtures/damage-values.ini");
    for (source, target, expected) in [
        ("Shooter", "Target", 60),
        ("LeechShooter", "Target", 70),
        ("Shooter", "Reflector", 55),
        ("LeechShooter", "Reflector", 65),
    ] {
        let program = compile_ini("damage-values.ini", input).unwrap();
        let mut sim = Sim::try_new_on_map(
            program.rules,
            (0..2)
                .map(|alliance| HouseSetup { side: 0, alliance })
                .collect(),
            map(),
        )
        .unwrap();
        sim.step(&[
            Command::Spawn {
                template: program.symbols.template(source).unwrap(),
                house: HouseId(0),
                position: position(2, 2),
            },
            Command::Spawn {
                template: program.symbols.template(target).unwrap(),
                house: HouseId(1),
                position: position(5, 6),
            },
        ])
        .unwrap();
        let hp: Vec<_> = sim.entities().map(|id| sim.health(id).unwrap().0).collect();
        assert_eq!(hp, [expected, 80], "{source}/{target}");
        assert!(sim.diagnostics().is_empty());
    }
}

#[test]
fn expressions_compare_counters_read_health_and_saturate_division() {
    let program = compile_ini(
        "value-conditions.ini",
        "[Tag:Checked]\n[Entity:Unit]\nVitality.MaxHP=10\nEvents=Check\n\
         [Counter:Left]\nScope=Entity\nMin=0\nMax=20\nInitial=7\n\
         [Counter:Right]\nScope=Entity\nMin=0\nMax=20\nInitial=4\n\
         [Counter:Result]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n\
         [ValueExpr:L]\nExpr=Counter(Self,Left)\n\
         [ValueExpr:R]\nExpr=Counter(Self,Right)\n\
         [ValueExpr:Capped]\nExpr=Clamp(Div(HP(Self),0),0,MaxHP(Self))\n\
         [Event:Check]\nEvent=OnSpawn\nCondition=Cond_ValueGT(L,R)\n\
         Effect=Eff_AddCounter(Self,Result,Capped),Eff_SetTag(Self,Checked,true)\n",
    )
    .unwrap();
    let mut sim = Sim::new(program.rules, 1);
    sim.step(&[Command::Spawn {
        template: program.symbols.template("Unit").unwrap(),
        house: HouseId(0),
        position: position(0, 0),
    }])
    .unwrap();
    let unit = ScopeTarget::Entity(sim.entities().next().unwrap());
    assert!(sim.has_tag(unit, program.symbols.tag("Checked").unwrap()));
    assert_eq!(
        sim.counter(unit, program.symbols.counter("Result").unwrap()),
        Some(10)
    );
}

#[test]
fn damage_context_is_rejected_on_non_damage_events() {
    let rules = compile_ini(
        "no-context.ini",
        "[Entity:A]\nVitality.MaxHP=10\nEvents=Bad\n\
         [Event:Bad]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,Input)\n\
         [ValueExpr:Input]\nExpr=DamageContext.Raw\n",
    )
    .unwrap()
    .rules;
    let Err(error) = Sim::try_new(rules, 1) else {
        panic!("the damage context is unavailable at spawn");
    };
    assert!(matches!(
        &error.unsupported_operations[..],
        [RuntimeUnsupported::Event(_)]
    ));
}

#[test]
fn a_staged_damage_effect_cannot_read_a_later_hits_scratch_context() {
    let rules = compile_ini(
        "staged-context.ini",
        "[Entity:A]\nVitality.MaxHP=10\nEvents=Bad\n\
         [Event:Bad]\nEvent=OnPostTakeDamage\nEffect=Stages\n\
         [Effect:Stages]\nSequence=ReadDamage\n\
         [Effect:ReadDamage]\nOp=Eff_DealDamage(Source,Input)\n\
         [ValueExpr:Input]\nExpr=DamageContext.Raw\n",
    )
    .unwrap()
    .rules;
    let Err(error) = Sim::try_new(rules, 1) else {
        panic!("staged damage scratch must not escape the synchronous hook");
    };
    assert!(matches!(
        &error.unsupported_operations[..],
        [RuntimeUnsupported::Event(_)]
    ));
}

#[test]
fn a_staged_signal_condition_cannot_read_a_later_hits_scratch_context() {
    let input = "[Tag:Seen]\n[Entity:A]\nVitality.MaxHP=10\nEvents=Hit,Damage,Future\n\
                 [Event:Hit]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,1)\n\
                 [Event:Damage]\nEvent=OnPostTakeDamage\nEffect=Signal\n\
                 [Effect:Signal]\nOp=Eff_SignalAfterIf(Self,Future,1,ReadDamage)\n\
                 [Event:Future]\nEvent=OnCustomSignal(Future)\nEffect=Eff_SetTag(Self,Seen,true)\n\
                 [Condition:ReadDamage]\nOp=Cond_ValueGT(Input,Zero)\n\
                 [ValueExpr:Input]\nExpr=DamageContext.Final\n[ValueExpr:Zero]\nExpr=0\n";
    let direct = compile_ini("direct-condition.ini", input).unwrap();
    let mut sim = Sim::try_new(direct.rules, 1).unwrap();
    sim.step(&[Command::Spawn {
        template: direct.symbols.template("A").unwrap(),
        house: HouseId(0),
        position: position(0, 0),
    }])
    .unwrap();
    let target = ScopeTarget::Entity(sim.entities().next().unwrap());
    let seen = direct.symbols.tag("Seen").unwrap();
    assert!(!sim.has_tag(target, seen));
    sim.step(&[]).unwrap();
    assert!(sim.has_tag(target, seen));
    let staged =
        input.replace("Effect=Signal", "Effect=Later") + "\n[Effect:Later]\nSequence=Signal\n";
    let rules = compile_ini("staged-condition.ini", &staged).unwrap().rules;
    let Err(error) = Sim::try_new(rules, 1) else {
        panic!("a delayed stage cannot read the synchronous damage condition");
    };
    assert!(matches!(
        &error.unsupported_operations[..],
        [RuntimeUnsupported::Event(_)]
    ));
}

#[test]
fn a_projectile_credits_its_launch_house_after_source_reuse() {
    let input = "\
[Tag:Touched]
[Counter:Kills]
Scope=House
Min=0
Max=10
Initial=0
[Entity:Shooter]
Abilities=Shoot
[Entity:Victim]
Vitality.MaxHP=20
Events=Award
[Entity:Replacement]
Vitality.MaxHP=100
[Entity:Bolt]
Locomotor=Flight
Events=Impact,Timeout
[Locomotor:Flight]
Mode=Ballistic
SpeedPerTick=1.5625
[Warhead:Round]
[SearchArea:GunAcquisition]
Radius=6
[Ability:Shoot]
SearchArea=GunAcquisition
TriggerMode=Auto
Cooldown=100
Effects=Eff_SpawnEntity(Bolt)
[Event:Impact]
Event=OnReachTarget
Effect=Eff_DealDamage(Target,40),Eff_SetTag(Source,Touched,true),Eff_DestroyEntity(Self)
[Event:Timeout]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)
[Event:Award]
Event=OnDeath
Effect=Eff_AddCounter(CasterHouse,Kills,1)
";
    let program = compile_ini("launch-attribution.ini", input).unwrap();
    let mut sim = Sim::try_new_on_map(
        program.rules,
        (0..2)
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect(),
        map(),
    )
    .unwrap();
    let spawn = |name, house, x| Command::Spawn {
        template: program.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: position(x, 2),
    };
    sim.step(&[spawn("Shooter", 0, 2), spawn("Victim", 1, 5)])
        .unwrap();
    let attacker = sim.entities().next().unwrap();
    let victim = sim.entities().nth(1).unwrap();
    sim.step(&[
        Command::Despawn { entity: attacker },
        spawn("Replacement", 1, 2),
    ])
    .unwrap();
    let replacement = sim
        .entities()
        .find(|&id| sim.template(id) == program.symbols.template("Replacement"))
        .unwrap();
    assert_ne!(replacement, attacker);
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    let kills = program.symbols.counter("Kills").unwrap();
    assert!(!sim.is_alive(victim));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), kills), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), kills), Some(0));
    assert!(!sim.has_tag(
        ScopeTarget::Entity(replacement),
        program.symbols.tag("Touched").unwrap()
    ));
}
