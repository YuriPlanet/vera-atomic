// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Five distinct ground leases in each occupied cell at the live entity limit.
use super::{FRAMES, MAX_ENTITIES, MAX_PLAYERS, PER_HOUSE, offset, spawn, write_hashes};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::{SubCellSlots, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::{error::Error, io, path::Path, sync::Arc, time::Instant};

// This fixture measures exact slot reuse. One idle-ally surcharge must exceed
// the detour around all 25 columns, or chain scatter can move the successor
// before the reclaim command. Keep uncommanded units on their original slots.
const RULES: &str = "[Pathfinding]\nIdleAllyCost=100\n\
                     [Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.78125\n\
                     [Entity:Unit]\nLocomotor=Walk\nSubCellSlots=5\n";
const SLOTS: usize = 5;
const GROUPS_PER_HOUSE: usize = PER_HOUSE / SLOTS;

struct Outcome {
    hashes: Vec<u64>,
    times: Vec<u128>,
    map_hash: u64,
    rules_hash: u64,
}

fn battlefield(houses: usize, groups: usize, frames: usize) -> Result<Outcome, Box<dyn Error>> {
    assert!(groups >= 2);
    let compiled = compile_ini("scale-subcell.ini", RULES)
        .map_err(|errors| io::Error::other(format!("subcell rules: {errors:?}")))?;
    let unit = compiled.symbols.template("Unit").expect("declared unit");
    let rules_hash = compiled.rules.fingerprint();
    let map = Arc::new(StaticMap::from_cells(
        (-128..128)
            .flat_map(|y| {
                (-128..128).map(move |x| {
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
    )?);
    let setups = (0..houses)
        .map(|house| HouseSetup {
            side: (house % 2) as u32,
            alliance: house as u32,
        })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules, setups, Arc::clone(&map))
        .map_err(|error| io::Error::other(format!("subcell initialization: {error:?}")))?;
    let mut setup = Vec::with_capacity(houses * groups * SLOTS);
    for house in 0..houses {
        for group in 0..groups {
            let cell = offset(house, (group % 25) as i32, 2 + (group / 25) as i32);
            for _ in 0..SLOTS {
                setup.push(spawn(unit, house, cell));
            }
        }
    }
    sim.step(&setup)
        .map_err(|error| io::Error::other(format!("subcell setup: {error:?}")))?;
    let mut members = vec![vec![Vec::<(EntityId, Position, u8)>::new(); groups]; houses];
    for entity in sim.entities() {
        let house = sim.owner(entity).expect("live owner").0 as usize;
        let position = sim.position(entity).expect("ground position");
        let (cell, slot, capacity) = sim.ground_subcell(entity).expect("ground lease");
        assert_eq!(capacity, SubCellSlots::Five);
        assert_eq!(position.cell_floor(), cell);
        let origin = offset(house, 0, 0);
        let (x, y) = (cell.x - origin.x, cell.y - origin.y - 2);
        assert!((0..25).contains(&x) && y >= 0);
        let group = y as usize * 25 + x as usize;
        assert!(group < groups);
        members[house][group].push((entity, position, slot));
    }
    for rows in &members {
        for group in rows {
            assert_eq!(group.len(), SLOTS);
            for (index, &(_, position, slot)) in group.iter().enumerate() {
                assert!(usize::from(slot) < SLOTS);
                assert!(
                    !group[..index]
                        .iter()
                        .any(|&(_, p, s)| p == position || s == slot)
                );
            }
        }
    }
    let orders: Vec<_> = members
        .iter()
        .enumerate()
        .map(|(house, row)| Command::Move {
            house: HouseId(house as u32),
            entities: vec![row[0][0].0],
            target: offset(house, 0, 12),
            append: false,
        })
        .collect();
    let mut hashes = Vec::with_capacity(frames);
    let mut times = Vec::with_capacity(frames);
    let mut reclaim_sent = vec![false; houses];
    for frame in 1..=frames {
        let mut commands = if frame == 1 {
            orders.clone()
        } else {
            Vec::new()
        };
        for (house, row) in members.iter().enumerate() {
            if !reclaim_sent[house]
                && sim
                    .ground_subcell(row[0][0].0)
                    .is_some_and(|(cell, _, _)| cell == offset(house, 0, 12))
                && sim
                    .movement_status(row[0][0].0)
                    .is_some_and(|status| status.arrivals > 0)
            {
                commands.push(Command::Move {
                    house: HouseId(house as u32),
                    entities: vec![row[1][0].0],
                    target: row[0][0].1.cell_floor(),
                    append: false,
                });
                reclaim_sent[house] = true;
            }
        }
        let start = Instant::now();
        sim.step(&commands)
            .map_err(|error| io::Error::other(format!("subcell frame {frame}: {error:?}")))?;
        times.push(start.elapsed().as_nanos());
        assert_eq!(sim.entities().count(), houses * groups * SLOTS);
        hashes.push(sim.state_hash());
    }
    for (house, rows) in members.iter().enumerate() {
        for (group_index, group) in rows.iter().enumerate() {
            for (index, &(entity, initial, slot)) in group.iter().enumerate() {
                let (cell, current_slot, capacity) =
                    sim.ground_subcell(entity).expect("live ground lease");
                assert_eq!(capacity, SubCellSlots::Five);
                if group_index == 0 && index == 0 {
                    assert_eq!(cell, offset(house, 0, 12));
                    assert_ne!(sim.position(entity), Some(initial));
                    assert!(
                        sim.movement_status(entity)
                            .is_some_and(|status| status.arrivals > 0)
                    );
                } else if group_index == 1 && index == 0 {
                    assert!(reclaim_sent[house]);
                    assert_eq!(cell, rows[0][0].1.cell_floor());
                    assert_eq!(current_slot, rows[0][0].2);
                    assert_eq!(sim.position(entity), Some(rows[0][0].1));
                    assert!(
                        sim.movement_status(entity)
                            .is_some_and(|status| status.arrivals > 0)
                    );
                } else {
                    assert_eq!(sim.position(entity), Some(initial));
                    assert_eq!(current_slot, slot);
                    assert_eq!(cell, initial.cell_floor());
                }
            }
        }
    }
    Ok(Outcome {
        hashes,
        times,
        map_hash: map.fingerprint(),
        rules_hash,
    })
}

pub(super) fn run(output: &Path) -> Result<(), Box<dyn Error>> {
    assert_eq!(
        GROUPS_PER_HOUSE * SLOTS * MAX_PLAYERS as usize,
        MAX_ENTITIES
    );
    let mut result = battlefield(MAX_PLAYERS as usize, GROUPS_PER_HOUSE, FRAMES)?;
    write_hashes(output, &result.hashes)?;
    result.times.sort_unstable();
    println!(
        "profile=subcell frames={FRAMES} players={MAX_PLAYERS} live={MAX_ENTITIES} groups={} slots={SLOTS} moved={} reclaimed={} map={:016x} rules={:016x} final_hash={:016x} step_p95_ns={}",
        GROUPS_PER_HOUSE * MAX_PLAYERS as usize,
        2 * MAX_PLAYERS,
        MAX_PLAYERS,
        result.map_hash,
        result.rules_hash,
        result.hashes[FRAMES - 1],
        result.times[(FRAMES * 95).div_ceil(100) - 1]
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_subcell_battlefield_keeps_and_releases_real_leases() {
        let outcome = battlefield(2, 2, 60).unwrap();
        assert_eq!(outcome.hashes.len(), 60);
    }

    #[test]
    fn full_rows_detour_without_displacing_the_slot_successor() {
        let outcome = battlefield(2, GROUPS_PER_HOUSE, 120).unwrap();
        assert_eq!(outcome.hashes.len(), 120);
    }
}
