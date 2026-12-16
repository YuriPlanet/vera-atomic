// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Mutable passability for authored surface spans. Node flags are derived from
//! canonical span flags; base terrain does not allocate or consult this table.
use crate::{Rules, Sim, SlotHandle, hash::Fnv};
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode};
use engine_schema::SurfaceSpanId;

pub(crate) struct SurfacePassability {
    pub(crate) crossings: crate::storage::DenseSparseSet<crate::movement::Crossing>,
    sections: Vec<engine_map::SurfaceSection>,
    controls: Vec<(CellCoord, std::ops::Range<usize>)>,
    endpoints: Vec<Vec<SurfaceNode>>,
    spans: Vec<bool>,
    enabled_nodes: Vec<bool>,
}

impl SurfacePassability {
    pub(crate) fn new(rules: &Rules, map: Option<&StaticMap>) -> Self {
        let mut sections: Vec<_> = rules
            .surface_spans
            .iter()
            .map(|span| engine_map::SurfaceSection {
                surface: SurfaceId(span.surface_id),
                first: CellCoord {
                    x: span.from.0,
                    y: span.from.1,
                },
                last: CellCoord {
                    x: span.to.0,
                    y: span.to.1,
                },
                enabled: true,
            })
            .collect();
        let offset = sections.len();
        let mut controls = Vec::new();
        if let Some(map) = map {
            sections.extend_from_slice(map.sections());
            for (i, section) in map.sections().iter().enumerate() {
                for node in section.nodes() {
                    controls.push((node.cell, offset + i..offset + i + 1));
                }
            }
            for &(cell, surface) in map.controls() {
                let first = map.sections().partition_point(|s| s.surface < surface);
                let end = map.sections().partition_point(|s| s.surface <= surface);
                controls.push((cell, offset + first..offset + end));
            }
        }
        controls.sort_by_key(|v| v.0);
        let mut this = Self {
            crossings: Default::default(),
            spans: sections.iter().map(|s| s.enabled).collect(),
            enabled_nodes: if sections.is_empty() {
                Vec::new()
            } else {
                vec![true; map.map_or(0, StaticMap::node_slots)]
            },
            controls,
            endpoints: vec![vec![]; sections.len()],
            sections,
        };
        if !this.sections.is_empty()
            && let Some(map) = map
        {
            let mut by_node = vec![None; map.node_slots()];
            for (i, section) in this.sections.iter().enumerate() {
                for node in section.nodes() {
                    let k = map.node_index(node).unwrap().as_usize();
                    this.enabled_nodes[k] = section.enabled;
                    by_node[k] = Some(i);
                }
            }
            for link in map.links() {
                for (n, other) in [(link.from, link.to), (link.to, link.from)] {
                    if let Some(i) = by_node[map.node_index(n).unwrap().as_usize()] {
                        this.endpoints[i].push(other);
                    }
                }
            }
        }
        this
    }

    pub(crate) fn section(&self, id: SurfaceSpanId) -> engine_map::SurfaceSection {
        self.sections[id.0 as usize]
    }
    pub(crate) fn neighbors(&self, id: SurfaceSpanId) -> &[SurfaceNode] {
        &self.endpoints[id.0 as usize]
    }
    pub(crate) fn linked(&self, cell: CellCoord) -> impl Iterator<Item = SurfaceSpanId> + use<> {
        self.controls
            .partition_point(|v| v.0 <= cell)
            .checked_sub(1)
            .and_then(|i| {
                let (key, range) = &self.controls[i];
                (*key == cell).then(|| range.clone())
            })
            .unwrap_or_default()
            .map(|i| SurfaceSpanId(i as u32))
    }

    pub(crate) fn enabled(&self, map: &StaticMap, node: SurfaceNode) -> bool {
        node.surface.0 == 0
            || map.node_index(node).is_some_and(|index| {
                self.enabled_nodes
                    .get(index.as_usize())
                    .copied()
                    .unwrap_or(true)
            })
    }

    pub(crate) fn span_enabled(&self, span: SurfaceSpanId) -> bool {
        self.spans[span.0 as usize]
    }

    pub(crate) fn set(&mut self, map: &StaticMap, id: SurfaceSpanId, enabled: bool) {
        self.spans[id.0 as usize] = enabled;
        for node in self.section(id).nodes() {
            let index = map.node_index(node).expect("validated surface span");
            self.enabled_nodes[index.as_usize()] = enabled;
        }
    }

    pub(crate) fn hash(&self, hash: &mut Fnv) {
        if !self.crossings.slots.is_empty() {
            hash.u64(u64::MAX);
            hash.u64(self.crossings.slots.len() as u64);
            for transit in &self.crossings.values {
                let handle = transit.entity;
                hash.u32(handle.slot);
                hash.u32(handle.generation);
                transit.hash(hash);
            }
        }
        hash.u64(self.spans.len() as u64);
        for enabled in &self.spans {
            hash.u8(u8::from(*enabled));
        }
    }
}

impl Sim {
    pub fn surface_enabled(&self, node: SurfaceNode) -> bool {
        self.map
            .as_deref()
            .is_none_or(|map| self.surface_passability.enabled(map, node))
    }

    /// Whether the entity's current ground surface has an authored node at this cell.
    /// Passability is deliberately left to the simulation's target policy.
    pub fn current_surface_contains_cell(&self, entity: crate::EntityId, cell: CellCoord) -> bool {
        let Some(entity) = self.registry.get(entity) else {
            return false;
        };
        let Some(pose) = self.spatial_pose_slot(entity) else {
            return false;
        };
        if pose.layer != crate::Layer::Ground {
            return false;
        }
        self.map
            .as_deref()
            .and_then(|map| {
                map.node_index(SurfaceNode {
                    surface: SurfaceId(pose.surface_id),
                    cell,
                })
            })
            .is_some()
    }

    /// Terrain admission on an explicit surface for a specific mover. Dynamic occupancy
    /// and reachability remain command-time decisions.
    pub fn surface_accepts_move_target(&self, entity: crate::EntityId, node: SurfaceNode) -> bool {
        let Some(entity) = self.registry.get(entity) else {
            return false;
        };
        let Some(pose) = self.spatial_pose_slot(entity) else {
            return false;
        };
        if pose.layer != crate::Layer::Ground || !self.can_move_topology(entity) {
            return false;
        }
        let Some(id) = self.effective_ground_locomotor(entity).ok().flatten() else {
            return false;
        };
        let Some(profile) = self.rules.locomotors.get(id.0 as usize) else {
            return false;
        };
        if !crate::movement::is_ground_mode(profile.mode) {
            return false;
        }
        let Some(map) = self.map.as_deref() else {
            return false;
        };
        self.surface_enabled(node)
            && map.surface_cell(node).is_some_and(|terrain| {
                crate::movement::terrain_allows(Some(profile), terrain)
                    && (profile.nav_clearance <= 1 || map.clearance(node) >= profile.nav_clearance)
            })
    }

    /// Both in-flight leases and nonexclusive or footprint occupants are included.
    pub(crate) fn surface_span_occupants(&self, span: SurfaceSpanId) -> Vec<SlotHandle> {
        let mut occupants = Vec::new();
        for node in self.surface_passability.section(span).nodes() {
            occupants.extend(self.movement.occupants_node(node).into_iter().flatten());
            occupants.extend_from_slice(self.nonexclusive.entries(node));
        }
        occupants.sort_unstable();
        occupants.dedup();
        occupants
    }
}
