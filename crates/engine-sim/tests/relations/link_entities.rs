// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pure-INI coverage for the generic Eff_LinkEntities primitive: three unrelated
//! scenarios (drone/child tracking, source-scoped link delivery, replay and slot reuse).

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{
    compile_ini,
    vrules::{StripMode, export_runtime_rules, read_runtime_rules},
};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};

const INI: &str = r#"
[Locomotor:Drive]
Mode=Ground
SpeedPerTick=0.25
[DataLink:BondLink]
OnSourceLost=Detach
[Counter:Links]
Scope=Entity
Min=0
Max=64
Initial=0
[Counter:Marks]
Scope=Entity
Min=0
Max=64
Initial=0
[Entity:Mother]
Vitality.MaxHP=100
Locomotor=Drive
Vision.Radius=6
Counters=Links
Abilities=Assign,CountOwn,PingOwn
[Entity:Drone]
Vitality.MaxHP=40
Locomotor=Drive
Vision.Radius=5
Counters=Marks
[Ability:Assign]
TriggerMode=Active
CastSteps=AssignStep
[CastStep:AssignStep]
Input=Entity
Effects=Eff_LinkEntities(Self,Target,BondLink)
[Ability:CountOwn]
TriggerMode=Active
Effects=Eff_SetCounter(Self,Links,0),Eff_VisitLinks(Self,BondLink,IncLink)
[Effect:IncLink]
Op=Eff_AddCounter(Self,Links,1)
[Ability:PingOwn]
TriggerMode=Active
Effects=Eff_VisitLinks(Self,BondLink,MarkChild)
[Effect:MarkChild]
Op=Eff_AddCounter(Target,Marks,1)
"#;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..20)
                .flat_map(|y| {
                    (0..20).map(move |x| {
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

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn spawn(s: &engine_schema::Symbols, house: HouseId, name: &str, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: s.template(name).unwrap(),
        house,
        position: pos(x, y),
    }
}

fn find_at(sim: &Sim, s: &engine_schema::Symbols, name: &str, x: i32) -> EntityId {
    sim.entities()
        .find(|&e| {
            sim.template(e) == s.template(name)
                && sim.position(e).is_some_and(|p| p.cell_floor().x == x)
        })
        .unwrap()
}

fn setup() -> (Sim, engine_schema::Symbols) {
    let compiled = compile_ini("link_entities.ini", INI).unwrap();
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn link(sim: &mut Sim, s: &engine_schema::Symbols, mother: EntityId, child: EntityId) {
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: mother.into(),
        ability: s.ability("Assign").unwrap(),
    }])
    .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: mother.into(),
        cast: sim.cast_sessions(mother)[0].id,
        target: engine_sim::AbilityTarget::Entity(child),
    }])
    .unwrap();
}

fn run_named(sim: &mut Sim, s: &engine_schema::Symbols, caster: EntityId, name: &str) {
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    }])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
}

fn counter(sim: &Sim, s: &engine_schema::Symbols, e: EntityId, name: &str) -> i64 {
    sim.counter(ScopeTarget::Entity(e), s.counter(name).unwrap())
        .unwrap()
}

#[test]
fn linked_children_track_own_drones_and_detach_cleanly() {
    let (mut sim, s) = setup();
    sim.step(&[
        spawn(&s, HouseId(0), "Mother", 2, 2),
        spawn(&s, HouseId(0), "Mother", 5, 2),
        spawn(&s, HouseId(0), "Drone", 2, 6),
        spawn(&s, HouseId(0), "Drone", 5, 6),
        spawn(&s, HouseId(0), "Drone", 8, 6),
    ])
    .unwrap();
    let ma = find_at(&sim, &s, "Mother", 2);
    let mb = find_at(&sim, &s, "Mother", 5);
    let d1 = find_at(&sim, &s, "Drone", 2);
    let d2 = find_at(&sim, &s, "Drone", 5);
    let d3 = find_at(&sim, &s, "Drone", 8);
    link(&mut sim, &s, ma, d1);
    link(&mut sim, &s, ma, d2);
    link(&mut sim, &s, mb, d3);
    run_named(&mut sim, &s, ma, "CountOwn");
    run_named(&mut sim, &s, mb, "CountOwn");
    assert_eq!(counter(&sim, &s, ma, "Links"), 2);
    assert_eq!(counter(&sim, &s, mb, "Links"), 1);

    sim.step(&[Command::Despawn { entity: d1 }]).unwrap();
    run_named(&mut sim, &s, ma, "CountOwn");
    assert_eq!(
        counter(&sim, &s, ma, "Links"),
        1,
        "removed child drops out of source link"
    );

    // Source loss Detach policy removes B's link without touching A's link to another child.
    sim.step(&[Command::Despawn { entity: mb }]).unwrap();
    run_named(&mut sim, &s, ma, "CountOwn");
    assert_eq!(counter(&sim, &s, ma, "Links"), 1);
}

#[test]
fn link_owners_deliver_visit_effects_only_to_own_targets() {
    let (mut sim, s) = setup();
    sim.step(&[
        spawn(&s, HouseId(0), "Mother", 2, 2),
        spawn(&s, HouseId(0), "Mother", 5, 2),
        spawn(&s, HouseId(0), "Drone", 2, 6),
        spawn(&s, HouseId(0), "Drone", 5, 6),
        spawn(&s, HouseId(0), "Drone", 8, 6),
    ])
    .unwrap();
    let ma = find_at(&sim, &s, "Mother", 2);
    let mb = find_at(&sim, &s, "Mother", 5);
    let d1 = find_at(&sim, &s, "Drone", 2);
    let d2 = find_at(&sim, &s, "Drone", 5);
    let d3 = find_at(&sim, &s, "Drone", 8);
    link(&mut sim, &s, ma, d1);
    link(&mut sim, &s, ma, d2);
    link(&mut sim, &s, mb, d3);

    run_named(&mut sim, &s, ma, "PingOwn");
    assert_eq!(counter(&sim, &s, d1, "Marks"), 1);
    assert_eq!(counter(&sim, &s, d2, "Marks"), 1);
    assert_eq!(counter(&sim, &s, d3, "Marks"), 0);

    // A child can legitimately be linked by two sources; each visit only reaches its own links.
    link(&mut sim, &s, mb, d1);
    run_named(&mut sim, &s, mb, "PingOwn");
    assert_eq!(counter(&sim, &s, d1, "Marks"), 2);
    assert_eq!(counter(&sim, &s, d2, "Marks"), 1);
    assert_eq!(counter(&sim, &s, d3, "Marks"), 1);
}

#[test]
fn link_entities_are_deterministic_and_survive_vrules_roundtrip_and_slot_reuse() {
    let compiled = compile_ini("link_entities_rt.ini", INI).unwrap();
    let bytes = export_runtime_rules(&compiled, StripMode::Bindings).unwrap();
    let rt_rules = read_runtime_rules(&bytes).unwrap();
    assert_eq!(rt_rules.rules.to_bytes(), compiled.rules.to_bytes());

    let script = |rules: engine_schema::Rules| {
        let mut sim = Sim::try_new_on_map(
            rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(),
        )
        .unwrap();
        let s = compiled.symbols.clone();
        let mut hashes = Vec::new();
        sim.step(&[
            spawn(&s, HouseId(0), "Mother", 2, 2),
            spawn(&s, HouseId(0), "Drone", 4, 6),
            spawn(&s, HouseId(0), "Drone", 8, 6),
        ])
        .unwrap();
        let m = find_at(&sim, &s, "Mother", 2);
        let d1 = find_at(&sim, &s, "Drone", 4);
        let d2 = find_at(&sim, &s, "Drone", 8);
        link(&mut sim, &s, m, d1);
        link(&mut sim, &s, m, d2);
        run_named(&mut sim, &s, m, "CountOwn");
        hashes.push(sim.state_hash());
        sim.step(&[Command::Despawn { entity: d1 }]).unwrap();
        // Spawn a replacement drone that may reuse the slot with a fresh generation.
        sim.step(&[spawn(&s, HouseId(0), "Drone", 10, 6)]).unwrap();
        let d3 = find_at(&sim, &s, "Drone", 10);
        assert_ne!(d1, d3, "generation handle changed on slot reuse");
        link(&mut sim, &s, m, d3);
        run_named(&mut sim, &s, m, "CountOwn");
        run_named(&mut sim, &s, m, "PingOwn");
        hashes.push(sim.state_hash());
        assert_eq!(counter(&sim, &s, m, "Links"), 2);
        assert_eq!(counter(&sim, &s, d2, "Marks"), 1);
        assert_eq!(counter(&sim, &s, d3, "Marks"), 1);
        hashes
    };
    let a = script(compiled.rules);
    let b = script(rt_rules.rules);
    assert_eq!(a, b);
}

#[test]
fn link_entities_rejects_unknown_link_and_bad_arity() {
    assert!(compile_ini("bad1.ini", &format!("{INI}\n[Event:E]\nEvent=OnSpawn\nEffect=Eff_LinkEntities(Self,Target,MissingLink)\n")).is_err());
    assert!(
        compile_ini(
            "bad2.ini",
            &format!("{INI}\n[Event:E]\nEvent=OnSpawn\nEffect=Eff_LinkEntities(Self,Target)\n")
        )
        .is_err()
    );
}
