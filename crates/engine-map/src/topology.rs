// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Immutable navigation surfaces and sparse directed links.
use crate::{CellCoord, MapError, StaticMap, TerrainCell};

/// Zero denotes the original terrain; nonzero values identify additional surfaces.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SurfaceId(pub u16);

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SurfaceNode {
    pub surface: SurfaceId,
    pub cell: CellCoord,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SurfaceCell {
    pub node: SurfaceNode,
    pub terrain: TerrainCell,
}

/// A switchable rectangle on one non-base surface. Controls can address one
/// section at its own cell, or all sections of a surface from a remote point.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SurfaceSection {
    pub surface: SurfaceId,
    pub first: CellCoord,
    pub last: CellCoord,
    pub enabled: bool,
}
impl SurfaceSection {
    pub fn center(&self) -> CellCoord {
        CellCoord {
            x: self.first.x.midpoint(self.last.x),
            y: self.first.y.midpoint(self.last.y),
        }
    }
    pub fn contains(&self, cell: CellCoord) -> bool {
        (self.first.x..=self.last.x).contains(&cell.x)
            && (self.first.y..=self.last.y).contains(&cell.y)
    }
    pub fn nodes(&self) -> impl Iterator<Item = SurfaceNode> + use<> {
        let Self {
            surface,
            first,
            last,
            ..
        } = *self;
        (first.y..=last.y).flat_map(move |y| {
            (first.x..=last.x).map(move |x| SurfaceNode {
                surface,
                cell: CellCoord { x, y },
            })
        })
    }
}

/// A one-way link. Bits 0..7 describe permitted entry headings in the order
/// E, S, W, N, SE, SW, NW, NE. All bits set also allows an unspecified heading.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SurfaceLink {
    pub from: SurfaceNode,
    pub to: SurfaceNode,
    pub entry_mask: u8,
    /// Logical ticks out of world space while holding the exit lease.
    pub transit_ticks: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NodeIndex(usize);
impl NodeIndex {
    pub fn as_usize(self) -> usize {
        self.0
    }
    pub fn from_usize(index: usize) -> Self {
        Self(index)
    }
}

#[derive(Clone)]
struct Layer {
    id: SurfaceId,
    // Two-level sparse table: each root contains up to 64 chunk references.
    roots: Vec<Option<Box<[u32; 64]>>>,
}

#[derive(Clone, Default)]
pub(crate) struct Topology {
    lookup: Vec<u32>,
    layers: Vec<Layer>,
    chunks: Vec<[u32; 64]>,
    cells: Vec<SurfaceCell>,
    // A derived permutation; canonical surface order and map hashes stay unchanged.
    cells_by_position: Vec<u32>,
    links: Vec<SurfaceLink>,
    sections: Vec<SurfaceSection>,
    controls: Vec<(CellCoord, SurfaceId)>,
    diagonal_links: bool,
    portals: Vec<SurfaceNode>,
    section_levels: Vec<i16>,
    clearance: Vec<u8>,
}

fn problem(cell: Option<CellCoord>, message: &'static str) -> MapError {
    MapError::new("topology", "surfaces", cell, message)
}

impl StaticMap {
    /// Consumes and validates all additional cells and directed links.
    /// Cells must overlay existing base-map coordinates. Duplicate cells or
    /// duplicate directed endpoint pairs are rejected independently of order.
    pub fn with_topology(
        mut self,
        mut cells: Vec<SurfaceCell>,
        mut links: Vec<SurfaceLink>,
    ) -> Result<Self, MapError> {
        if !self.topology.cells.is_empty() || !self.topology.links.is_empty() {
            return Err(problem(None, "topology is already installed"));
        }
        if cells.len() > self.surface_cell_capacity() {
            return Err(problem(
                None,
                "additional surface cells exceed map capacity",
            ));
        }
        cells.sort_unstable_by_key(|item| (item.node.surface, item.node.cell.y, item.node.cell.x));
        links.sort_unstable_by_key(|link| (link.from, link.to));
        if cells.windows(2).any(|pair| pair[0].node == pair[1].node) {
            return Err(problem(None, "duplicate surface cell"));
        }
        if links
            .windows(2)
            .any(|pair| pair[0].from == pair[1].from && pair[0].to == pair[1].to)
        {
            return Err(problem(None, "duplicate directed link"));
        }
        let base_len = self.bounds.map_or(0, |bounds| bounds.len());
        if base_len
            .checked_add(cells.len())
            .is_none_or(|count| count >= u32::MAX as usize)
        {
            return Err(problem(None, "too many surface cells"));
        }
        for item in &cells {
            if item.node.surface.0 == 0 {
                return Err(problem(Some(item.node.cell), "surface zero is reserved"));
            }
            if self.cell(item.node.cell).is_none() {
                return Err(problem(
                    Some(item.node.cell),
                    "surface lies outside existing base terrain",
                ));
            }
            if item.terrain.land_type > 8 || item.terrain.edges & !15 != 0 || item.terrain.ramp > 20
            {
                return Err(problem(Some(item.node.cell), "invalid surface terrain"));
            }
        }
        let mut topology = Topology::default();
        if !cells.is_empty() {
            topology.lookup = vec![0; usize::from(u16::MAX) + 1];
            let bounds = self.bounds.expect("nonempty cells require bounds");
            let chunk_columns = bounds.width().div_ceil(8);
            let chunk_count = chunk_columns * bounds.height().div_ceil(8);
            for (index, item) in cells.iter().enumerate() {
                let id = usize::from(item.node.surface.0);
                if topology.lookup[id] == 0 {
                    topology.layers.push(Layer {
                        id: item.node.surface,
                        roots: vec![None; chunk_count.div_ceil(64)],
                    });
                    topology.lookup[id] = topology.layers.len() as u32;
                }
                let layer = &mut topology.layers[topology.lookup[id] as usize - 1];
                let x = (i64::from(item.node.cell.x) - i64::from(bounds.min().x)) as usize;
                let y = (i64::from(item.node.cell.y) - i64::from(bounds.min().y)) as usize;
                let chunk = y / 8 * chunk_columns + x / 8;
                let root = layer.roots[chunk / 64].get_or_insert_with(|| Box::new([0; 64]));
                let slot = &mut root[chunk % 64];
                if *slot == 0 {
                    topology.chunks.push([0; 64]);
                    *slot = topology.chunks.len() as u32;
                }
                topology.chunks[*slot as usize - 1][y % 8 * 8 + x % 8] =
                    (base_len + index + 1) as u32;
            }
        }
        topology.cells_by_position = (0..cells.len()).map(|index| index as u32).collect();
        topology.cells_by_position.sort_unstable_by_key(|&index| {
            let node = cells[index as usize].node;
            (node.cell.y, node.cell.x, node.surface)
        });
        topology.cells = cells;
        self.topology = topology;
        for link in &links {
            if link.from == link.to || link.entry_mask == 0 {
                return Err(problem(
                    Some(link.from.cell),
                    "invalid link or empty entry directions",
                ));
            }
            if self.surface_cell(link.from).is_none_or(|cell| cell.blocked)
                || self.surface_cell(link.to).is_none_or(|cell| cell.blocked)
            {
                return Err(problem(
                    Some(link.from.cell),
                    "link endpoint missing or blocked",
                ));
            }
        }
        self.topology.diagonal_links = links
            .iter()
            .any(|link| link.from.cell.x != link.to.cell.x && link.from.cell.y != link.to.cell.y);
        let mut portals: Vec<_> = links
            .iter()
            .filter(|l| l.transit_ticks > 0)
            .flat_map(|l| [l.from, l.to])
            .collect();
        portals.sort_unstable();
        portals.dedup();
        let mut mouths = Vec::new();
        for link in &links {
            if link.transit_ticks == 0 {
                for (base, inner) in [(link.from, link.to), (link.to, link.from)] {
                    if base.surface.0 == 0
                        && inner.surface.0 != 0
                        && portals.binary_search(&inner).is_ok()
                    {
                        mouths.push(base);
                    }
                }
            }
        }
        portals.extend(mouths);
        portals.sort_unstable();
        portals.dedup();
        self.topology.portals = portals;
        self.topology.links = links;
        self.rebuild_clearance();
        Ok(self)
    }

    /// Count installed, non-base cells when checking the combined capacity.
    pub fn additional_surface_count(&self) -> usize {
        self.topology.cells.len()
    }

    /// Combine checked map projection and rule additions. Keep the input map
    /// unchanged for replay. The combined index is built once in canonical order.
    pub fn with_rule_topology(
        mut self,
        mut cells: Vec<SurfaceCell>,
        mut links: Vec<SurfaceLink>,
    ) -> Result<Self, MapError> {
        let original = std::mem::take(&mut self.topology);
        cells.extend(original.cells);
        links.extend(original.links);
        self.with_topology(cells, links)?
            .with_sections(original.sections, original.controls)
    }

    pub fn links(&self) -> &[SurfaceLink] {
        &self.topology.links
    }
    pub fn at_portal(&self, node: SurfaceNode) -> bool {
        self.topology.portals.binary_search(&node).is_ok()
    }
    pub fn has_timed_links(&self) -> bool {
        !self.topology.portals.is_empty()
    }
    pub fn section_levels(&self) -> &[i16] {
        &self.topology.section_levels
    }
    pub fn sections(&self) -> &[SurfaceSection] {
        &self.topology.sections
    }
    pub fn controls(&self) -> &[(CellCoord, SurfaceId)] {
        &self.topology.controls
    }
    pub fn with_sections(
        mut self,
        mut sections: Vec<SurfaceSection>,
        mut controls: Vec<(CellCoord, SurfaceId)>,
    ) -> Result<Self, MapError> {
        sections.sort_unstable_by_key(|v| (v.surface, v.first));
        controls.sort_unstable();
        let mut used = std::collections::BTreeSet::new();
        for s in &sections {
            if s.surface.0 == 0
                || !s.contains(s.first)
                || self.cell(s.first).is_none()
                || self.cell(s.last).is_none()
            {
                return Err(problem(Some(s.first), "invalid section bounds"));
            }
            for n in s.nodes() {
                if self.surface_cell(n).is_none() || !used.insert(n.cell) {
                    return Err(problem(
                        Some(n.cell),
                        "missing or ambiguous controlled surface cell",
                    ));
                }
            }
        }
        for (i, &(cell, surface)) in controls.iter().enumerate() {
            if self.cell(cell).is_none()
                || used.contains(&cell)
                || (i > 0 && controls[i - 1].0 == cell)
                || sections
                    .binary_search_by_key(&surface, |s| s.surface)
                    .is_err()
            {
                return Err(problem(
                    Some(cell),
                    "missing or ambiguous remote surface control",
                ));
            }
        }
        let mut levels: Vec<_> = sections
            .iter()
            .flat_map(|s| s.nodes())
            .filter_map(|n| self.surface_cell(n).map(|t| t.height))
            .collect();
        levels.sort_unstable();
        levels.dedup();
        self.topology.section_levels = levels;
        self.topology.sections = sections;
        self.topology.controls = controls;
        Ok(self)
    }

    pub fn has_topology(&self) -> bool {
        !self.topology.cells.is_empty() || !self.topology.links.is_empty()
    }

    /// A diagonal link can advance both axes at the base cost per cell.
    pub fn has_diagonal_links(&self) -> bool {
        self.topology.diagonal_links
    }
    /// Upper bound on all additional surface cells, including stacked surfaces.
    pub fn surface_cell_capacity(&self) -> usize {
        self.bounds.map_or(0, |bounds| bounds.len())
    }
    /// Number of dense index slots, including base-map holes.
    pub fn node_slots(&self) -> usize {
        self.bounds.map_or(0, |bounds| bounds.len()) + self.topology.cells.len()
    }

    pub fn node_index(&self, node: SurfaceNode) -> Option<NodeIndex> {
        let bounds = self.bounds?;
        let index = bounds.index(node.cell)?.as_usize();
        if node.surface.0 == 0 {
            return self.cell(node.cell).map(|_| NodeIndex(index));
        }
        let layer = *self.topology.lookup.get(usize::from(node.surface.0))?;
        if layer == 0 {
            return None;
        }
        let x = index % bounds.width();
        let y = index / bounds.width();
        let chunk = y / 8 * bounds.width().div_ceil(8) + x / 8;
        let root = self.topology.layers[layer as usize - 1]
            .roots
            .get(chunk / 64)?
            .as_ref()?;
        let page = root[chunk % 64];
        if page == 0 {
            return None;
        }
        let value = self.topology.chunks[page as usize - 1][y % 8 * 8 + x % 8];
        (value != 0).then(|| NodeIndex(value as usize - 1))
    }

    pub fn node_at(&self, index: NodeIndex) -> Option<SurfaceNode> {
        let bounds = self.bounds?;
        if index.0 >= bounds.len() {
            return self
                .topology
                .cells
                .get(index.0 - bounds.len())
                .map(|item| item.node);
        }
        let cell = CellCoord {
            x: (i64::from(bounds.min().x) + (index.0 % bounds.width()) as i64) as i32,
            y: (i64::from(bounds.min().y) + (index.0 / bounds.width()) as i64) as i32,
        };
        self.cell(cell).map(|_| SurfaceNode {
            surface: SurfaceId(0),
            cell,
        })
    }

    pub fn surface_cell(&self, node: SurfaceNode) -> Option<TerrainCell> {
        if node.surface.0 == 0 {
            return self.cell(node.cell);
        }
        let index = self.node_index(node)?.0 - self.bounds?.len();
        Some(self.topology.cells[index].terrain)
    }

    /// Dense, stable layer index for sparse navigation caches. Zero is the
    /// base surface; unknown IDs never allocate or create a layer.
    pub fn surface_layer_index(&self, surface: SurfaceId) -> Option<usize> {
        if surface.0 == 0 {
            return Some(0);
        }
        self.topology
            .lookup
            .get(usize::from(surface.0))
            .copied()
            .filter(|index| *index != 0)
            .map(|index| index as usize)
    }

    pub fn surface_layer_count(&self) -> usize {
        self.topology.layers.len() + 1
    }

    pub fn surface_ids(&self) -> impl Iterator<Item = SurfaceId> + '_ {
        std::iter::once(SurfaceId(0)).chain(self.topology.layers.iter().map(|layer| layer.id))
    }

    /// Additional cells at one position, ordered by surface ID. Ground zero is
    /// queried through `cell`; empty positions do not scan unrelated layers.
    pub fn additional_surface_cells_at(
        &self,
        cell: CellCoord,
    ) -> impl Iterator<Item = SurfaceCell> + '_ {
        let key = (cell.y, cell.x);
        let cells = &self.topology.cells;
        let indices = &self.topology.cells_by_position;
        let position = |index: u32| {
            let coord = cells[index as usize].node.cell;
            (coord.y, coord.x)
        };
        let first = indices.partition_point(|&index| position(index) < key);
        let last = indices.partition_point(|&index| position(index) <= key);
        indices[first..last]
            .iter()
            .map(|&index| cells[index as usize])
    }

    pub fn surface_links(&self, from: SurfaceNode) -> &[SurfaceLink] {
        let start = self.topology.links.partition_point(|link| link.from < from);
        let end = self
            .topology
            .links
            .partition_point(|link| link.from <= from);
        &self.topology.links[start..end]
    }

    /// Largest statically traversable same-domain square anchored at this cell.
    /// Ground and water are separate domains; obstacles, holes and blocked
    /// internal cardinal edges bound the square. Values saturate at 255.
    pub fn clearance(&self, node: SurfaceNode) -> u8 {
        self.node_index(node)
            .map_or(0, |index| self.topology.clearance[index.0])
    }

    pub(crate) fn rebuild_clearance(&mut self) {
        self.topology.clearance = vec![0; self.node_slots()];
        for raw in (0..self.node_slots()).rev() {
            let Some(node) = self.node_at(NodeIndex(raw)) else {
                continue;
            };
            let Some(origin) = self.surface_cell(node) else {
                continue;
            };
            if origin.blocked {
                continue;
            }
            let right = node.cell.x.checked_add(1).map(|x| SurfaceNode {
                cell: CellCoord { x, y: node.cell.y },
                ..node
            });
            let down = node.cell.y.checked_add(1).map(|y| SurfaceNode {
                cell: CellCoord { x: node.cell.x, y },
                ..node
            });
            let diag = right.zip(down).map(|(r, d)| SurfaceNode {
                cell: CellCoord {
                    x: r.cell.x,
                    y: d.cell.y,
                },
                ..node
            });
            let sides = right.zip(down).zip(diag).and_then(|((r, d), q)| {
                Some((
                    (r, self.surface_cell(r)?),
                    (d, self.surface_cell(d)?),
                    (q, self.surface_cell(q)?),
                ))
            });
            let next = sides.map_or(0, |((r, a), (d, b), (q, c))| {
                let same =
                    |v: TerrainCell| !v.blocked && (v.land_type == 3) == (origin.land_type == 3);
                if !same(a)
                    || !same(b)
                    || !same(c)
                    || origin.edges & 3 != 3
                    || a.edges & 6 != 6
                    || b.edges & 9 != 9
                    || c.edges & 12 != 12
                {
                    return 0;
                }
                self.clearance(r)
                    .min(self.clearance(d))
                    .min(self.clearance(q))
            });
            self.topology.clearance[raw] = next.saturating_add(1);
        }
    }

    pub(crate) fn hash_topology(&self, mut hash: u64) -> u64 {
        if self.topology.cells.is_empty() && self.topology.links.is_empty() {
            return hash;
        }
        let mut byte = |value: u8| {
            hash = (hash ^ u64::from(value)).wrapping_mul(0x100000001b3);
        };
        for v in b"surface-v1" {
            byte(*v);
        }
        for v in (self.topology.cells.len() as u64).to_le_bytes() {
            byte(v);
        }
        for item in &self.topology.cells {
            for v in item
                .node
                .surface
                .0
                .to_le_bytes()
                .into_iter()
                .chain(item.node.cell.x.to_le_bytes())
                .chain(item.node.cell.y.to_le_bytes())
                .chain(item.terrain.height.to_le_bytes())
                .chain([
                    u8::from(item.terrain.blocked),
                    item.terrain.edges,
                    item.terrain.land_type,
                    item.terrain.ramp,
                ])
            {
                byte(v);
            }
        }
        for v in (self.topology.links.len() as u64).to_le_bytes() {
            byte(v);
        }
        for link in &self.topology.links {
            for v in link
                .from
                .surface
                .0
                .to_le_bytes()
                .into_iter()
                .chain(link.from.cell.x.to_le_bytes())
                .chain(link.from.cell.y.to_le_bytes())
                .chain(link.to.surface.0.to_le_bytes())
                .chain(link.to.cell.x.to_le_bytes())
                .chain(link.to.cell.y.to_le_bytes())
                .chain([link.entry_mask])
                .chain(link.transit_ticks.to_le_bytes())
            {
                byte(v);
            }
        }
        for section in &self.topology.sections {
            for b in [1]
                .into_iter()
                .chain(section.surface.0.to_le_bytes())
                .chain(section.first.x.to_le_bytes())
                .chain(section.first.y.to_le_bytes())
                .chain(section.last.x.to_le_bytes())
                .chain(section.last.y.to_le_bytes())
                .chain([u8::from(section.enabled)])
            {
                byte(b);
            }
        }
        for (cell, surface) in &self.topology.controls {
            for b in [2]
                .into_iter()
                .chain(cell.x.to_le_bytes())
                .chain(cell.y.to_le_bytes())
                .chain(surface.0.to_le_bytes())
            {
                byte(b);
            }
        }
        hash
    }
}

#[cfg(test)]
#[path = "topology/cell_index_tests.rs"]
mod cell_index_tests;
