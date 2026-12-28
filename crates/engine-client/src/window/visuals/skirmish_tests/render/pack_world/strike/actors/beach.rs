// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! XMP03T4, TEMPERATE. src/infantry.cpp and src/unit.cpp::Can_Enter_Cell
//! consult each mover's speed column. InfantryClass::Do_Action uses Swim on
//! both Beach and Water off a bridge (SealSequence and TanyaSequence).
use super::*;
use engine_schema::{LandType, SurfaceMask};

const INLAND: CellCoord = cell(61, 48);
const DRY: CellCoord = cell(62, 48);
const BEACH: CellCoord = cell(63, 48);
const WATER: CellCoord = cell(64, 48);
const SEA: CellCoord = cell(65, 48);

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_beach_round_trip_uses_each_movers_surface_and_swim_pose() {
    let mut w = surfaces::coast_view();
    w.host.enable_presentation();
    let map = w.host.map();
    for (at, land) in [
        (INLAND, LandType::Rough),
        (DRY, LandType::Rough),
        (BEACH, LandType::Beach),
        (WATER, LandType::Water),
        (SEA, LandType::Water),
    ] {
        let tile = map.cell(at).unwrap();
        assert_eq!(map.is_playable(at), Some(true));
        assert_eq!(
            (tile.land_type, tile.height, tile.ramp, tile.blocked),
            (land as u8, 8, 0, false),
            "{at:?}"
        );
    }
    let coast = map.cell(BEACH).unwrap();
    let both = SurfaceMask::GROUND.0 | SurfaceMask::WATER.0;
    assert!(!coast.allows_surface(both));
    assert!(coast.allows_surface(SurfaceMask::BEACH.0));
    for name in ["GHOST", "TANY", "LCRF", "E1", "MTNK"] {
        let amphibious = !matches!(name, "E1" | "MTNK");
        let template = w.host.symbols().template(name).unwrap();
        assert_eq!(
            engine_sim::template_terrain_allows_cell(w.host.rules(), template, coast, false),
            amphibious,
            "{name} beach admission"
        );
        let from = if amphibious { DRY } else { INLAND };
        let offset = [from.x - w.anchor.x, from.y - w.anchor.y];
        let unit = beams::spawn(&mut w, name, PLAYER, offset);
        if amphibious {
            travel(&mut w, name, unit, &[DRY, BEACH, WATER, SEA]);
            travel(&mut w, name, unit, &[SEA, WATER, BEACH, DRY]);
        } else {
            // First prove that this unit accepts an ordinary move on rough ground.
            travel(&mut w, name, unit, &[INLAND, DRY]);
            denied(&mut w, name, unit);
        }
        w.host.step(&[Command::Despawn { entity: unit }]).unwrap();
    }
}

fn order(unit: EntityId, target: CellCoord) -> Command {
    Command::Move {
        house: PLAYER,
        entities: vec![unit],
        target,
        append: false,
    }
}

fn travel(w: &mut World, name: &str, unit: EntityId, lane: &[CellCoord]) {
    let target = *lane.last().unwrap();
    let commands = [order(unit, target)];
    let swimmer = matches!(name, "GHOST" | "TANY");
    let mut wet = [false; 2];
    let mut index = 0;
    let arrivals = w.host.sim().movement_status(unit).unwrap().arrivals;
    assert_eq!(w.host.sim().position(unit).unwrap().cell_floor(), lane[0]);
    for tick in 0..200 {
        let before = w.host.sim().position(unit).unwrap();
        w.host
            .step(if tick == 0 { &commands } else { &[] })
            .unwrap();
        let pose = w.host.sim().spatial_pose(unit).unwrap();
        let at = pose.position.cell_floor();
        assert_eq!(pose.surface_id, 0, "{name} detoured over a bridge");
        if at != lane[index] {
            index += 1;
            assert_eq!(
                lane.get(index),
                Some(&at),
                "{name} left lane {lane:?} at {tick}"
            );
        }
        // Sample only a consecutive pair in each medium. A first sighting
        // alone cannot establish movement or justify a swimming strip.
        if swimmer && (at == BEACH || at == WATER) {
            let observed = &mut wet[usize::from(at == WATER)];
            if !*observed {
                let previous = w.frame.frame;
                inspect(w);
                if w.frame.frame == previous + 1
                    && before != pose.position
                    && before.cell_floor() == at
                {
                    assert!(shows(w, unit, "Swim"), "{name} at {at:?}, tick {tick}");
                    assert!(!shows(w, unit, "Walk"));
                    *observed = true;
                }
            }
        }
        let status = w.host.sim().movement_status(unit).unwrap();
        if status.ready {
            assert_eq!(
                (index + 1, at, status.arrivals),
                (lane.len(), target, arrivals + 1),
                "{name} stopped early on {lane:?}"
            );
            if swimmer {
                assert_eq!(wet, [true, true], "{name} missing beach or water sample");
                inspect(w);
                w.host.step(&[]).unwrap();
                inspect(w);
                let idle = if target == SEA { "Tread" } else { "Ready" };
                assert!(shows(w, unit, idle), "{name} expected {idle} at {at:?}");
            }
            return;
        }
    }
    panic!("{name} failed to finish {lane:?}");
}

fn denied(w: &mut World, name: &str, unit: EntityId) {
    let commands = [order(unit, BEACH)];
    for tick in 0..120 {
        w.host
            .step(if tick == 0 { &commands } else { &[] })
            .unwrap();
        let sim = w.host.sim();
        let at = sim.position(unit).unwrap().cell_floor();
        let state = sim.debug_movement(unit).unwrap();
        assert_ne!(at, BEACH, "{name} touched blocked beach");
        for lease in [state.occupied, state.reserved].into_iter().flatten() {
            let tile = w.host.map().cell(lease.cell).unwrap();
            assert_ne!(
                tile.land_type,
                LandType::Beach as u8,
                "{name} leased {lease:?}"
            );
        }
        if sim.movement_status(unit).unwrap().ready {
            return;
        }
    }
    panic!("{name} never settled after beach order");
}
