// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[allow(dead_code)]
#[path = "../src/bin/support/retail.rs"]
mod retail;
use engine_map::CellCoord;
use retail::load_retail_map;
use std::collections::{BTreeSet, VecDeque};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 4 {
        return Err("usage: map_inspect ASSET_DIR MIX_FILE MAP_ENTRY".into());
    }
    let loaded = load_retail_map(std::path::Path::new(&args[1]), &args[2], &args[3])?;
    let map = &loaded.map;
    let mut seen = BTreeSet::new();
    let mut largest = 0usize;
    for (start, cell) in map.cells() {
        if cell.blocked || !seen.insert(start) {
            continue;
        }
        let mut q = VecDeque::from([start]);
        let mut count = 0;
        while let Some(c) = q.pop_front() {
            count += 1;
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let n = CellCoord {
                    x: c.x + dx,
                    y: c.y + dy,
                };
                if map.can_cross(c, n) && seen.insert(n) {
                    q.push_back(n)
                }
            }
        }
        largest = largest.max(count)
    }
    println!(
        "theater={} size={:?} local={:?} cells={} passable={} largest={} fingerprint={:016x}",
        loaded.header.theater,
        loaded.header.size,
        loaded.header.local_size,
        map.cells().count(),
        map.cells().filter(|(_, c)| !c.blocked).count(),
        largest,
        map.fingerprint()
    );
    Ok(())
}
