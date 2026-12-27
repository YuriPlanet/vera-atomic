// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, DiagnosticKind, FogCell, HouseId, HouseSetup, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (-2..=2)
                .flat_map(|y| {
                    (-2..=2).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn make_sim(ini: &str) -> (Sim, engine_schema::Symbols) {
    let compiled = compile_ini("fog-events.ini", ini).unwrap();
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    (
        Sim::try_new_on_map(compiled.rules, houses, map()).unwrap(),
        compiled.symbols,
    )
}

fn spawn(sim: &mut Sim, symbols: &engine_schema::Symbols) {
    sim.step(&[Command::Spawn {
        template: symbols.template("Observer").unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
}

#[test]
fn same_bucket_shroud_then_reveal_is_independent_of_order_and_names() {
    for (first, second) in [
        ("Eff_RevealArea(Self,0,0)", "Eff_ShroudArea(Self,0,Self)"),
        ("Eff_ShroudArea(Self,0,Self)", "Eff_RevealArea(Self,0,0)"),
    ] {
        for (a, b) in [("A", "Z"), ("Z", "A")] {
            let ini = format!(
                "[FogOfWar]\nEnabled=yes\nShareAllianceVision=no\n[Entity:Observer]\nEvents={a},{b}\n[Event:{a}]\nEvent=OnSpawn\nEffect={first}\n[Event:{b}]\nEvent=OnSpawn\nEffect={second}\n"
            );
            let (mut sim, symbols) = make_sim(&ini);
            spawn(&mut sim, &symbols);
            assert_eq!(
                sim.fog_at(HouseId(0), CellCoord { x: 0, y: 0 }),
                Some(FogCell::Fog)
            );
            assert_eq!(
                sim.fog_at(HouseId(1), CellCoord { x: 0, y: 0 }),
                Some(FogCell::Unexplored)
            );
        }
    }
}

#[test]
fn temporary_reveal_expires_to_explored() {
    let ini = "[FogOfWar]\nEnabled=yes\nShareAllianceVision=no\n[Entity:Observer]\nEvents=Reveal\n[Event:Reveal]\nEvent=OnSpawn\nEffect=Eff_RevealArea(Self,1,2)\n";
    let (mut sim, symbols) = make_sim(ini);
    spawn(&mut sim, &symbols);
    assert_eq!(
        sim.fog_at(HouseId(0), CellCoord { x: 0, y: 0 }),
        Some(FogCell::Visible)
    );
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.fog_at(HouseId(0), CellCoord { x: 0, y: 0 }),
        Some(FogCell::Fog)
    );
}

#[test]
fn fog_work_exhaustion_rolls_back_other_writes_in_bucket() {
    let ini = "[FogOfWar]\nEnabled=yes\n[Counter:Mark]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Entity:Observer]\nCounters=Mark\nEvents=Reveal\n[Event:Reveal]\nEvent=OnSpawn\nEffect=Eff_AddCounter(Self,Mark,1),Eff_RevealArea(Self,60,1),Eff_RevealArea(Self,61,1),Eff_RevealArea(Self,62,1),Eff_RevealArea(Self,63,1),Eff_RevealArea(Self,64,1)\n";
    let (mut sim, symbols) = make_sim(ini);
    spawn(&mut sim, &symbols);
    let entity = sim.entities().next().unwrap();
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(entity),
            symbols.counter("Mark").unwrap()
        ),
        Some(0)
    );
    assert_eq!(
        sim.fog_at(HouseId(0), CellCoord { x: 0, y: 0 }),
        Some(FogCell::Unexplored)
    );
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::FogWorkLimit)
    );
}

#[test]
fn radar_condition_is_house_scoped_even_with_fog_disabled() {
    let ini = "[FogOfWar]\nEnabled=no\nRadarCondition=Radar\n[Counter:Power]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Condition:Radar]\nOp=Cond_ValueGTE(Counter(OwnerHouse,Power),1)\n";
    let compiled = compile_ini("radar.ini", ini).unwrap();
    let power = compiled.symbols.counter("Power").unwrap();
    let mut sim = Sim::try_new(compiled.rules, 2).unwrap();
    assert!(!sim.radar_enabled(HouseId(0)));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: power,
        delta: 1,
    }])
    .unwrap();
    assert!(sim.radar_enabled(HouseId(0)));
    assert!(!sim.radar_enabled(HouseId(1)));
    assert!(!sim.radar_enabled(HouseId(99)));
}

#[test]
fn enemy_shroud_does_not_clear_self_or_ally() {
    let ini = "[FogOfWar]\nEnabled=yes\nShareAllianceVision=no\n[Entity:Scout]\nEvents=Reveal\n[Entity:Observer]\nEvents=Shroud\n[Event:Reveal]\nEvent=OnSpawn\nEffect=Eff_RevealArea(Self,2,0)\n[Event:Shroud]\nEvent=OnSpawn\nEffect=Eff_ShroudArea(Self,0,Enemy)\n";
    let compiled = compile_ini("fog-relations.ini", ini).unwrap();
    let scout = compiled.symbols.template("Scout").unwrap();
    let observer = compiled.symbols.template("Observer").unwrap();
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map()).unwrap();
    for house in 0..3 {
        sim.step(&[Command::Spawn {
            template: scout,
            house: HouseId(house),
            position: Position {
                x: SimFixed::from_bits((i64::from(house) - 1) * (1_i64 << 32) + (1 << 31)),
                y: SimFixed::from_bits((1_i64 << 32) + (1 << 31)),
            },
        }])
        .unwrap();
    }
    sim.step(&[Command::Spawn {
        template: observer,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let cell = CellCoord { x: 0, y: 0 };
    assert_eq!(sim.fog_at(HouseId(0), cell), Some(FogCell::Fog));
    assert_eq!(sim.fog_at(HouseId(1), cell), Some(FogCell::Fog));
    assert_eq!(sim.fog_at(HouseId(2), cell), Some(FogCell::Unexplored));
}

#[test]
fn unsupported_radar_and_neutral_relation_are_rejected_at_sim_init() {
    let radar = compile_ini(
        "radar.ini",
        "[FogOfWar]\nRadarCondition=Bad\n[Condition:Bad]\nOp=Cond_EntityAlive(Self)\n",
    )
    .unwrap();
    let error = match Sim::try_new(radar.rules, 1) {
        Ok(_) => panic!("entity condition has no house subject"),
        Err(error) => error,
    };
    assert!(format!("{error}").contains("FogOfWar"));
    assert!(format!("{error}").contains("ConditionId"));
    let neutral = compile_ini("fog.ini", "[FogOfWar]\nEnabled=yes\n[Entity:Observer]\nEvents=Shroud\n[Event:Shroud]\nEvent=OnSpawn\nEffect=Eff_ShroudArea(Self,0,Neutral)\n").unwrap();
    assert!(
        Sim::try_new_on_map(
            neutral.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0
            }],
            map()
        )
        .is_err()
    );
    let disabled = compile_ini("default.ini", "").unwrap();
    assert!(
        Sim::try_new(disabled.rules, 1)
            .unwrap()
            .radar_enabled(HouseId(0))
    );
}
