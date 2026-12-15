// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellBounds, CellCoord};

const PAGE_SIZE: usize = 256;

struct Page<T> {
    cells: [Vec<T>; PAGE_SIZE],
    populated: [u64; PAGE_SIZE / 64],
    len: usize,
}

/// Lazily allocated pages of cell entries sorted by each caller's key.
pub(crate) struct SparseCellGrid<T> {
    bounds: Option<CellBounds>,
    capacity: usize,
    pages: Vec<Option<Box<Page<T>>>>,
    len: usize,
}

impl<T> SparseCellGrid<T> {
    pub(crate) fn new(bounds: Option<CellBounds>) -> Self {
        Self::with_capacity(bounds, bounds.map_or(0, |bounds| bounds.len()))
    }

    pub(crate) fn with_capacity(bounds: Option<CellBounds>, capacity: usize) -> Self {
        Self {
            bounds,
            capacity,
            pages: Vec::new(),
            len: 0,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn index(&self, cell: CellCoord) -> Option<usize> {
        Some(self.bounds?.index(cell)?.as_usize())
    }

    pub(crate) fn cell(&self, index: usize) -> CellCoord {
        let bounds = self.bounds.expect("a stored cell has map bounds");
        CellCoord {
            x: (i64::from(bounds.min().x) + (index % bounds.width()) as i64) as i32,
            y: (i64::from(bounds.min().y) + (index / bounds.width()) as i64) as i32,
        }
    }

    pub(crate) fn entries(&self, index: usize) -> &[T] {
        self.pages
            .get(index / PAGE_SIZE)
            .and_then(Option::as_ref)
            .map_or(&[], |page| page.cells[index % PAGE_SIZE].as_slice())
    }

    pub(crate) fn get<K: Ord>(
        &self,
        index: usize,
        key: K,
        key_of: impl FnMut(&T) -> K,
    ) -> Option<&T> {
        let page = self.pages.get(index / PAGE_SIZE)?.as_ref()?;
        let entries = &page.cells[index % PAGE_SIZE];
        let at = entries.binary_search_by_key(&key, key_of).ok()?;
        Some(&entries[at])
    }

    pub(crate) fn get_mut<K: Ord>(
        &mut self,
        index: usize,
        key: K,
        key_of: impl FnMut(&T) -> K,
    ) -> Option<&mut T> {
        let page = self.pages.get_mut(index / PAGE_SIZE)?.as_mut()?;
        let entries = &mut page.cells[index % PAGE_SIZE];
        let at = entries.binary_search_by_key(&key, key_of).ok()?;
        Some(&mut entries[at])
    }

    /// Return the entry and whether it was inserted. The value uses `key` if inserted.
    pub(crate) fn get_or_insert_with<K: Ord>(
        &mut self,
        index: usize,
        key: K,
        key_of: impl Fn(&T) -> K,
        insert: impl FnOnce() -> T,
    ) -> (&mut T, bool) {
        debug_assert!(index < self.capacity);
        let page_index = index / PAGE_SIZE;
        if self.pages.len() <= page_index {
            self.pages.resize_with(page_index + 1, || None);
        }
        let page = self.pages[page_index].get_or_insert_with(|| {
            Box::new(Page {
                cells: std::array::from_fn(|_| Vec::new()),
                populated: [0; PAGE_SIZE / 64],
                len: 0,
            })
        });
        let entries = &mut page.cells[index % PAGE_SIZE];
        match entries.binary_search_by_key(&key, &key_of) {
            Ok(at) => (&mut entries[at], false),
            Err(at) => {
                let entry = insert();
                debug_assert!(key_of(&entry) == key);
                entries.insert(at, entry);
                page.populated[index % PAGE_SIZE / 64] |= 1 << (index % 64);
                self.len += 1;
                page.len += 1;
                (&mut entries[at], true)
            }
        }
    }

    pub(crate) fn remove<K: Ord>(
        &mut self,
        index: usize,
        key: K,
        key_of: impl FnMut(&T) -> K,
    ) -> Option<T> {
        let slot = self.pages.get_mut(index / PAGE_SIZE)?;
        let page = slot.as_mut()?;
        let entries = &mut page.cells[index % PAGE_SIZE];
        let at = entries.binary_search_by_key(&key, key_of).ok()?;
        let entry = entries.remove(at);
        if entries.is_empty() {
            page.populated[index % PAGE_SIZE / 64] &= !(1 << (index % 64));
        }
        self.len -= 1;
        page.len -= 1;
        if page.len == 0 {
            *slot = None;
        }
        Some(entry)
    }

    /// Visit populated cells in a clipped square, charging one probe per
    /// 64-bit mask and one per hit. The masks are derived from the cell lists.
    pub(crate) fn window(
        &self,
        center: CellCoord,
        radius: u16,
        remaining: &mut usize,
        mut visit: impl FnMut(CellCoord, &[T]) -> bool,
    ) -> Result<(), ()> {
        let Some(bounds) = self.bounds else {
            return Ok(());
        };
        let Some(origin) = self.index(center) else {
            return Ok(());
        };
        let w = bounds.width();
        let (cx, cy) = (origin % w, origin / w);
        let radius = usize::from(radius);
        for y in cy.saturating_sub(radius)..=(cy + radius).min(bounds.height() - 1) {
            let start = y * w + cx.saturating_sub(radius);
            let end = y * w + (cx + radius).min(w - 1);
            for word in start / 64..=end / 64 {
                *remaining = remaining.checked_sub(1).ok_or(())?;
                let base = word * 64;
                let Some(page) = self.pages.get(base / PAGE_SIZE).and_then(Option::as_ref) else {
                    continue;
                };
                let mut mask = page.populated[base % PAGE_SIZE / 64]
                    & (u64::MAX << start.saturating_sub(base))
                    & (u64::MAX >> (base + 63).saturating_sub(end));
                while mask != 0 {
                    *remaining = remaining.checked_sub(1).ok_or(())?;
                    let i = base + mask.trailing_zeros() as usize;
                    if !visit(self.cell(i), self.entries(i)) {
                        return Ok(());
                    }
                    mask &= mask - 1;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (usize, &[T])> {
        self.pages
            .iter()
            .enumerate()
            .filter_map(|(index, page)| Some((index, page.as_ref()?)))
            .flat_map(|(index, page)| {
                page.cells
                    .iter()
                    .enumerate()
                    .filter_map(move |(offset, entries)| {
                        (!entries.is_empty())
                            .then_some((index * PAGE_SIZE + offset, entries.as_slice()))
                    })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{StaticMap, TerrainCell};

    #[test]
    fn sparse_pages_keep_canonical_order_and_release_the_last_entry() {
        let first = CellCoord { x: -5, y: -20 };
        let last_in_first_page = CellCoord { x: 0, y: 5 };
        let first_in_third_page = CellCoord { x: -3, y: 31 };
        let terrain = TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map =
            StaticMap::from_cells(vec![(first, terrain), (CellCoord { x: 4, y: 40 }, terrain)])
                .unwrap();
        let mut grid = SparseCellGrid::new(map.bounds());
        for (index, cell) in [
            (0, first),
            (255, last_in_first_page),
            (512, first_in_third_page),
        ] {
            assert_eq!(grid.index(cell), Some(index));
            assert_eq!(grid.cell(index), cell);
        }

        let key = |entry: &u8| *entry;
        for (index, id) in [(512, 1), (255, 4), (0, 2), (255, 3)] {
            assert!(grid.get_or_insert_with(index, id, key, || id).1);
        }
        assert!(!grid.get_or_insert_with(255, 3, key, || panic!()).1);
        assert_eq!(grid.len(), 4);
        assert_eq!(
            grid.iter().collect::<Vec<_>>(),
            [(0, &[2][..]), (255, &[3, 4][..]), (512, &[1][..])]
        );
        assert!(grid.pages[1].is_none());

        assert_eq!(grid.remove(255, 3, key), Some(3));
        let mut probes = 0;
        assert!(
            grid.window(last_in_first_page, 2, &mut probes, |_, _| true)
                .is_err()
        );
        let mut hits = Vec::new();
        grid.window(last_in_first_page, 26, &mut 200, |cell, entries| {
            hits.push((cell, entries[0]));
            true
        })
        .unwrap();
        assert_eq!(
            hits,
            [
                (first, 2),
                (last_in_first_page, 4),
                (first_in_third_page, 1)
            ]
        );
        assert_eq!(grid.remove(255, 4, key), Some(4));
        grid.window(last_in_first_page, 3, &mut 32, |_, _| {
            panic!("stale occupancy")
        })
        .unwrap();
        assert_eq!(grid.get(0, 2, key), Some(&2));
        assert_eq!(grid.remove(0, 2, key), Some(2));
        assert!(grid.pages[0].is_none());
        assert_eq!(grid.get(512, 1, key), Some(&1));
        assert_eq!(grid.len(), 1);

        assert!(grid.get_or_insert_with(255, 5, key, || 5).1);
        assert_eq!(
            grid.iter().collect::<Vec<_>>(),
            [(255, &[5][..]), (512, &[1][..])]
        );
    }
}
