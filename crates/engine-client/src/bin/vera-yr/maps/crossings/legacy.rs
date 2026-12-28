// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! OverlayData is a high bridge's frame or a low bridge's lane. Only an
//! unambiguous missing span warrants synthesizing disabled, repairable rows.
use super::*;
use std::collections::BTreeSet;

fn high_axis(id: u8) -> Option<bool> {
    match id {
        24 | 237 => Some(true),
        25 | 238 => Some(false),
        _ => None,
    }
}

fn low_axis(id: u8) -> Option<bool> {
    match id {
        74..=101 | 205..=232 => {
            Some(matches!(id, 74..=82 | 92..=95 | 100 | 205..=213 | 223..=226 | 231))
        }
        _ => None,
    }
}

fn low_restored(id: u8) -> Option<&'static str> {
    Some(match id {
        100 => "LOBRDG01",
        101 => "LOBRDG10",
        231 => "LOBRDB01",
        232 => "LOBRDB10",
        _ => return None,
    })
}

fn lanes(c: C, horizontal: bool) -> [C; 3] {
    [-1, 0, 1].map(|n| shift(c, !horizontal, n))
}

fn ground_rock(loaded: &LoadedMap, o: &OverlayRecord, registry: &audit::Registry) -> bool {
    // A missing TMP subtile also projects a blocked cell with ramp=0.
    // Only an actual flat subtile underneath a registered rock qualifies.
    let tiles = &loaded.visuals.cells;
    !o.wall
        && !o.tiberium
        && !o.crate_type
        && o.entity_selected.is_none()
        && o.name
            .as_deref()
            .is_some_and(|name| registry.ground_rock(o.id, name))
        && tiles
            .binary_search_by_key(&o.cell, |t| t.coord)
            .is_ok_and(|i| tiles[i].ramp == Some(0))
}

// src/map.cpp::Repair_High_Bridge_Span gives up when the run reaches 30.
const REPAIR_LIMIT: i32 = 30;

struct Gap<'a> {
    left: &'a OverlayRecord,
    horizontal: bool,
    distance: i32,
}

impl Gap<'_> {
    fn centers(&self) -> impl Iterator<Item = C> + '_ {
        (1..self.distance).map(|k| shift(self.left.cell, self.horizontal, k))
    }

    fn footprint(&self) -> impl Iterator<Item = C> + '_ {
        self.centers().flat_map(|c| lanes(c, self.horizontal))
    }

    fn fits(
        &self,
        map: &engine_map::StaticMap,
        occupied: &BTreeSet<C>,
        rocks: &BTreeSet<C>,
    ) -> bool {
        let Some(floor) = map.cell(self.left.cell) else {
            return false;
        };
        // The endpoints themselves can be on rock abutments. Never modify
        // the floor, span a cliff or authorize a missing cross section.
        for k in 0..=self.distance {
            let center = shift(self.left.cell, self.horizontal, k);
            for c in lanes(center, self.horizontal) {
                let Some(tile) = map.cell(c) else {
                    return false;
                };
                if map.is_playable(c) != Some(true)
                    || tile.ramp != 0
                    || tile.height != floor.height
                    || tile.land_type == 6
                {
                    return false;
                }
                if k == 0 || k == self.distance {
                    continue;
                }
                // src/cell.cpp::Is_Clear_To_Move separates BridgeFlag from the
                // ground flag. A registered rock on a side lane stays below.
                if occupied.contains(&c)
                    || tile.land_type == 5
                    || map.fixture_anchor(c)
                    || (c == center && rocks.contains(&c))
                    || (tile.blocked && !rocks.contains(&c))
                    || map.additional_surface_cells_at(c).next().is_some()
                {
                    return false;
                }
            }
        }
        true
    }

    fn repairable(&self, line: &BTreeMap<C, u8>) -> bool {
        let mut len = 1;
        for sign in [-1, 1] {
            let mut c = self.left.cell;
            loop {
                c = shift(c, self.horizontal, sign);
                if line.get(&c) != Some(&self.left.id) {
                    break;
                }
                len += 1;
                if len >= REPAIR_LIMIT {
                    return false;
                }
            }
        }
        true
    }
}

// src/map.cpp:4159–4216,4297–4357. Match nearest inward-facing ends
// in increasing map coordinates. A lone head still carries a live deck.
fn recover(
    loaded: &LoadedMap,
    links: &[SurfaceLink],
    registry: &audit::Registry,
    receipt: &mut Receipt,
) -> Vec<OverlayRecord> {
    let records = &loaded.objects.overlays;
    let mut heads = records
        .iter()
        .filter(|o| {
            matches!(
                (high_axis(o.id), o.data),
                (Some(true), Some(7 | 8)) | (Some(false), Some(16 | 17))
            )
        })
        .collect::<Vec<_>>();
    if heads.is_empty() {
        return Vec::new();
    }
    heads.sort_by_key(|o| {
        let horizontal = high_axis(o.id).unwrap();
        (
            horizontal,
            if horizontal {
                (o.cell.y, o.cell.x)
            } else {
                (o.cell.x, o.cell.y)
            },
        )
    });
    let mut occupied = BTreeSet::new();
    let mut rocks = BTreeSet::new();
    let mut line = BTreeMap::new();
    for o in records {
        if let Some(horizontal) = high_axis(o.id) {
            line.insert(o.cell, o.id);
            occupied.extend(lanes(o.cell, horizontal));
        } else if let Some(horizontal) = low_axis(o.id).filter(|_| o.data == Some(1)) {
            occupied.extend(lanes(o.cell, horizontal));
        } else if ground_rock(loaded, o, registry) {
            rocks.insert(o.cell);
        } else {
            occupied.insert(o.cell);
        }
    }
    occupied.extend(loaded.objects.structures.iter().map(|s| s.cell));
    occupied.extend(loaded.objects.terrain.iter().map(|s| s.cell));
    occupied.extend(links.iter().flat_map(|l| [l.from.cell, l.to.cell]));

    let mut candidates = Vec::new();
    let mut claimed = BTreeSet::new();
    let mut ambiguous = BTreeSet::new();
    for pair in heads.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let horizontal = high_axis(a.id).unwrap();
        if a.id != b.id
            || a.name.as_deref().is_none_or(str::is_empty)
            || a.name != b.name
            || (a.data, b.data)
                != if horizontal {
                    (Some(8), Some(7))
                } else {
                    (Some(16), Some(17))
                }
        {
            continue;
        }
        let distance = if horizontal {
            b.cell.x - a.cell.x
        } else {
            b.cell.y - a.cell.y
        };
        if !(2..REPAIR_LIMIT).contains(&distance) || shift(a.cell, horizontal, distance) != b.cell {
            continue;
        }
        let gap = Gap {
            left: a,
            horizontal,
            distance,
        };
        if gap.fits(&loaded.map, &occupied, &rocks) {
            for c in gap.footprint() {
                if !claimed.insert(c) {
                    ambiguous.insert(c);
                }
            }
            candidates.push(gap);
        }
    }

    let mut recovered = Vec::new();
    let mut unmatched = heads.len();
    candidates.retain(|gap| !gap.footprint().any(|c| ambiguous.contains(&c)));
    for gap in &candidates {
        for c in gap.centers() {
            line.insert(c, gap.left.id);
        }
    }
    for gap in candidates {
        if !gap.repairable(&line) {
            continue;
        }
        unmatched -= 2;
        recovered.extend(gap.centers().map(|cell| OverlayRecord {
            cell,
            data: Some(if gap.horizontal { 0 } else { 9 }),
            ..gap.left.clone()
        }));
    }
    if unmatched > 0 {
        receipt.warnings.insert(
            "high bridge ends without an unambiguous repair span".into(),
            unmatched,
        );
    }
    recovered
}

pub(super) fn project(
    routes: &mut Routes,
    loaded: &mut LoadedMap,
    registry: &audit::Registry,
    receipt: &mut Receipt,
) -> Result<u16> {
    let mut recovered = recover(loaded, &routes.links, registry, receipt);
    let records = &mut loaded.objects.overlays;
    let mut low_gaps = BTreeMap::new();
    let mut rows = Vec::new();
    for (o, missing) in records
        .iter_mut()
        .map(|o| (o, false))
        .chain(recovered.iter_mut().map(|o| (o, true)))
    {
        let middle = o.cell;
        let (horizontal, high) = if let Some(horizontal) = high_axis(o.id) {
            // src/cell.cpp::Draw_Overlay varies only base frames 0 and 9 at draw time.
            // Cracked and end frames still have the three traversable lanes.
            if o.data.unwrap_or(0) == 0 {
                o.data = Some(if horizontal { 0 } else { 9 });
            }
            (horizontal, true)
        } else if let Some(horizontal) = low_axis(o.id).filter(|_| o.data == Some(1)) {
            (horizontal, false)
        } else {
            continue;
        };
        let strip = lanes(middle, horizontal);
        if strip.iter().any(|&c| loaded.map.cell(c).is_none()) {
            continue;
        }
        let restored = low_restored(o.id);
        if let Some(name) = restored {
            // Only rename the existing, matching lane records of an admitted
            // section. The source overlay ID and lane byte stay untouched.
            for (lane, cell) in strip.into_iter().enumerate() {
                low_gaps.insert((cell, o.id, Some(lane as u8)), name);
            }
        }
        let enabled = !missing && restored.is_none();
        let height = loaded
            .map
            .cell(middle)
            .unwrap()
            .height
            .checked_add(if high { 4 } else { 0 })
            .ok_or("bridge height overflow")?;
        let alternate = matches!(o.id, 205..=232 | 237 | 238);
        rows.push((horizontal, high, middle, height, enabled, alternate));
    }
    if !low_gaps.is_empty() {
        for o in records.iter_mut() {
            if let Some(&name) = low_gaps.get(&(o.cell, o.id, o.data)) {
                o.name = Some(name.into());
            }
        }
    }
    records.extend(recovered);
    rows.sort_by_key(|&(x, high, c, ..)| (x, high, if x { (c.y, c.x) } else { (c.x, c.y) }));
    let mut id = 0u16;
    let mut next = None;
    for (horizontal, high, middle, height, enabled, alternate) in rows {
        if next != Some((horizontal, high, alternate, middle)) {
            id = id.checked_add(1).ok_or("surface overflow")?;
        }
        next = Some((horizontal, high, alternate, shift(middle, horizontal, 1)));
        routes.rows.push(Row {
            middle,
            horizontal,
            radius: 1,
            height,
            enabled,
            surface: SurfaceId(id),
            image: None,
        });
    }
    Ok(id)
}
