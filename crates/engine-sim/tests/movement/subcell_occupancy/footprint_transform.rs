// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_sim::{Command, HouseId, ScopeTarget};

use super::common::{cell, setup_with, spawn};

#[test]
fn multicell_transform_replaces_the_entity_and_commits_the_exact_new_footprint() {
    let ini = include_str!("footprint_transform.ini");
    for (before, after, occupied, released) in [
        (
            "FootBeforeSame",
            "FootAfterSame",
            &[(6, 5), (7, 5), (6, 6), (7, 6)][..],
            &[][..],
        ),
        (
            "FootBeforePartial",
            "FootAfterPartial",
            &[(6, 5), (7, 5), (8, 5)][..],
            &[(6, 6), (7, 6)][..],
        ),
    ] {
        for ((x, y), should_spawn) in occupied
            .iter()
            .copied()
            .map(|at| (at, false))
            .chain(released.iter().copied().map(|at| (at, true)))
        {
            // A rejected trusted Spawn halts a sim, so every probe starts a new game.
            let (mut sim, symbols) = setup_with(ini, false);
            let old = spawn(&mut sim, &symbols, before, 0, cell(6, 5)).unwrap();
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::Entity(old),
                counter: symbols.counter("FootTransform").unwrap(),
                delta: 1,
            }])
            .unwrap();
            assert!(!sim.is_alive(old), "{before}: old generation still alive");
            let replacement = sim
                .entities()
                .find(|&id| sim.template(id) == symbols.template(after))
                .expect("transform did not create the replacement");
            assert_ne!(replacement, old, "transform reused the old live handle");
            assert_eq!(sim.owner(replacement), Some(HouseId(0)));
            assert_eq!(sim.position(replacement).unwrap().cell_floor(), cell(6, 5));
            let new_entity = spawn(&mut sim, &symbols, "Five", 0, cell(x, y));
            assert_eq!(
                new_entity.is_some(),
                should_spawn,
                "{after}: unexpected occupancy at ({x},{y})"
            );
            if let Some(id) = new_entity {
                assert_eq!(sim.ground_subcell(id).unwrap().0, cell(x, y));
            }
            assert!(!sim.is_alive(old));
            assert!(sim.is_alive(replacement));
        }
    }
}

const OFFSET_INI: &str = "\
[Counter:OffsetMorph]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:OffsetHurt]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:OffsetVehicle]\nVitality.MaxHP=100\nCounters=OffsetMorph,OffsetHurt\nEvents=OffsetDeploy,OffsetDamage\n\
[Entity:OffsetYard]\nVitality.MaxHP=200\nFootprint=Rect(4,4)\nCounters=OffsetMorph\nEvents=OffsetUndeploy\n\
[Event:OffsetDamage]\nEvent=OnCounterChanged(OffsetHurt)\nEffect=Eff_DealDamage(Self,50)\n\
[Event:OffsetDeploy]\nEvent=OnCounterChanged(OffsetMorph)\nEffect=Eff_TransformEntity(Self,OffsetYard,Inherit=HealthRatio,Offset=-1,-1)\n\
[Event:OffsetUndeploy]\nEvent=OnCounterChanged(OffsetMorph)\nEffect=Eff_TransformEntity(Self,OffsetVehicle,Offset=1,1,Inherit=HealthRatio)\n";

fn morph(sim: &mut engine_sim::Sim, symbols: &engine_schema::Symbols, old: engine_sim::EntityId) {
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(old),
        counter: symbols.counter("OffsetMorph").unwrap(),
        delta: 1,
    }])
    .unwrap();
}

fn hurt(sim: &mut engine_sim::Sim, symbols: &engine_schema::Symbols, old: engine_sim::EntityId) {
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(old),
        counter: symbols.counter("OffsetHurt").unwrap(),
        delta: 1,
    }])
    .unwrap();
}

#[test]
fn offset_transform_claims_full_footprint_and_returns_to_origin() {
    for y in 4..8 {
        for x in 5..9 {
            let (mut sim, symbols) = setup_with(OFFSET_INI, false);
            let vehicle = spawn(&mut sim, &symbols, "OffsetVehicle", 0, cell(6, 5)).unwrap();
            hurt(&mut sim, &symbols, vehicle);
            assert_eq!(sim.health(vehicle), Some((50, 100)));
            morph(&mut sim, &symbols, vehicle);
            assert!(!sim.is_alive(vehicle));
            let yard = sim
                .entities()
                .find(|&id| sim.template(id) == symbols.template("OffsetYard"))
                .unwrap();
            assert_eq!(sim.position(yard).unwrap().cell_floor(), cell(5, 4));
            assert_eq!(sim.health(yard), Some((100, 200)));
            assert!(
                spawn(&mut sim, &symbols, "Five", 0, cell(x, y)).is_none(),
                "({x},{y}) was not occupied"
            );
        }
    }
    let (mut sim, symbols) = setup_with(OFFSET_INI, false);
    let vehicle = spawn(&mut sim, &symbols, "OffsetVehicle", 0, cell(6, 5)).unwrap();
    hurt(&mut sim, &symbols, vehicle);
    morph(&mut sim, &symbols, vehicle);
    let yard = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("OffsetYard"))
        .unwrap();
    morph(&mut sim, &symbols, yard);
    let restored = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("OffsetVehicle"))
        .unwrap();
    assert_eq!(sim.position(restored).unwrap().cell_floor(), cell(6, 5));
    assert_eq!(sim.health(restored), Some((50, 100)));
}

#[test]
fn offset_transform_rejects_an_out_of_bounds_footprint_without_retiring_source() {
    let (mut sim, symbols) = setup_with(OFFSET_INI, false);
    let vehicle = spawn(&mut sim, &symbols, "OffsetVehicle", 0, cell(0, 0)).unwrap();
    hurt(&mut sim, &symbols, vehicle);
    morph(&mut sim, &symbols, vehicle);
    assert!(sim.is_alive(vehicle));
    assert_eq!(sim.position(vehicle).unwrap().cell_floor(), cell(0, 0));
    assert_eq!(sim.health(vehicle), Some((50, 100)));
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == engine_sim::DiagnosticKind::InvalidTopology)
    );
}
