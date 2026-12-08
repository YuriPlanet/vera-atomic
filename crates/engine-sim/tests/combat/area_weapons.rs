// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Layer, Position, ScopeTarget, Sim};

fn setup(input: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("area-weapons.ini", input).unwrap();
    let map = StaticMap::from_cells(
        (0..16)
            .map(|x| {
                (
                    CellCoord { x, y: 2 },
                    TerrainCell {
                        land_type: 0,
                        blocked: false,
                        edges: 15,
                        height: if x == 4 { 8 } else { 0 },
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    (
        Sim::try_new_on_map(compiled.rules, houses, Arc::new(map)).unwrap(),
        compiled.symbols,
    )
}

fn spawn(symbols: &Symbols, name: &str, x: i32, house: u32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((2 << 32) + (1 << 31)),
        },
    }
}

const WEAPON: &str = "\
[Entity:Shooter]
Weapons.Slots=Gun
[Entity:Target]
Vitality.MaxHP=100
[WeaponSlot:Gun]
Ability=Fire
SearchArea=Acquisition
[Ability:Fire]
TriggerMode=Auto
Cooldown=100
Effects=Eff_DealDamage(Target,20)
";

fn health_after_shot(input: &str) -> [i64; 2] {
    let (mut sim, symbols) = setup(input);
    sim.step(&[
        spawn(&symbols, "Shooter", 2, 0),
        spawn(&symbols, "Target", 3, 1),
        spawn(&symbols, "Target", 4, 1),
    ])
    .unwrap();
    let health: Vec<_> = sim
        .entities()
        .skip(1)
        .map(|id| sim.health(id).unwrap().0)
        .collect();
    health.try_into().unwrap()
}

#[test]
fn named_shapes_share_weapon_selection() {
    let nearest = format!("{WEAPON}\n[SearchArea:Acquisition]\nRadius=3\n");
    assert_eq!(health_after_shot(&nearest), [80, 100]);

    let cylinder = format!("{nearest}SortMode=Farthest\nShape=Cylinder\n");
    let sphere = cylinder.replace("Cylinder", "Sphere");
    assert_eq!(health_after_shot(&cylinder), [100, 80]);
    assert_eq!(health_after_shot(&sphere), [80, 100]);
}

#[test]
fn lowest_hp_weapon_selects_the_wounded_target_instead_of_the_nearest() {
    let ini = format!(
        "{WEAPON}\n[SearchArea:Acquisition]\nRadius=3\nSortMode=LowestHP\n\
         [Entity:Wounded]\nVitality.MaxHP=100\nEvents=Injury\n\
         [Event:Injury]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,70)\n",
    );
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[
        spawn(&symbols, "Shooter", 2, 0),
        spawn(&symbols, "Target", 3, 1),
        spawn(&symbols, "Wounded", 4, 1),
    ])
    .unwrap();
    let hp: Vec<_> = sim
        .entities()
        .skip(1)
        .map(|id| sim.health(id).unwrap().0)
        .collect();
    assert_eq!(hp, [100, 10]);
}

#[test]
fn deterministic_random_filters_then_truncates_and_ignores_event_names() {
    let selected = |event_name: &str| {
        let ini = format!(
            "[Tag:Allowed]\n[Tag:Marked]\n[Tag:Seen]\n\
             [Entity:Emitter]\nEvents={event_name},Middle\n\
             [Entity:Candidate]\nVitality.MaxHP=100\nTags=Allowed\n\
             [Entity:Excluded]\nVitality.MaxHP=100\n\
             [Event:{event_name}]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Sample,Mark)\n\
             [Event:Middle]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Seen,true)\n\
             [Effect:Mark]\nOp=Eff_SetTag(Target,Marked,true)\n\
             [SearchArea:Sample]\nRadius=16\nSortMode=DeterministicRandom\nMaxTargets=4\nTargetFilter=Allowed\n\
             [Filter:Allowed]\nRequireTags=Allowed\n",
        );
        let (mut sim, symbols) = setup(&ini);
        let marked = symbols.tag("Marked").unwrap();
        let mut commands = vec![
            spawn(&symbols, "Emitter", 0, 0),
            spawn(&symbols, "Excluded", 1, 1),
        ];
        commands.extend((2..12).map(|x| spawn(&symbols, "Candidate", x, 1)));
        sim.step(&commands).unwrap();
        assert!(!sim.has_tag(ScopeTarget::Entity(sim.entities().nth(1).unwrap()), marked));
        sim.entities()
            .skip(2)
            .enumerate()
            .filter_map(|(index, entity)| {
                sim.has_tag(ScopeTarget::Entity(entity), marked)
                    .then_some(index)
            })
            .collect::<Vec<_>>()
    };
    let first = selected("AProbe");
    assert_eq!(first.len(), 4);
    assert_eq!(first, selected("AProbe"));
    assert_eq!(first, selected("ZProbe"));
}

#[test]
fn same_frame_tag_changes_update_the_exact_query_bucket() {
    let input = "\
[Tag:Indexed]
[Tag:Seen]
[Counter:Toggle]
Scope=Entity
Min=0
Max=2
Initial=0
[Entity:Candidate]
Events=Enable,Disable
[Event:Enable]
Event=OnCounterChanged(Toggle)
Condition=Cond_CounterGTE(Self,Toggle,1)
Effect=Eff_SetTag(Self,Indexed,true)
[Event:Disable]
Event=OnCounterChanged(Toggle)
Condition=Cond_CounterGTE(Self,Toggle,2)
Effect=Eff_SetTag(Self,Indexed,false),Eff_SetTag(Self,Seen,false)
[Entity:Survey]
Events=Scan
[Event:Scan]
Event=OnSpawn
Effect=Eff_SearchArea(Self,Survey,Mark)
[SearchArea:Survey]
Radius=8
IndexTag=Indexed
[Effect:Mark]
Op=Eff_SetTag(Target,Seen,true)
";
    let (mut sim, symbols) = setup(input);
    sim.step(&[spawn(&symbols, "Candidate", 2, 1)]).unwrap();
    let candidate = ScopeTarget::Entity(sim.entities().next().unwrap());
    let toggle = Command::AddCounter {
        target: candidate,
        counter: symbols.counter("Toggle").unwrap(),
        delta: 1,
    };
    let seen = symbols.tag("Seen").unwrap();
    sim.step(&[toggle.clone(), spawn(&symbols, "Survey", 6, 0)])
        .unwrap();
    assert!(sim.has_tag(candidate, seen));
    sim.step(&[toggle, spawn(&symbols, "Survey", 7, 0)])
        .unwrap();
    assert!(!sim.has_tag(candidate, seen));
    assert!(sim.diagnostics().is_empty());
}

const BLAST: &str = "\
[Tag:Destination]
[Entity:Launcher]
Weapons.Slots=Gun
[Entity:Target]
Tags=Destination
Vitality.MaxHP=100
[Entity:Bolt]
Locomotor=Flight
Vitality.MaxHP=100
Events=FlightArrived,FlightTimeout
[Locomotor:Flight]
Mode=Ballistic
Speed=1
[Event:FlightArrived]
Event=OnReachTarget
Effect=Eff_DestroyEntity(Self)
[Event:FlightTimeout]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)
[SearchArea:LaunchRange]
Radius=12
[WeaponSlot:Gun]
Ability=Launch
SearchArea=LaunchRange
TargetFilter=Destination
[Filter:Destination]
RequireTags=Destination
[Ability:Launch]
TriggerMode=Auto
Cooldown=100
Effects=Eff_SpawnEntity(Bolt)
[Entity:Marker]
Vitality.MaxHP=100
Events=Burst
[Event:Burst]
Event=OnSpawn
Effect=Eff_SearchArea(Self,BurstArea,BurstHit)
[Warhead:Burst]
[Effect:BurstHit]
Op=Eff_DealDamage(Target,20,Warhead=Burst)
[SearchArea:BurstArea]
Radius=1
Shape=Square
MaxTargets=256
SampleFootprints=yes
";

#[test]
fn square_splash_can_explicitly_hit_air_at_its_inclusive_edge() {
    for (domain, expected) in [("Layer=Ground\n", [100, 80]), ("Layer=Air\n", [80, 100])] {
        let (mut sim, symbols) = setup(&format!("{BLAST}{domain}"));
        sim.step(&[
            spawn(&symbols, "Launcher", 2, 0),
            spawn(&symbols, "Target", 8, 1),
        ])
        .unwrap();
        let projectile = sim.entities().last().unwrap();
        assert_eq!(sim.spatial_pose(projectile).unwrap().layer, Layer::Air);
        sim.step(&[spawn(&symbols, "Marker", 3, 1)]).unwrap();
        let marker = sim.entities().last().unwrap();
        assert_eq!(
            [
                sim.health(projectile).unwrap().0,
                sim.health(marker).unwrap().0
            ],
            expected,
        );
    }
}

#[test]
fn tagged_area_can_intercept_a_live_flight_without_vitality() {
    let (mut sim, symbols) = setup(include_str!("../fixtures/search-area-intercept.ini"));
    sim.step(&[
        spawn(&symbols, "Launcher", 2, 0),
        spawn(&symbols, "DecoyLauncher", 1, 0),
        spawn(&symbols, "Target", 8, 1),
    ])
    .unwrap();
    let find = |name| {
        let template = symbols.template(name).unwrap();
        sim.entities()
            .find(|&entity| sim.template(entity) == Some(template))
            .unwrap()
    };
    let bolt = find("Bolt");
    let decoy = find("Decoy");
    assert!(sim.health(bolt).is_none());
    assert_eq!(sim.spatial_pose(bolt).unwrap().layer, Layer::Air);

    sim.step(&[spawn(&symbols, "Defender", 3, 1)]).unwrap();
    assert!(!sim.is_alive(bolt));
    assert!(sim.is_alive(decoy));
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn status_periodic_area_intercepts_only_tagged_flight() {
    let fixture = include_str!("../fixtures/search-area-intercept.ini").replace("\r\n", "\n");
    let ini = fixture
        .replace("Events=Intercept", "Statuses=Defense")
        .replace(
            "Event=OnSpawn\nEffect=Eff_SearchArea(Self,Incoming,RemoveContact)",
            "Event=OnCustomSignal(Intercept)\nEffect=Eff_SearchArea(Self,Incoming,RemoveContact)",
        );
    let ini = format!("{ini}\n[Status:Defense]\nPeriod=1\nPulse=Intercept\n");
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[
        spawn(&symbols, "Launcher", 2, 0),
        spawn(&symbols, "DecoyLauncher", 1, 0),
        spawn(&symbols, "Target", 8, 1),
    ])
    .unwrap();
    let bolt_type = symbols.template("Bolt").unwrap();
    let decoy_type = symbols.template("Decoy").unwrap();
    let bolt = sim
        .entities()
        .find(|&entity| sim.template(entity) == Some(bolt_type))
        .unwrap();
    let decoy = sim
        .entities()
        .find(|&entity| sim.template(entity) == Some(decoy_type))
        .unwrap();
    sim.step(&[spawn(&symbols, "Defender", 3, 1)]).unwrap();
    assert!(sim.is_alive(bolt));
    sim.step(&[]).unwrap();
    assert!(!sim.is_alive(bolt));
    assert!(sim.is_alive(decoy));
    assert!(sim.diagnostics().is_empty());
}
