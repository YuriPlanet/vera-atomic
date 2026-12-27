// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Public identity is distinct from fog, ownership, and firing permission.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, DiagnosticKind, EntityId, HouseId, HouseSetup, Position, ScopeTarget,
    Sim, VisibilityAccess, VisibilityError,
};
use std::sync::Arc;

const RULES: &str = r#"
[Tag:Read]
[Tag:Uniform]
[Tag:Exposed]
[Tag:Flash]
[Tag:Test]
[Counter:Power]
Scope=Entity
Min=0
Max=1
Initial=0
[Condition:Enabled]
Op=Cond_ValueGTE(Counter(Self,Power),1)
[Entity:Tower]
Vision.IdentityRadius=3
Vision.ActiveCondition=Enabled
Tags=Read
[Entity:Lookout]
Tags=Read
[Entity:Pine]
[Entity:Guard]
Tags=Uniform
[Entity:Decoy]
Abilities=CopyKit
Visibility.IdentityDetectorTag=Read
Visibility.ExposedTag=Exposed
Visibility.BlinkTag=Flash
Events=Plant,Expose
[Entity:Visitor]
Abilities=CopyKit
Visibility.IdentityDetectorTag=Read
Visibility.ManualAttack=yes
Events=Visit
[Filter:EnemyUniform]
RequireTags=Uniform
AllowRelation=Enemy
[Ability:CopyKit]
TriggerMode=Active
CastSteps=Learn
[CastStep:Learn]
Input=Entity
Context=yes
TargetFilter=EnemyUniform
Effects=Eff_SetAppearance(Self,Copy(Target))
[Event:Visit]
Event=OnSpawn
Effect=Eff_SetAppearance(Self,Template(Guard,OwnerHouse))
[Event:Plant]
Event=OnSpawn
Effect=Eff_SetAppearance(Self,Template(Pine,None))
[Event:Expose]
Event=OnCounterChanged(Power)
Effect=Eff_SetTag(Self,Exposed,true)
"#;
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..10)
                .flat_map(|y| {
                    (0..10).map(move |x| {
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

fn at(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn spawn(
    sim: &mut Sim,
    symbols: &engine_schema::Symbols,
    name: &str,
    house: u32,
    x: i32,
    y: i32,
) -> engine_sim::EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: at(x, y),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

fn setup(ini: &str) -> (Sim, Symbols) {
    let c = compile_ini("identity.ini", ini).unwrap();
    let sim = Sim::try_new_on_map(
        c.rules,
        [0, 1, 2, 1]
            .into_iter()
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect(),
        map(),
    )
    .unwrap();
    (sim, c.symbols)
}
fn view(sim: &Sim, house: u32, target: EntityId) -> VisibilityAccess {
    sim.visibility_access(HouseId(house), target, &mut 10000)
        .unwrap()
}
fn power(sim: &mut Sim, s: &Symbols, id: EntityId, delta: i64) {
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter: s.counter("Power").unwrap(),
        delta,
    }])
    .unwrap();
}
fn copy(sim: &mut Sim, s: &Symbols, source: EntityId, target: EntityId) {
    let house = sim.owner(source).unwrap();
    let ability = s.ability("CopyKit").unwrap();
    assert_eq!(sim.context_cast(house, source, target), Some(ability));
    sim.step(&[Command::RequestAbility {
        house,
        caster: source.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(source)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        house,
        caster: source.into(),
        cast,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    assert!(
        sim.cast_sessions(source).is_empty(),
        "{:?}",
        sim.ability_diagnostics()
    );
}

#[test]
fn context_and_direct_selection_cannot_query_the_real_actor_behind_a_uniform() {
    for query in [
        "Cond_HasTag(Target,Test,true)",
        "Cond_HasTag(Target,Test,false)",
    ] {
        let ini = RULES.replace("CastSteps=Learn", "CastSteps=Learn\nSelectCondition=Probe")
            + &format!("\n[Condition:Probe]\nOp={query}\n");
        let (mut sim, s) = setup(&ini);
        let observer = spawn(&mut sim, &s, "Decoy", 0, 2, 2);
        let target = spawn(&mut sim, &s, "Visitor", 1, 4, 4);
        let house = HouseId(0);
        let before = view(&sim, 1, observer);
        assert!(!view(&sim, 0, target).identified);
        assert_eq!(sim.context_cast(house, observer, target), None);
        sim.step(&[Command::RequestAbility {
            house,
            caster: observer.into(),
            ability: s.ability("CopyKit").unwrap(),
        }])
        .unwrap();
        let cast = sim.cast_sessions(observer)[0].id;
        sim.step(&[Command::SelectAbilityTarget {
            house,
            caster: observer.into(),
            cast,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(target),
        }])
        .unwrap();
        assert_eq!(view(&sim, 1, observer), before);
    }
    let ini = RULES.replace(
        "CastSteps=Learn",
        "CastSteps=Learn\nSelectCondition=Cond_HasTag(Self,Test,false)",
    );
    let (mut sim, s) = setup(&ini);
    let observer = spawn(&mut sim, &s, "Decoy", 0, 2, 2);
    let target = spawn(&mut sim, &s, "Visitor", 1, 4, 4);
    copy(&mut sim, &s, observer, target);
    assert_eq!(
        view(&sim, 1, observer).appearance.unwrap().template,
        s.template("Guard").unwrap()
    );
}

#[test]
fn appearance_only_grants_static_traits_never_orders_and_survives_slot_reuse() {
    let (mut sim, s) = setup(RULES);
    let subject = spawn(&mut sim, &s, "Visitor", 1, 2, 2);
    let model = spawn(&mut sim, &s, "Guard", 0, 4, 4);
    let third = spawn(&mut sim, &s, "Visitor", 2, 7, 7);
    copy(&mut sim, &s, subject, model);
    let masked = view(&sim, 0, subject);
    assert!(
        masked.visible
            && !masked.identified
            && masked.manual_attack
            && !masked.controllable
            && !masked.auto_attack
    );
    let face = masked.appearance.unwrap();
    assert_eq!(face.template, s.template("Guard").unwrap());
    assert_eq!(face.owner, Some(HouseId(0)));
    assert_eq!(sim.owner(subject), Some(HouseId(1)));
    assert_eq!(sim.template(subject), s.template("Visitor"));
    assert!(view(&sim, 1, subject).controllable);
    assert!(view(&sim, 3, subject).identified && !view(&sim, 3, subject).controllable);
    assert!(view(&sim, 2, subject).auto_attack);
    copy(&mut sim, &s, third, subject);
    assert_eq!(view(&sim, 0, third).appearance, Some(face));
    sim.step(&[Command::Despawn { entity: model }]).unwrap();
    let new = spawn(&mut sim, &s, "Pine", 2, 4, 4);
    assert_ne!(model, new);
    assert_eq!(view(&sim, 0, subject), masked);
    sim.step(&[Command::Despawn { entity: subject }]).unwrap();
    let next = spawn(&mut sim, &s, "Guard", 1, 2, 2);
    assert!(view(&sim, 0, next).identified);
    assert_eq!(view(&sim, 0, third).appearance, Some(face));
}

#[test]
fn personal_identification_does_not_reveal_to_others_and_area_is_powered_strict_and_bounded() {
    let (mut sim, s) = setup(RULES);
    let tree = spawn(&mut sim, &s, "Decoy", 1, 4, 4);
    let reader = spawn(&mut sim, &s, "Lookout", 0, 4, 3);
    let other = spawn(&mut sim, &s, "Guard", 0, 3, 3);
    let edge = spawn(&mut sim, &s, "Tower", 0, 7, 4);
    power(&mut sim, &s, edge, 1);
    let masked = view(&sim, 0, tree);
    assert_eq!(masked.appearance.unwrap().owner, None);
    assert!(!masked.identified && !masked.manual_attack && !masked.auto_attack);
    assert!(
        sim.manual_attack_permitted(HouseId(0), reader, tree, &mut 10000)
            .unwrap()
    );
    assert!(
        !sim.manual_attack_permitted(HouseId(0), other, tree, &mut 10000)
            .unwrap()
    );
    assert!(
        !sim.manual_attack_permitted(HouseId(2), reader, tree, &mut 10000)
            .unwrap()
    );
    assert_eq!(
        sim.visibility_access(HouseId(0), tree, &mut 0),
        Err(VisibilityError::BudgetExceeded)
    );
    let near = spawn(&mut sim, &s, "Tower", 0, 6, 4);
    assert_eq!(view(&sim, 0, tree), masked);
    power(&mut sim, &s, near, 1);
    assert!(view(&sim, 0, tree).identified && view(&sim, 0, tree).auto_attack);
    assert_eq!(view(&sim, 2, tree), masked);
    power(&mut sim, &s, near, -1);
    assert_eq!(view(&sim, 0, tree), masked);
    power(&mut sim, &s, tree, 1);
    assert!(view(&sim, 0, tree).identified && view(&sim, 0, tree).auto_attack);
}

#[test]
fn visible_flash_is_not_permission_for_autonomous_fire() {
    let ini = RULES.replace("Exposed,true", "Flash,true");
    let (mut sim, s) = setup(&ini);
    let tree = spawn(&mut sim, &s, "Decoy", 1, 4, 4);
    power(&mut sim, &s, tree, 1);
    let a = view(&sim, 0, tree);
    assert!(a.identified && a.manual_attack && !a.auto_attack);
    assert_eq!(a.appearance.unwrap().template, s.template("Decoy").unwrap());
}

#[test]
fn mask_conflict_rejects_whole_bucket_and_reads_do_not_mutate_state() {
    let ini = RULES.replace(
        "Template(Pine,None))",
        "Template(Pine,None)),Eff_SetTag(Self,Test,true),Eff_SetAppearance(Self,Clear)",
    );
    let (mut sim, s) = setup(&ini);
    let entity = spawn(&mut sim, &s, "Decoy", 1, 4, 4);
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::ConflictingAppearanceWrites)
    );
    assert!(!sim.has_tag(ScopeTarget::Entity(entity), s.tag("Test").unwrap()));
    let before = sim.state_hash();
    for h in 0..4 {
        assert!(view(&sim, h, entity).identified)
    }
    assert_eq!(sim.state_hash(), before);
}

const ACQUISITION: &str = r#"
[Tag:Sanctuary]
[Entity:Charter]
Events=Exempt
[Event:Exempt]
Event=OnSpawn
Effect=Eff_SetTag(OwnerHouse,Sanctuary,true)
[Entity:Sentry]
Abilities=Hit
[Entity:Inspector]
Tags=Read
Abilities=Hit
[Ability:Hit]
TriggerMode=Auto
SearchArea=Reach
ChargeTime=6
Cooldown=40
Effects=Eff_DealDamage(Target,7)
[SearchArea:Reach]
Radius=3
TargetFilter=Hostile
[Filter:Hostile]
AllowRelation=Enemy
[Diplomacy]
AutoTargetExemptTag=Sanctuary
"#;

fn sentries() -> String {
    RULES.replace("[Entity:Visitor]", "[Entity:Visitor]\nVitality.MaxHP=100") + ACQUISITION
}

#[test]
fn autonomous_exemption_reads_the_apparent_house_until_a_sensor_identifies_it() {
    for (protected, shooter, hits) in [
        (1, "Sentry", true),
        (2, "Sentry", false),
        (1, "Inspector", false),
        (2, "Inspector", true),
    ] {
        let (mut sim, s) = setup(&sentries());
        spawn(&mut sim, &s, "Charter", protected, 9, 9);
        let target = spawn(&mut sim, &s, "Visitor", 1, 2, 1);
        let uniform = spawn(&mut sim, &s, "Guard", 2, 7, 6);
        copy(&mut sim, &s, target, uniform);
        let actor = spawn(&mut sim, &s, shooter, 0, 1, 1);
        let sight = view(&sim, 0, target);
        assert!(!sight.identified && sight.manual_attack);
        assert_eq!(sight.auto_attack, protected != 2);
        assert!(
            sim.manual_attack_permitted(HouseId(0), actor, target, &mut 10000)
                .unwrap()
        );
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.health(target).unwrap().0,
            if hits { 93 } else { 100 },
            "{protected} {shooter}"
        );
    }
}

#[test]
fn acquiring_an_exemption_while_charging_cancels_only_automatic_fire() {
    for protected in [true, false] {
        let ini = if protected {
            sentries()
        } else {
            sentries().replace("AutoTargetExemptTag=Sanctuary", "")
        };
        let (mut sim, s) = setup(&ini);
        let target = spawn(&mut sim, &s, "Visitor", 1, 2, 1);
        let shooter = spawn(&mut sim, &s, "Sentry", 0, 1, 1);
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(target).unwrap().0, 100);
        spawn(&mut sim, &s, "Charter", 1, 9, 9);
        for _ in 0..12 {
            sim.step(&[]).unwrap();
        }
        let sight = view(&sim, 0, target);
        assert_eq!(sight.auto_attack, !protected);
        assert!(sight.manual_attack);
        assert_eq!(
            sim.health(target).unwrap().0,
            if protected { 100 } else { 93 }
        );
        if protected {
            sim.step(&[Command::ForceAttack {
                house: HouseId(0),
                entities: vec![shooter],
                target: AbilityTarget::Entity(target),
            }])
            .unwrap();
            for _ in 0..20 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.health(target).unwrap().0, 93);
        }
    }
}

#[test]
fn rejects_untyped_or_inapplicable_configuration() {
    for (from, to) in [
        ("Copy(Target)", "Copy(OwnerHouse)"),
        ("Template(Pine,None)", "Template(Unknown,None)"),
        ("IdentityRadius=3", "IdentityRadius=0"),
        ("ActiveCondition=Enabled", "ActiveCondition=Unknown"),
        ("Input=Entity", "Input=Cell"),
        ("TargetFilter=EnemyUniform", ""),
        ("Context=yes", "Context=Maybe"),
        (
            "Visibility.IdentityDetectorTag=Read",
            "Visibility.IdentityDetectorTag=NotATag",
        ),
    ] {
        assert!(
            compile_ini("invalid", &RULES.replace(from, to)).is_err(),
            "{to}"
        );
    }
}
