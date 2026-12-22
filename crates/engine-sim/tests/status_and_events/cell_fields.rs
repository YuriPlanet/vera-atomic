// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::CellFieldId;
use engine_schema::{Compilation, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;
const ID: CellFieldId = CellFieldId(0);
const INPUT: &str = "
[CellField:Cloud]
MaxLevel=500
LifetimePerLevel=1
DecayInterval=90
PulseInterval=16
RadiusPadding=0.5
PulseSignal=Tick
[Event:Tick]
Event=OnCustomSignal(Tick)
Global=yes
Condition=Cond_HasTag(Self,Immune,false),Cond_ValueLT(HeightAboveSupport(Self),0.8125)
Effect=Eff_DealDamage(Self,Div(FieldLevel(Self,Cloud),5)),Eff_AddCounter(Self,Count,1)
[Tag:Immune]
[Counter:Count]
Scope=Entity
Initial=0
Min=0
Max=1000
[Entity:Source]
Tags=Immune
Events=Place
[Event:Place]
Event=OnSpawn
Effect=Eff_AddField(Self,Cloud,500,10)
[Entity:Subject]
Vitality.MaxHP=1000
Counters=Count
Events=Saw
[Event:Saw]
Event=OnPreTakeDamage
Condition=Cond_EntityAlive(Source)
Effect=Eff_SetTag(Self,Immune,true)
";

fn map(width: i32, height: i32) -> Arc<StaticMap> {
    world(width, height, |_, _| 0)
}
fn world(width: i32, height: i32, elevation: impl Fn(i32, i32) -> i16 + Copy) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: elevation(x, y),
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
fn spawn(c: &Compilation, name: &str, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: c.symbols.template(name).unwrap(),
        house: HouseId(0),
        position: pos(x, y),
    }
}
fn sim(c: &Compilation, world: Arc<StaticMap>) -> Sim {
    Sim::try_new_on_map(
        c.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap()
}

fn until(sim: &mut Sim, frame: u64) {
    while sim.frame() < frame {
        sim.step(&[]).unwrap();
    }
}

#[test]
fn field_oracle_and_ordered_cleanup() {
    let c = compile_ini("cloud", INPUT).unwrap();
    let mut sim = sim(&c, map(25, 25));
    let center = CellCoord { x: 12, y: 12 };
    sim.step(&[spawn(&c, "Source", 12, 12)]).unwrap();
    assert_eq!(sim.field_level(center, ID), 500);
    for (x, y, n) in [
        (3, 4, 261),
        (10, 0, 23),
        (10, 10, 0),
        (11, 0, 0),
        (-10, 0, 23),
    ] {
        assert_eq!(
            sim.field_level(
                CellCoord {
                    x: x + 12,
                    y: y + 12
                },
                ID
            ),
            n
        );
    }
    let source = sim.entities().next().unwrap();
    sim.step(&[
        Command::Despawn { entity: source },
        spawn(&c, "Subject", 12, 12),
    ])
    .unwrap();
    let target = sim.entities().next().unwrap();
    assert_ne!(source, target);
    until(&mut sim, 15);
    assert_eq!(sim.health(target), Some((1000, 1000)));
    until(&mut sim, 16);
    assert_eq!(sim.health(target), Some((900, 1000)));
    assert!(!sim.has_tag(
        ScopeTarget::Entity(target),
        c.symbols.tag("Immune").unwrap()
    ));
    for (age, level) in [
        (89, 500),
        (90, 400),
        (180, 300),
        (270, 200),
        (334, 200),
        (335, 200),
        (360, 100),
        (450, 0),
        (499, 0),
    ] {
        until(&mut sim, age + 1);
        assert_eq!(sim.field_level(center, ID), level);
        assert_eq!(sim.site_level(center, ID), 500 - age as u32);
        assert_eq!(sim.active_field_sites(), 1);
    }
    until(&mut sim, 501);
    assert_eq!(sim.active_field_sites(), 0);
}
#[test]
fn cell_cap_never_destroys_a_neighbours_contribution() {
    let c = compile_ini("cloud", INPUT).unwrap();
    let mut sim = sim(&c, map(8, 8));
    let a = CellCoord { x: 4, y: 4 };
    sim.step(&[spawn(&c, "Source", 3, 4), spawn(&c, "Subject", 4, 4)])
        .unwrap();
    let target = sim.entities().find(|&e| sim.health(e).is_some()).unwrap();
    until(&mut sim, 14);
    sim.step(&[spawn(&c, "Source", 5, 4)]).unwrap();
    assert_eq!(sim.field_level(a, ID), 500);
    until(&mut sim, 16);
    assert_eq!(sim.health(target), Some((900, 1000)));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(target),
            c.symbols.counter("Count").unwrap()
        ),
        Some(1)
    );
    until(&mut sim, 451);
    assert_eq!(sim.field_level(a, ID), 90);
    until(&mut sim, 465);
    assert_eq!(sim.field_level(a, ID), 0);
}
#[test]
fn same_site_rebuilds_from_remaining_lifetime_not_the_sample() {
    let c = compile_ini("cloud", &INPUT.replace("500,10", "Mul(25,20),10")).unwrap();
    let mut sim = sim(&c, map(8, 8));
    let at = CellCoord { x: 3, y: 4 };
    sim.step(&[spawn(&c, "Source", 3, 4)]).unwrap();
    let old = sim.entities().next().unwrap();
    sim.step(&[Command::Despawn { entity: old }]).unwrap();
    until(&mut sim, 335);
    assert_eq!(sim.site_level(at, ID), 166);
    sim.step(&[spawn(&c, "Source", 3, 4)]).unwrap();
    assert_eq!(sim.active_field_sites(), 1);
    assert_eq!(sim.site_level(at, ID), 665);
    assert_eq!(sim.field_level(at, ID), 500);
    until(&mut sim, 1001);
    assert_eq!(sim.active_field_sites(), 0);
}
#[test]
fn field_configuration_is_strict() {
    let c = compile_ini("map needed", INPUT).unwrap();
    assert!(Sim::try_new(c.rules, 1).is_err());
    for (before, after) in [
        ("MaxLevel=500", "MaxLevel=0"),
        ("RadiusPadding=0.5", "RadiusPadding=1"),
        ("PulseInterval=16", "PulseInterval=0"),
        ("DecayInterval=90", "DecayInterval=0"),
        ("LifetimePerLevel=1", "LifetimePerLevel=0"),
        ("PulseSignal=Tick", "PulseSignal=Place"),
        ("Global=yes", ""),
        ("Global=yes", "Global=yes\nFoo=4"),
        ("500,10", "500,65"),
        ("Self,Cloud,500", "OwnerHouse,Cloud,500"),
        ("Eff_DealDamage(Self,", "Eff_DealDamage(FootprintCenter,"),
        ("500,10", "0,10"),
        ("FieldLevel(Self,Cloud)", "FieldLevel(Self,Unknown)"),
        ("Self,Cloud,500", "Self,Other,500"),
        ("PulseSignal=Tick", "Falloff=Bad\nPulseSignal=Tick"),
    ] {
        assert!(
            compile_ini("invalid", &INPUT.replace(before, after)).is_err(),
            "{after}"
        );
    }
}

#[test]
fn over_budget_discards_the_whole_bucket_and_following_frames_recover() {
    let effects = ",Eff_AddField(Self,Cloud,1,64)".repeat(4);
    let c = compile_ini(
        "overload",
        &INPUT.replace(
            "Eff_AddField(Self,Cloud,500,10)",
            &format!("Eff_SetTag(Self,Immune,false){effects}"),
        ),
    )
    .unwrap();
    let mut sim = sim(&c, map(5, 5));
    sim.step(&[spawn(&c, "Source", 2, 2)]).unwrap();
    assert_eq!(sim.active_field_sites(), 0);
    assert!(sim.has_tag(
        ScopeTarget::Entity(sim.entities().next().unwrap()),
        c.symbols.tag("Immune").unwrap()
    ));
    assert!(matches!(
        sim.diagnostics(),
        [engine_sim::Diagnostic {
            kind: engine_sim::DiagnosticKind::TilePlacementLimit,
            ..
        }]
    ));
    sim.step(&[]).unwrap();
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn over_dispatch_budget_retries_and_skips_reused_generations() {
    let c = compile_ini("crowd", &INPUT.replace("500,10", "500,51")).unwrap();
    let mut sim = sim(&c, map(142, 141));
    let centers = [(35, 35), (106, 35), (35, 106), (106, 106)];
    let mut commands: Vec<_> = centers
        .iter()
        .map(|&(x, y)| spawn(&c, "Source", x, y))
        .collect();
    commands.extend(
        (0..20_000)
            .map(|i| (i % 142, i / 142))
            .filter(|pos| !centers.contains(pos))
            .map(|(x, y)| spawn(&c, "Subject", x, y)),
    );
    sim.step(&commands).unwrap();
    assert_eq!(sim.entities().count(), 20_000);
    assert_eq!(sim.active_field_sites(), 4);
    until(&mut sim, 15);
    let start = std::time::Instant::now();
    until(&mut sim, 16);
    eprintln!(
        "20k, four active sites, first pulse including event dispatch: {:?}",
        start.elapsed()
    );
    assert!(sim.field_budget_exhausted());
    let count = c.symbols.counter("Count").unwrap();
    let n = |sim: &Sim| {
        sim.entities()
            .filter(|&e| sim.counter(ScopeTarget::Entity(e), count) == Some(1))
            .count()
    };
    assert!(n(&sim) > 0 && n(&sim) < 19_996);
    assert!(sim.diagnostics().is_empty());
    let old = sim.entities().last().unwrap();
    let at = sim.position(old).unwrap().cell_floor();
    sim.step(&[
        Command::Despawn { entity: old },
        spawn(&c, "Subject", at.x, at.y),
    ])
    .unwrap();
    until(&mut sim, 31);
    assert!(!sim.field_budget_exhausted());
    assert_eq!(n(&sim), 19_995);
}

#[test]
fn terrain_distance_and_relative_altitude_use_separate_coordinates() {
    let c = compile_ini("slope", INPUT).unwrap();
    let mut slope = sim(
        &c,
        world(12, 12, |x, y| if (x, y) == (8, 9) { 4 } else { 0 }),
    );
    slope.step(&[spawn(&c, "Source", 5, 5)]).unwrap();
    assert!(slope.field_level(CellCoord { x: 8, y: 9 }, ID) < 261);
    for (height, hp) in [("0.5", 910), ("0.8125", 1000), ("2", 1000)] {
        let air = format!(
            "{INPUT}\n[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight={height}\nLiftRate=0.5\n[Entity:Plane]\nLocomotor=Air\nVitality.MaxHP=1000\nCounters=Count\n"
        );
        let c = compile_ini("air", &air).unwrap();
        let mut sim = sim(&c, world(14, 14, |_, _| 4));
        sim.step(&[spawn(&c, "Source", 5, 5), spawn(&c, "Plane", 6, 5)])
            .unwrap();
        let plane = sim.entities().find(|&id| sim.health(id).is_some()).unwrap();
        until(&mut sim, 16);
        assert_eq!(sim.health(plane), Some((hp, 1000)), "height {height}");
    }
}

#[test]
fn field_trace_is_site_scoped_and_does_not_change_frame_hashes() {
    let c = compile_ini("trace", INPUT).unwrap();
    let terrain = map(12, 12);
    let mut observed = sim(&c, terrain.clone());
    let mut baseline = sim(&c, terrain);
    observed.set_rule_trace_enabled(true);
    let mut updates = Vec::new();
    let commands = [spawn(&c, "Source", 5, 5), spawn(&c, "Subject", 6, 5)];
    for i in 0..502 {
        let inputs = if i == 0 { &commands[..] } else { &[] };
        assert_eq!(
            observed.step(inputs).unwrap(),
            baseline.step(inputs).unwrap()
        );
        for record in observed.rule_trace() {
            if let engine_sim::RuleTraceEvent::FieldUpdate {
                remaining, sample, ..
            } = record.event
            {
                updates.push((record.frame, remaining, sample));
            }
        }
    }
    assert!(baseline.rule_trace().is_empty());
    assert_eq!(
        updates,
        [
            (1, 500, 500),
            (91, 410, 400),
            (181, 320, 300),
            (271, 230, 200),
            (361, 140, 100),
            (451, 50, 0),
            (501, 0, 0)
        ]
    );
}

#[test]
fn selected_cell_and_same_bucket_merge_ignore_effect_order() {
    let query = "
[CellQuery:Neighbor]
Radius=1
Shape=Square
IncludeCenter=no
LandTypes=Clear
Blocked=No
Occupancy=Empty
ResourceFilter=Empty
MaxCandidates=9
MaxTargets=1
Order=RowMajor
Seed=77
[Effect:Land]
Set=Small,Big
[Effect:Small]
Op=Eff_AddField(TargetCell,Cloud,100)
[Effect:Big]
Op=Eff_AddField(TargetCell,Cloud,400,10)
";
    let ini = INPUT.replace(
        "Eff_AddField(Self,Cloud,500,10)",
        "Eff_SearchCells(Self,Neighbor,Land)",
    ) + query;
    for source in [ini.clone(), ini.replace("Small,Big", "Big,Small")] {
        let c = compile_ini("impact", &source).unwrap();
        let mut sim = sim(&c, map(16, 16));
        sim.step(&[spawn(&c, "Source", 3, 3)]).unwrap();
        assert_eq!(sim.active_field_sites(), 1);
        assert_eq!(sim.site_level(CellCoord { x: 3, y: 3 }, ID), 0);
        assert_eq!(sim.site_level(CellCoord { x: 2, y: 2 }, ID), 500);
        assert_eq!(sim.field_level(CellCoord { x: 12, y: 2 }, ID), 23);
    }
}
