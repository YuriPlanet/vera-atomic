// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Batch clocks are derived from the frame. Only occupied sparse entries are visited.
use super::*;
fn sample(state: &mut u64, limit: usize) -> usize {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*state >> 32) as usize) % limit
}
impl Sim {
    pub(super) fn renew_tile_resources(&mut self) {
        if self.frame == 0 || self.tile_resources.cells.len() == 0 {
            return;
        }
        let defs = &self.rules.tile_resources;
        let due = |d: &engine_schema::TileResourceDef| {
            [d.growth_batch, d.spread_batch]
                .into_iter()
                .flatten()
                .any(|b| self.frame.is_multiple_of(b.interval))
        };
        if !defs.iter().any(due) {
            return;
        }
        let mut candidates = Vec::new();
        for (index, entries) in self.tile_resources.cells.iter() {
            let cell = self.tile_resources.cells.cell(index);
            for e in entries {
                let d = &defs[e.id.0 as usize];
                if !due(d)
                    || !self
                        .map
                        .as_ref()
                        .and_then(|m| m.cell(cell))
                        .is_some_and(|t| d.land_types.contains_code(t.land_type))
                {
                    continue;
                }
                let growth = e.amount < d.capacity;
                let batch = if growth {
                    d.growth_batch
                } else {
                    d.spread_batch
                };
                if batch.is_some_and(|b| self.frame.is_multiple_of(b.interval)) {
                    candidates.push((e.id, growth, cell));
                }
            }
        }
        candidates.sort_unstable_by_key(|&(id, kind, _)| (id, kind));
        let mut work = RESOURCES_PER_FRAME;
        for group in candidates.chunk_by_mut(|a, b| (a.0, a.1) == (b.0, b.1)) {
            let (id, growth, _) = group[0];
            let d = &defs[id.0 as usize];
            let b = if growth {
                d.growth_batch
            } else {
                d.spread_batch
            }
            .unwrap();
            let limit =
                (group.len() * usize::from(b.percent) / 100).clamp(b.min.into(), b.max.into());
            let mut seed =
                self.frame.rotate_left(29) ^ u64::from(id.0).rotate_left(13) ^ u64::from(growth);
            let n = (1 + sample(&mut seed, limit)).min(group.len());
            for i in 0..n {
                if work == 0 {
                    self.tile_resources.diagnostic =
                        Some(TileResourceDiagnostic { frame: self.frame });
                    return;
                }
                work -= 1;
                let j = i + sample(&mut seed, group.len() - i);
                group.swap(i, j);
                let cell = group[i].2;
                let due = self.frame.saturating_add(d.interval);
                if growth {
                    let amount = self
                        .tile_resources
                        .amount(cell, id)
                        .unwrap()
                        .saturating_add(d.growth)
                        .min(d.capacity);
                    self.tile_resources.set_amount(cell, id, amount, due);
                } else {
                    let start = sample(&mut seed, 8);
                    for step in 0..8 {
                        let (dx, dy) = [
                            (-1, -1),
                            (0, -1),
                            (1, -1),
                            (1, 0),
                            (1, 1),
                            (0, 1),
                            (-1, 1),
                            (-1, 0),
                        ][(start + step) % 8];
                        let (Some(x), Some(y)) = (cell.x.checked_add(dx), cell.y.checked_add(dy))
                        else {
                            continue;
                        };
                        let dest = CellCoord { x, y };
                        if self.tile_resources.is_empty_cell(dest)
                            && self.movement.cell_available(self.map.as_deref(), dest)
                            && self
                                .map
                                .as_ref()
                                .and_then(|m| m.cell(dest))
                                .is_some_and(|t| {
                                    !t.blocked && d.land_types.contains_code(t.land_type)
                                })
                        {
                            if !self
                                .tile_resources
                                .insert(dest, id, d.spread.min(d.capacity), due)
                            {
                                self.tile_resources.diagnostic =
                                    Some(TileResourceDiagnostic { frame: self.frame });
                            }
                            break;
                        }
                    }
                }
            }
        }
    }
}
