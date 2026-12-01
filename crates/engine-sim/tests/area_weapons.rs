// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Layer, Position, Sim};

fn setup(input: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("area-weapons.ini", input).unwrap();
    let map = StaticMap::from_cells(
        (0..16)
            .map(|x| {
                (
                    CellCoord { x, y: 2 },
                    TerrainCell {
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
Range=3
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
fn range_compatibility_and_named_shapes_share_weapon_selection() {
    let named = WEAPON.replace("Range=3", "SearchArea=Acquisition");
    let nearest = format!("{named}\n[SearchArea:Acquisition]\nRadius=3\n");
    assert_eq!(health_after_shot(WEAPON), [80, 100]);
    assert_eq!(health_after_shot(&nearest), [80, 100]);

    let cylinder = format!("{nearest}SortMode=Farthest\nShape=Cylinder\n");
    let sphere = cylinder.replace("Cylinder", "Sphere");
    assert_eq!(health_after_shot(&cylinder), [100, 80]);
    assert_eq!(health_after_shot(&sphere), [80, 100]);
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
[Locomotor:Flight]
Mode=Ballistic
Speed=1
[WeaponSlot:Gun]
Ability=Launch
Range=12
AcquireWarhead=Burst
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
Effect=Eff_DealDamage(Self,20,Burst)
[Warhead:Burst]
CellSpread=1
";

#[test]
fn square_splash_can_explicitly_hit_air_at_its_inclusive_edge() {
    for (domain, expected) in [("", [100, 80]), ("SplashLayer=Air\n", [80, 100])] {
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
    let (mut sim, symbols) = setup(include_str!("fixtures/search-area-intercept.ini"));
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
