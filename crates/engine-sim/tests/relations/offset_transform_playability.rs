// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, Position, ScopeTarget, Sim, StepError,
};

const INI: &str = "\
[Counter:Morph]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Hurt]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:Vehicle]\nVitality.MaxHP=100\nFootprint=Rect(2,1)\nCounters=Morph,Hurt\nEvents=Deploy,Damage\n\
[Entity:Yard]\nVitality.MaxHP=200\nFootprint=Rect(2,2)\n\
[Entity:Probe]\n\
[Event:Deploy]\nEvent=OnCounterChanged(Morph)\nEffect=Eff_TransformEntity(Self,Yard,Offset=0,1,Inherit=HealthRatio)\n\
[Event:Damage]\nEvent=OnCounterChanged(Hurt)\nEffect=Eff_DealDamage(Self,50)\n";

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn map() -> StaticMap {
    StaticMap::from_cells_with_playability(
        (0..6)
            .flat_map(|y| {
                (0..6).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            height: 0,
                            ramp: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                        (x, y) != (3, 3),
                    )
                })
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn offset_transform_rejects_footprint_with_one_retained_nonplayable_cell() {
    // A rejected spawn halts the sim, so independently probe both source cells.
    for probe_x in [2, 3] {
        let compiled = compile_ini("offset-playability.ini", INI).unwrap();
        let symbols = compiled.symbols;
        let map = map();
        assert_eq!(map.is_playable(cell(2, 2)), Some(true));
        assert_eq!(map.is_playable(cell(3, 3)), Some(false));
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(map),
        )
        .unwrap();
        sim.step(&[Command::Spawn {
            template: symbols.template("Vehicle").unwrap(),
            house: HouseId(0),
            position: position(2, 1),
        }])
        .unwrap();
        let old = sim.entities().next().unwrap();
        for counter in ["Hurt", "Morph"] {
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::Entity(old),
                counter: symbols.counter(counter).unwrap(),
                delta: 1,
            }])
            .unwrap();
        }
        assert!(sim.is_alive(old));
        assert_eq!(sim.template(old), symbols.template("Vehicle"));
        assert_eq!(sim.health(old), Some((50, 100)));
        assert_eq!(sim.position(old), Some(position(2, 1)));
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::InvalidTopology)
        );
        assert!(
            matches!(
                sim.step(&[Command::Spawn {
                    template: symbols.template("Probe").unwrap(),
                    house: HouseId(0),
                    position: position(probe_x, 1),
                }]),
                Err(StepError::InvalidPosition)
            ),
            "source footprint cell {probe_x} was released"
        );
        assert!(sim.is_alive(old));
        assert_eq!(sim.health(old), Some((50, 100)));
    }
}

#[test]
fn zero_offset_retains_existing_outside_footprint_behavior() {
    let compiled =
        compile_ini("zero-offset.ini", &INI.replace("Offset=0,1", "Offset=0,0")).unwrap();
    let symbols = compiled.symbols;
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map()),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: symbols.template("Vehicle").unwrap(),
        house: HouseId(0),
        position: position(2, 2),
    }])
    .unwrap();
    let old = sim.entities().next().unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(old),
        counter: symbols.counter("Morph").unwrap(),
        delta: 1,
    }])
    .unwrap();
    assert!(!sim.is_alive(old));
    assert!(
        sim.entities()
            .any(|id| sim.template(id) == symbols.template("Yard"))
    );
}
