// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A-group baseline scenarios using real pack and sandbox definitions.

use super::fixtures::*;
use super::harness::Harness;
use crate::*;
use engine_schema::Compilation;

// ---------------------------------------------------------------------------
// Scenarios
// ---------------------------------------------------------------------------

pub(super) fn htnk_straight(c: &Compilation) -> Vec<String> {
    let mut h = Harness::new(c, flat_map(32, 32), &InitialScene::default());
    h.step(&[spawn(&h.symbols, 0, "HTNK", 4, 16)]);
    let tank = h.only("HTNK");
    h.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![tank],
        target: CellCoord { x: 20, y: 16 },
        append: false,
    }]);
    h.idle(70);
    h.rows
}

pub(super) fn htnk_turn(c: &Compilation) -> Vec<String> {
    let mut h = Harness::new(c, flat_map(32, 32), &InitialScene::default());
    h.step(&[spawn(&h.symbols, 0, "HTNK", 6, 10)]);
    let tank = h.only("HTNK");
    h.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![tank],
        target: CellCoord { x: 16, y: 10 },
        append: false,
    }]);
    h.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![tank],
        target: CellCoord { x: 16, y: 24 },
        append: false,
    }]);
    h.idle(90);
    h.rows
}

pub(super) fn htnk_cannon_arc(c: &Compilation) -> Vec<String> {
    let mut h = Harness::new(c, flat_map(32, 32), &InitialScene::default());
    h.step(&[
        spawn(&h.symbols, 0, "HTNK", 8, 16),
        spawn(&h.symbols, 1, "GTNK", 13, 16),
    ]);
    h.idle(60);
    h.rows
}

pub(super) fn cmin_teleport(c: &Compilation) -> Vec<String> {
    // Refinery at (10,10) with the ore field at (14..18,12..15) mirrors the
    // real pack route cycle; ReturnShift teleports inside TransferRange=50.
    let mut scene = InitialScene::default();
    let ore = resource(&c.symbols, "OreField");
    for y in 12..=15 {
        scene.resources.push(InitialTileResource {
            cell: CellCoord { x: 14, y },
            resource: ore,
            amount: 12,
        });
    }
    let mut h = Harness::new(c, flat_map(32, 32), &scene);
    h.step(&[
        spawn(&h.symbols, 0, "GACNST", 6, 10),
        spawn(&h.symbols, 0, "GAREFN", 10, 10),
    ]);
    let refinery = h.only("GAREFN");
    let place = h.symbols.ability("PlaceBuilding").unwrap();
    h.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: refinery.into(),
        ability: place,
    }]);
    let cast = h.sim.cast_sessions(refinery)[0].id;
    h.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: crate::AbilityCaster::Entity(refinery),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 10, y: 10 }),
    }]);
    // Wait for placement and the free chrono miner produced by the refinery.
    let mut frames = 0;
    while h.ids("CMIN").is_empty() && frames < 120 {
        h.step(&[]);
        frames += 1;
    }
    assert!(
        !h.ids("CMIN").is_empty(),
        "refinery must deliver CMIN (diagnostics={:?})",
        h.sim.diagnostics()
    );
    let mut teleported = false;
    for _ in 0..900 {
        h.step(&[]);
        let cmin = h.ids("CMIN");
        if let Some(&cmin) = cmin.first()
            && h.sim.teleport_seq(cmin).unwrap_or(0) > 0
        {
            teleported = true;
            break;
        }
    }
    assert!(
        teleported,
        "CMIN must complete at least one return teleport"
    );
    h.idle(20);
    h.rows
}

pub(super) fn fixedwing_entry(c: &Compilation) -> Vec<String> {
    let mut h = Harness::new(c, flat_map(48, 32), &InitialScene::default());
    h.step(&[spawn(&h.symbols, 0, "ORCA", 4, 16)]);
    let plane = h.only("ORCA");
    h.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![plane],
        target: CellCoord { x: 30, y: 16 },
        append: false,
    }]);
    h.idle(110);
    h.rows
}

pub(super) fn flak_air_direct(c: &Compilation) -> Vec<String> {
    let mut h = Harness::new(c, flat_map(32, 32), &InitialScene::default());
    h.step(&[spawn(&h.symbols, 1, "JUMPJET", 15, 12)]);
    let jet = h.only("JUMPJET");
    h.step(&[Command::Patrol {
        house: HouseId(1),
        entities: vec![jet],
        points: vec![CellCoord { x: 17, y: 12 }, CellCoord { x: 16, y: 12 }],
        append: false,
    }]);
    h.idle(20);
    h.step(&[spawn(&h.symbols, 0, "HTK", 12, 12)]);
    h.idle(120);
    h.rows
}

pub(super) fn ifv_tracking(c: &Compilation) -> Vec<String> {
    let mut h = Harness::new(c, flat_map(32, 32), &InitialScene::default());
    h.step(&[
        spawn(&h.symbols, 0, "FV", 8, 12),
        spawn(&h.symbols, 1, "HTNK", 14, 12),
    ]);
    h.idle(80);
    h.rows
}

pub(super) fn sandbox_timed_arc(c: &Compilation) -> Vec<String> {
    let scene = InitialScene {
        replace_resource_cells: vec![resource(&c.symbols, "OreField")],
        ..InitialScene::default()
    };
    let mut h = Harness::new(c, flat_map(32, 32), &scene);
    h.step(&[
        spawn(&h.symbols, 0, "HeavyTank", 8, 8),
        spawn(&h.symbols, 1, "TargetVehicle", 11, 8),
    ]);
    h.idle(40);
    h.rows
}

pub(super) fn launcher(c: &Compilation, name: &str, x: i32) -> Vec<String> {
    let mut h = Harness::new(c, coast_map(40, 32), &InitialScene::default());
    h.step(&[spawn(&h.symbols, 0, name, x, 12)]);
    let host = h.only(name);
    h.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![host],
        target: AbilityTarget::Cell(CellCoord { x: x + 12, y: 12 }),
    }]);
    let frames = if name == "V3" { 560 } else { 340 };
    h.idle(frames);
    h.rows
}

pub(super) fn slot_reuse(c: &Compilation) -> Vec<String> {
    let mut h = Harness::new(c, flat_map(32, 32), &InitialScene::default());
    h.step(&[spawn(&h.symbols, 0, "HTNK", 4, 4)]);
    let first = h.only("HTNK");
    h.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![first],
        target: CellCoord { x: 10, y: 4 },
        append: false,
    }]);
    h.idle(4);
    h.step(&[Command::Despawn { entity: first }]);
    h.step(&[spawn(&h.symbols, 0, "HTNK", 8, 8)]);
    h.idle(6);
    h.rows
}
