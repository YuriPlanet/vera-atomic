// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellBounds, CellCoord};

const PAGE_SIZE: usize = 256;

struct Page<T> {
    cells: [Vec<T>; PAGE_SIZE],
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
        self.len -= 1;
        page.len -= 1;
        if page.len == 0 {
            *slot = None;
        }
        Some(entry)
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
        assert_eq!(grid.remove(255, 4, key), Some(4));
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
