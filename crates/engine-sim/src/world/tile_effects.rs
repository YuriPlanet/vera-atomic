// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Sparse, deadline-indexed per-cell effects. One heap entry exists per effect.
use super::{hash::Fnv, sparse_cell::SparseCellGrid, *};
use engine_schema::TileEffectId;

pub const TILE_EFFECTS_PER_FRAME: usize = 4096;
const TILE_SPATIAL_WORK_PER_FRAME: usize = 65_536;
pub const TILE_PLACEMENTS_PER_FRAME: usize = 16_384;
pub const MAX_ACTIVE_TILE_EFFECTS: usize = 65_536;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileEffectDiagnostic {
    pub frame: u64,
}
#[derive(Clone, Copy)]
struct Entry {
    id: TileEffectId,
    expires: u64,
    next: u64,
    heap_index: usize,
    source: Option<SlotHandle>,
    caster_house: Option<HouseId>,
}
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct Deadline {
    frame: u64,
    cell: usize,
    id: TileEffectId,
}
pub(crate) struct TileEffects {
    cells: SparseCellGrid<Entry>,
    heap: Vec<Deadline>,
    diagnostic: Option<TileEffectDiagnostic>,
    candidates: Vec<SlotHandle>,
}
impl TileEffects {
    pub(crate) fn new(map: Option<&StaticMap>) -> Self {
        Self {
            cells: SparseCellGrid::new(map.and_then(StaticMap::bounds)),
            heap: Vec::new(),
            diagnostic: None,
            candidates: Vec::new(),
        }
    }
    pub(crate) fn new_pair(
        &self,
        cell: CellCoord,
        id: TileEffectId,
    ) -> Option<(usize, TileEffectId)> {
        let index = self.cells.index(cell)?;
        self.cells
            .get(index, id, |entry| entry.id)
            .is_none()
            .then_some((index, id))
    }
    pub(crate) fn apply(
        &mut self,
        cell: CellCoord,
        id: TileEffectId,
        source: Option<SlotHandle>,
        caster_house: Option<HouseId>,
        frame: u64,
        def: &engine_schema::TileEffectDef,
    ) {
        let Some(index) = self.cells.index(cell) else {
            return;
        };
        let expires = frame.saturating_add(def.duration as u64);
        let heap_index = self.heap.len();
        let (entry, inserted) = self.cells.get_or_insert_with(
            index,
            id,
            |entry| entry.id,
            || Entry {
                id,
                expires,
                next: frame.saturating_add(def.interval as u64),
                heap_index,
                source,
                caster_house,
            },
        );
        if inserted {
            self.heap.push(Deadline {
                frame: entry.expires.min(entry.next),
                cell: index,
                id,
            });
            self.sift_up(heap_index);
            return;
        }

        if frame >= entry.expires {
            entry.next = frame.saturating_add(def.interval as u64);
            entry.source = source;
            entry.caster_house = caster_house;
        } else {
            // Keep source and its owner paired under a stable choice.
            let old_key = (
                entry.caster_house.is_none(),
                entry.caster_house,
                entry.source.is_none(),
                entry.source,
            );
            let new_key = (
                caster_house.is_none(),
                caster_house,
                source.is_none(),
                source,
            );
            if new_key < old_key {
                entry.source = source;
                entry.caster_house = caster_house;
            }
        }
        entry.expires = entry.expires.max(expires);
        let heap_index = entry.heap_index;
        let wake = entry.expires.min(entry.next);
        self.reschedule(heap_index, wake);
    }
    fn entry(&self, node: Deadline) -> Entry {
        self.cells
            .get(node.cell, node.id, |entry| entry.id)
            .copied()
            .unwrap()
    }
    fn entry_mut(&mut self, node: Deadline) -> &mut Entry {
        self.cells
            .get_mut(node.cell, node.id, |entry| entry.id)
            .unwrap()
    }
    fn swap_deadlines(&mut self, first: usize, second: usize) {
        self.heap.swap(first, second);
        self.entry_mut(self.heap[first]).heap_index = first;
        self.entry_mut(self.heap[second]).heap_index = second;
    }
    fn sift_up(&mut self, mut index: usize) {
        while index > 0 {
            let parent = (index - 1) / 2;
            if self.heap[parent] <= self.heap[index] {
                break;
            }
            self.swap_deadlines(index, parent);
            index = parent;
        }
    }
    fn sift_down(&mut self, mut index: usize) {
        loop {
            let left = index * 2 + 1;
            if left >= self.heap.len() {
                break;
            }
            let right = left + 1;
            let child = if right < self.heap.len() && self.heap[right] < self.heap[left] {
                right
            } else {
                left
            };
            if self.heap[index] <= self.heap[child] {
                break;
            }
            self.swap_deadlines(index, child);
            index = child;
        }
    }
    fn reschedule(&mut self, index: usize, frame: u64) {
        let previous = std::mem::replace(&mut self.heap[index].frame, frame);
        match frame.cmp(&previous) {
            std::cmp::Ordering::Less => self.sift_up(index),
            std::cmp::Ordering::Equal => {}
            std::cmp::Ordering::Greater => self.sift_down(index),
        }
    }
    fn remove_due(&mut self) {
        let node = self.heap.swap_remove(0);
        if let Some(&first) = self.heap.first() {
            self.entry_mut(first).heap_index = 0;
            self.sift_down(0);
        }
        self.cells
            .remove(node.cell, node.id, |entry| entry.id)
            .unwrap();
    }
    pub(crate) fn clear_diagnostic(&mut self) {
        self.diagnostic = None;
    }
    pub(crate) fn hash(&self, h: &mut Fnv) {
        h.u64(self.cells.len() as u64);
        for (index, entries) in self.cells.iter() {
            for entry in entries {
                h.u64(index as u64);
                h.u32(entry.id.0);
                h.u64(entry.expires);
                h.u64(entry.next);
                h.u64(self.heap[entry.heap_index].frame);
                match entry.caster_house {
                    Some(house) => {
                        h.u8(1);
                        h.u32(house.0);
                    }
                    None => h.u8(0),
                }
                if let Some(source) = entry.source {
                    h.u8(1);
                    h.u32(source.slot);
                    h.u32(source.generation);
                } else {
                    h.u8(0);
                }
            }
        }
    }
}
impl Sim {
    /// Number of active cell/type pairs; no state is retained for untouched cells.
    pub fn active_tile_effects(&self) -> usize {
        self.tile_effects.cells.len()
    }
    /// Budget overflow from the most recently attempted frame, if any.
    pub fn tile_effect_diagnostic(&self) -> Option<TileEffectDiagnostic> {
        self.tile_effects.diagnostic
    }
    pub(crate) fn advance_tile_effects<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        self.advance_tile_effects_with_budget::<TRACE>(
            frame_derived,
            frame_fused,
            TILE_SPATIAL_WORK_PER_FRAME,
        );
    }

    fn advance_tile_effects_with_budget<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
        mut spatial_work: usize,
    ) {
        let mut candidates = std::mem::take(&mut self.tile_effects.candidates);
        for _ in 0..TILE_EFFECTS_PER_FRAME {
            let Some(node) = self.tile_effects.heap.first().copied() else {
                break;
            };
            if node.frame > self.frame {
                break;
            }
            let mut entry = self.tile_effects.entry(node);
            if self.frame >= entry.expires {
                self.tile_effects.remove_due();
                continue;
            }
            let pulse = if self.frame >= entry.next {
                let def = &self.rules.tile_effects[entry.id.0 as usize];
                let cell = self.tile_effects.cells.cell(node.cell);
                // A fused frame still advances the deadline, as before, but has
                // no signals to deliver and therefore needs no spatial query.
                if !*frame_fused
                    && self
                        .spatial
                        .ground_in_cell(cell, &mut spatial_work, &mut candidates)
                        .is_err()
                {
                    self.tile_effects.diagnostic = Some(TileEffectDiagnostic { frame: self.frame });
                    break;
                }
                entry.next = self.frame.saturating_add(def.interval as u64);
                Some((cell, def.signal))
            } else {
                None
            };
            *self.tile_effects.entry_mut(node) = entry;
            self.tile_effects
                .reschedule(0, entry.next.min(entry.expires));
            if let Some((cell, signal)) = pulse {
                for &target in &candidates {
                    if *frame_fused {
                        break;
                    }
                    if self.spatial_pose_slot(target).is_some_and(|pose| {
                        spatial::is_base_ground(pose) && pose.position.cell_floor() == cell
                    }) {
                        self.dispatch_tile_signal::<TRACE>(
                            target,
                            entry.source,
                            entry.caster_house,
                            signal,
                            frame_derived,
                            frame_fused,
                        );
                    }
                }
            }
        }
        if self
            .tile_effects
            .heap
            .first()
            .is_some_and(|node| node.frame <= self.frame)
        {
            self.tile_effects.diagnostic = Some(TileEffectDiagnostic { frame: self.frame });
        }
        candidates.clear();
        self.tile_effects.candidates = candidates;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::TerrainCell;
    use engine_schema::compile_ini;

    #[test]
    fn spatial_budget_defers_the_whole_due_node_and_retries_it_first() {
        let input = include_str!("../../tests/fixtures/tile-effects.ini")
            .replace("Interval=2", "Interval=1");
        let compiled = compile_ini("tile-budget.ini", &input).unwrap();
        let map = StaticMap::from_cells(
            (0..2)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap();
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            std::sync::Arc::new(map),
        )
        .unwrap();
        let commands: Vec<_> = (0..2)
            .map(|x| Command::Spawn {
                template: compiled.symbols.template("Emitter").unwrap(),
                house: HouseId(0),
                position: Position {
                    x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                    y: SimFixed::from_bits(1 << 31),
                },
            })
            .collect();
        sim.step(&commands).unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.frame = 2;
        let mut derived = 0;
        let mut fused = false;
        // Each query costs one cell and one candidate; only the first fits.
        sim.advance_tile_effects_with_budget::<false>(&mut derived, &mut fused, 3);
        sim.settle_effects::<false>(&mut derived, &mut fused);
        assert_eq!(sim.health(ids[0]), Some((90, 100)));
        assert_eq!(sim.health(ids[1]), Some((100, 100)));
        assert_eq!(
            sim.tile_effect_diagnostic(),
            Some(TileEffectDiagnostic { frame: 2 })
        );
        let deferred = sim.tile_effects.heap[0];
        assert_eq!(deferred.frame, 2);
        assert_eq!(sim.tile_effects.entry(deferred).next, 2);

        sim.frame = 3;
        sim.tile_effects.clear_diagnostic();
        sim.advance_tile_effects_with_budget::<false>(&mut derived, &mut fused, 2);
        sim.settle_effects::<false>(&mut derived, &mut fused);
        assert_eq!(sim.health(ids[0]), Some((90, 100)));
        assert_eq!(sim.health(ids[1]), Some((90, 100)));
        assert_eq!(sim.tile_effects.entry(deferred).next, 4);
        assert!(sim.tile_effect_diagnostic().is_some());
        assert!(sim.tile_effects.candidates.capacity() > 0);
    }

    #[test]
    fn partial_candidate_query_never_delivers_a_partial_pulse() {
        let input = include_str!("../../tests/fixtures/tile-effects.ini")
            .replace("Interval=2", "Interval=1");
        let compiled = compile_ini("tile-candidates.ini", &input).unwrap();
        let map = StaticMap::from_cells(
            (0..2)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap();
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            std::sync::Arc::new(map),
        )
        .unwrap();
        let position = |x: i64| Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        };
        sim.step(&[
            Command::Spawn {
                template: compiled.symbols.template("Emitter").unwrap(),
                house: HouseId(0),
                position: position(0),
            },
            Command::Spawn {
                template: compiled.symbols.template("Exposed").unwrap(),
                house: HouseId(0),
                position: position(1),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let second = sim.registry.get(ids[1]).unwrap();
        // Distinct movement reservations can overlap in their real positions.
        let pose = sim.spatial_pose_slot(second).unwrap();
        sim.commit_spatial_pose(
            second,
            SpatialPose {
                position: position(0),
                ..pose
            },
        );
        sim.frame = 2;
        let mut derived = 0;
        let mut fused = false;
        sim.advance_tile_effects_with_budget::<false>(&mut derived, &mut fused, 2);
        sim.settle_effects::<false>(&mut derived, &mut fused);
        assert_eq!(sim.health(ids[0]), Some((100, 100)));
        assert_eq!(sim.health(ids[1]), Some((100, 100)));
        assert_eq!(sim.tile_effects.heap[0].frame, 2);

        sim.frame = 3;
        sim.advance_tile_effects_with_budget::<false>(&mut derived, &mut fused, 3);
        sim.settle_effects::<false>(&mut derived, &mut fused);
        assert_eq!(sim.health(ids[0]), Some((90, 100)));
        assert_eq!(sim.health(ids[1]), Some((90, 100)));
    }

    #[test]
    fn repeated_refresh_keeps_one_deadline_and_expires_the_entry() {
        let map = StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap();
        let mut fields = TileEffects::new(Some(&map));
        let def = engine_schema::TileEffectDef {
            duration: 10,
            interval: 2,
            signal: EventId(0),
        };
        for frame in 0..1000 {
            fields.apply(
                CellCoord { x: 0, y: 0 },
                TileEffectId(0),
                None,
                None,
                frame,
                &def,
            );
        }
        assert_eq!(fields.cells.len(), 1);
        assert_eq!(fields.heap.len(), 1);
        fields.remove_due();
        assert_eq!(fields.cells.len(), 0);
        assert!(fields.heap.is_empty());
        assert_eq!(
            fields.new_pair(CellCoord { x: 0, y: 0 }, TileEffectId(0)),
            Some((0, TileEffectId(0)))
        );
    }
}
