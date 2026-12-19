// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Public-INI acceptance through the actual simulation and weapon pipeline.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, FogCell, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn map(radius: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (-radius..=radius)
                .flat_map(|y| {
                    (-radius..=radius).map(move |x| {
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

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
        },
    }
}

#[test]
fn automatic_weapon_fires_only_with_live_sight_and_required_detection() {
    for hidden in [false, true] {
        let target = if hidden {
            "Tags=Hidden\nVisibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n"
        } else {
            ""
        };
        let ini = format!(
            "[FogOfWar]\nEnabled=yes\nShareAllianceVision=no\n[Tag:Hidden]\n[Tag:Detector]\n[Entity:Shooter]\nAbilities=Fire\nVision.Radius=1\n[Entity:Target]\nVitality.MaxHP=100\n{target}[Entity:Scout]\nVision.Radius=1\nOccupiesCell=no\n[Entity:Sensor]\nTags=Detector\nVisibility.DetectorArea=Detection\nOccupiesCell=no\n[SearchArea:Range]\nRadius=12\n[SearchArea:Detection]\nRadius=2\n[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nCooldown=1\nEffects=Eff_DealDamage(Target,10)\n"
        );
        let compiled = compile_ini("fog-weapon.ini", &ini).unwrap();
        let symbols = &compiled.symbols;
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
            map(8),
        )
        .unwrap();
        sim.step(&[
            spawn(symbols, "Shooter", 0, 0, 0),
            spawn(symbols, "Target", 1, 4, 0),
        ])
        .unwrap();
        let enemy = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Target"))
            .unwrap();
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.health(enemy),
            Some((100, 100)),
            "unseen enemy must not be hit"
        );
        sim.step(&[spawn(symbols, "Scout", 0, 3, 0)]).unwrap();
        assert_eq!(
            sim.fog_at(HouseId(0), CellCoord { x: 4, y: 0 }),
            Some(FogCell::Visible)
        );
        if hidden {
            assert_eq!(
                sim.health(enemy),
                Some((100, 100)),
                "sight alone must not expose cloak"
            );
            sim.step(&[spawn(symbols, "Sensor", 0, 4, 0)]).unwrap();
        }
        assert_eq!(
            sim.health(enemy),
            Some((90, 100)),
            "automatic weapon must actually fire once sight and detection allow it"
        );
    }
}

#[test]
fn enemy_shroud_radius_64_clears_all_30_enemy_houses_on_a_full_map() {
    let ini = "[FogOfWar]\nEnabled=yes\nShareAllianceVision=no\n[Entity:Scout]\nOccupiesCell=no\nEvents=Reveal\n[Entity:Jammer]\nOccupiesCell=no\nEvents=Shroud\n[Event:Reveal]\nEvent=OnSpawn\nEffect=Eff_RevealArea(Self,64,0)\n[Event:Shroud]\nEvent=OnSpawn\nEffect=Eff_ShroudArea(Self,64,Enemy)\n";
    let compiled = compile_ini("fog-32.ini", ini).unwrap();
    let symbols = &compiled.symbols;
    let houses = (0..32)
        .map(|house| HouseSetup {
            side: 0,
            alliance: if house == 1 { 0 } else { house },
        })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map(64)).unwrap();
    for house in 0..32 {
        sim.step(&[spawn(symbols, "Scout", house, 0, 0)]).unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Despawn { entity }]).unwrap();
    }
    for y in -64..=64 {
        for x in -64..=64 {
            let expected = if x * x + y * y <= 64 * 64 {
                FogCell::Fog
            } else {
                FogCell::Unexplored
            };
            for house in 0..32 {
                assert_eq!(
                    sim.fog_at(HouseId(house), CellCoord { x, y }),
                    Some(expected),
                    "initial reveal: house {house}, cell {x},{y}"
                );
            }
        }
    }
    sim.step(&[spawn(symbols, "Jammer", 0, 0, 0)]).unwrap();
    assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
    for y in -64..=64 {
        for x in -64..=64 {
            let cell = CellCoord { x, y };
            let inside = x * x + y * y <= 64 * 64;
            for house in 0..32 {
                let expected = if inside && house < 2 {
                    FogCell::Fog
                } else {
                    FogCell::Unexplored
                };
                assert_eq!(
                    sim.fog_at(HouseId(house), cell),
                    Some(expected),
                    "house {house}, cell {x},{y}"
                );
            }
        }
    }
}

#[test]
fn radar_condition_tracks_own_tower_and_power_across_birth_and_death() {
    let ini = "[FogOfWar]\nEnabled=no\nRadarCondition=RadarReady\n[Tag:RadarTower]\n[Counter:Power]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Condition:HasRadar]\nOp=Cond_OwnerHasEntityWithTag(RadarTower)\n[Condition:Powered]\nOp=Cond_ValueGTE(Counter(OwnerHouse,Power),1)\n[Condition:RadarReady]\nAll=HasRadar,Powered\n[Entity:Tower]\nTags=RadarTower\n";
    let compiled = compile_ini("fog-radar.ini", ini).unwrap();
    let symbols = &compiled.symbols;
    let power = symbols.counter("Power").unwrap();
    let mut sim = Sim::try_new(compiled.rules, 2).unwrap();
    let power_change = |house, delta| Command::AddCounter {
        target: ScopeTarget::House(HouseId(house)),
        counter: power,
        delta,
    };
    assert!(!sim.radar_enabled(HouseId(0)));
    sim.step(&[
        power_change(0, 1),
        power_change(1, 1),
        spawn(symbols, "Tower", 1, 0, 0),
    ])
    .unwrap();
    assert!(
        !sim.radar_enabled(HouseId(0)),
        "another house's tower must not count"
    );
    assert!(sim.radar_enabled(HouseId(1)));
    sim.step(&[spawn(symbols, "Tower", 0, 1, 0)]).unwrap();
    let own_tower = sim.entities().last().unwrap();
    assert!(sim.radar_enabled(HouseId(0)));
    sim.step(&[power_change(0, -1)]).unwrap();
    assert!(!sim.radar_enabled(HouseId(0)));
    assert!(sim.radar_enabled(HouseId(1)));
    sim.step(&[power_change(0, 1)]).unwrap();
    assert!(sim.radar_enabled(HouseId(0)));
    sim.step(&[Command::Despawn { entity: own_tower }]).unwrap();
    assert!(
        !sim.radar_enabled(HouseId(0)),
        "losing the last own tower disables radar"
    );
    assert!(sim.radar_enabled(HouseId(1)));
}
