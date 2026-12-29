// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Selection over the authorized unit projection.
use super::*;

pub(super) fn distance(a: CellCoord, b: CellCoord) -> u32 {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))
}

#[derive(Clone, Copy)]
pub(super) enum Side {
    Own,
    Neutral,
    Hostile,
    Focus,
}
impl Side {
    pub(super) fn enemy(focus: bool) -> Self {
        if focus { Self::Focus } else { Self::Hostile }
    }
}

impl Target {
    pub(super) fn find(
        self,
        p: &Policy,
        c: &Context<'_>,
        w: &mut Work,
        leader: EntityId,
        order: Distance,
        side: Side,
    ) -> Option<Unit> {
        let pose = c.sim.spatial_pose(leader)?;
        let projection = if matches!(order, Distance::LeastThreat | Distance::MostThreat) {
            match &p.threat {
                Some(grid) => Some((grid, grid.project(c, p, w)?)),
                None => None,
            }
        } else {
            None
        };
        let mut best = None;
        for (index, units) in c.units.iter().enumerate() {
            let owner = HouseId(index as u32);
            if if matches!(side, Side::Own) {
                owner != c.house
            } else if matches!(side, Side::Neutral) {
                !p.neutral(c, owner)
            } else {
                !c.hostile(owner) || p.neutral(c, owner)
            } {
                continue;
            }
            for &unit in units {
                if !w.spend() {
                    return None;
                }
                if unit.blueprint {
                    continue;
                }
                let matches = match self {
                    Target::Tag(t) => c.has(unit, t),
                    Target::Set(index) => p.library.targets[index].iter().any(|&t| c.has(unit, t)),
                };
                if !matches {
                    continue;
                }
                let key = match order {
                    Distance::Near | Distance::Far => {
                        let to = c.sim.spatial_pose(unit.id)?;
                        let d = behavior::distance_sq(pose, to);
                        if matches!(order, Distance::Far) {
                            u128::MAX - d
                        } else {
                            d
                        }
                    }
                    Distance::LeastThreat | Distance::MostThreat => {
                        let value = projection.as_ref().map_or(0, |(grid, risks)| {
                            risks
                                .get(&grid.region(unit.cell))
                                .copied()
                                .unwrap_or_default()
                        });
                        // Equal scores retain stable observation order, without
                        // a second, implicit nearest-building preference.
                        if matches!(order, Distance::MostThreat) {
                            u128::MAX - u128::from(value)
                        } else {
                            u128::from(value)
                        }
                    }
                };
                if best.is_none_or(|(old, _)| key < old) {
                    best = Some((key, unit))
                }
            }
            if matches!(side, Side::Focus) {
                break;
            }
        }
        best.map(|(_, unit)| unit)
    }
}

impl ThreatGrid {
    fn region(&self, cell: CellCoord) -> (i32, i32) {
        (cell.x.div_euclid(self.width), cell.y.div_euclid(self.width))
    }

    // Rebuild only when a threat selector runs. No hidden occupancy or
    // private cargo is inspected. A budget failure discards the partial map.
    fn project(
        &self,
        c: &Context<'_>,
        p: &Policy,
        w: &mut Work,
    ) -> Option<BTreeMap<(i32, i32), u64>> {
        let mut map = BTreeMap::new();
        for (i, units) in c.units.iter().enumerate() {
            let house = HouseId(i as u32);
            if !c.hostile(house) || p.neutral(c, house) {
                continue;
            }
            for u in units {
                if !w.spend() {
                    return None;
                }
                let risk = self.values[u.template.0 as usize];
                if u.blueprint || risk == 0 {
                    continue;
                }
                let (x, y) = self.region(u.cell);
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        if !w.spend() {
                            return None;
                        }
                        let (Some(a), Some(b)) = (x.checked_add(dx), y.checked_add(dy)) else {
                            continue;
                        };
                        let scale = if dx == 0 && dy == 0 {
                            1
                        } else if dx == 0 || dy == 0 {
                            self.edge
                        } else {
                            self.corner
                        };
                        *map.entry((a, b)).or_default() += u64::from(risk / scale);
                    }
                }
            }
        }
        Some(map)
    }
}
