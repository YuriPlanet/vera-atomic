// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const RULES: &str = "\
[Tag:Hidden]\n[Tag:Detector]\n\
[Entity:Cloaked]\nVitality.MaxHP=100\nTags=Hidden\n\
Visibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n\
[Entity:Visible]\nVitality.MaxHP=100\n\
[Entity:Shooter]\nAbilities=Fire\n\
[SearchArea:Range]\nRadius=12\n\
[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nCooldown=10\nEffects=Eff_DealDamage(Target,10)\n";

const SENSOR: &str = "\
[Entity:Sensor]\nVisibility.DetectorArea=Detection\nEvents=Activate\n\
[Event:Activate]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Detector,true)\n\
[SearchArea:Detection]\nRadius=2\n";

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..160)
                .flat_map(|y| {
                    (0..160).map(move |x| {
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

fn find(sim: &Sim, symbols: &Symbols, name: &str) -> EntityId {
    sim.entities()
        .find(|&id| sim.template(id) == symbols.template(name))
        .unwrap()
}

#[test]
fn hidden_candidates_do_not_exhaust_small_battle_auto_fire_budget() {
    for with_sensor in [false, true] {
        let input = if with_sensor {
            format!("{RULES}{SENSOR}")
        } else {
            RULES.to_owned()
        };
        let compiled = compile_ini("visibility-budget.ini", &input).unwrap();
        let houses = (0..2)
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect();
        let mut sim = Sim::try_new_on_map(compiled.rules, houses, map()).unwrap();
        let symbols = &compiled.symbols;
        let mut commands = vec![spawn(symbols, "Shooter", 0, 80, 80)];
        for y in 81..=83 {
            for x in 78..=80 {
                commands.push(spawn(symbols, "Cloaked", 1, x, y));
            }
        }
        commands.push(spawn(symbols, "Visible", 1, 84, 80));
        if with_sensor {
            commands.push(spawn(symbols, "Sensor", 0, 110, 110));
        }
        sim.step(&commands).unwrap();
        let visible = find(&sim, symbols, "Visible");
        assert_eq!(sim.health(visible), Some((90, 100)));
        assert!(
            sim.weapon_diagnostics().is_empty(),
            "{:?}",
            sim.weapon_diagnostics()
        );
        if !with_sensor {
            let mut budget = 0;
            assert_eq!(
                sim.visible_to(HouseId(0), find(&sim, symbols, "Cloaked"), &mut budget),
                Ok(false)
            );
        }
    }
}

#[test]
fn runtime_detector_tags_and_radius_boundary_remain_effective() {
    let compiled = compile_ini("visibility-budget.ini", &format!("{RULES}{SENSOR}")).unwrap();
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map()).unwrap();
    let symbols = &compiled.symbols;
    sim.step(&[
        spawn(symbols, "Sensor", 0, 80, 80),
        spawn(symbols, "Cloaked", 1, 82, 80),
        spawn(symbols, "Cloaked", 1, 83, 80),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.visible_to(HouseId(0), ids[1], &mut 64), Ok(true));
    assert_eq!(sim.visible_to(HouseId(0), ids[2], &mut 64), Ok(false));
}
