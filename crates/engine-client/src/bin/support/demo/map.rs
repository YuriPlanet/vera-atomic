// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn terrain_packet(map: &StaticMap) -> TerrainPacket {
    TerrainPacket {
        cells: map
            .cells()
            .map(|(coord, terrain)| Cell {
                x: coord.x,
                y: coord.y,
                height: terrain.height,
                blocked: terrain.blocked,
            })
            .collect(),
    }
}

pub(super) fn center_coordinate(value: i32) -> SimFixed {
    SimFixed::from_bits((i64::from(value) << 32) + (1 << 31))
}

fn largest_component(map: &StaticMap) -> Vec<CellCoord> {
    let mut unvisited: BTreeSet<_> = map
        .cells()
        .filter(|(_, cell)| !cell.blocked)
        .map(|(coord, _)| coord)
        .collect();
    let mut largest = Vec::new();
    while let Some(first) = unvisited.pop_first() {
        let mut component = vec![first];
        let mut queue = VecDeque::from([first]);
        while let Some(current) = queue.pop_front() {
            for (dx, dy) in NEIGHBORS {
                let (Some(x), Some(y)) = (current.x.checked_add(dx), current.y.checked_add(dy))
                else {
                    continue;
                };
                let next = CellCoord { x, y };
                if map.can_cross(current, next) && unvisited.remove(&next) {
                    component.push(next);
                    queue.push_back(next);
                }
            }
        }
        if component.len() > largest.len() {
            largest = component;
        }
    }
    largest
}

type DemoLayout = (Vec<CellCoord>, [(i32, i32); 3]);

pub(super) fn layout(map: &StaticMap, count: usize) -> Result<DemoLayout, io::Error> {
    let mut cells = largest_component(map);
    if cells.len() < count {
        return Err(io::Error::other(format!(
            "largest walkable component has {} cells, need {count}",
            cells.len()
        )));
    }
    let (sum_x, sum_y) = cells.iter().fold((0i64, 0i64), |(x, y), cell| {
        (x + i64::from(cell.x), y + i64::from(cell.y))
    });
    let cx = sum_x / cells.len() as i64;
    let cy = sum_y / cells.len() as i64;
    let nearest = |x: i64, y: i64| {
        cells
            .iter()
            .min_by_key(|c| {
                (
                    i64::from(c.x).abs_diff(x) + i64::from(c.y).abs_diff(y),
                    c.y,
                    c.x,
                )
            })
            .map(|c| (c.x, c.y))
            .expect("non-empty walkable component")
    };
    let [a, b, c] = [
        nearest(cx + 6, cy),
        nearest(cx + 6, cy + 6),
        nearest(cx, cy + 6),
    ];
    if a == b || b == c || a == c {
        return Err(io::Error::other(
            "walkable region cannot fit three distinct demo waypoints",
        ));
    }
    let mut parities = [0; 4];
    let parity = |c: &CellCoord| (c.x.rem_euclid(2) + 2 * c.y.rem_euclid(2)) as usize;
    for cell in &cells {
        parities[parity(cell)] += 1;
    }
    if let Some(index) = parities.iter().position(|&available| available >= count) {
        cells.retain(|cell| parity(cell) == index);
    }
    cells.sort_by_key(|c| {
        (
            i64::from(c.x).abs_diff(cx) + i64::from(c.y).abs_diff(cy),
            c.y,
            c.x,
        )
    });
    cells.truncate(count);
    // Allocation order gives the input layer a stable handle order.
    cells.sort_by_key(|c| (c.y, c.x));
    Ok((cells, [a, b, c]))
}
