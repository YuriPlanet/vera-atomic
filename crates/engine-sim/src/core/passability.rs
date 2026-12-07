// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Mutable passability for authored surface spans. Node flags are derived from
//! canonical span flags; base terrain does not allocate or consult this table.
use crate::{Rules, Sim, SlotHandle, hash::Fnv};
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode};
use engine_schema::SurfaceSpanId;

pub(crate) struct SurfacePassability {
    spans: Vec<bool>,
    enabled_nodes: Vec<bool>,
}

impl SurfacePassability {
    pub(crate) fn new(rules: &Rules, map: Option<&StaticMap>) -> Self {
        Self {
            spans: vec![true; rules.surface_spans.len()],
            enabled_nodes: if rules.surface_spans.is_empty() {
                Vec::new()
            } else {
                vec![true; map.map_or(0, StaticMap::node_slots)]
            },
        }
    }

    pub(crate) fn enabled(&self, map: &StaticMap, node: SurfaceNode) -> bool {
        node.surface.0 == 0
            || map.node_index(node).is_some_and(|index| {
                self.enabled_nodes.get(index.as_usize()).copied().unwrap_or(true)
            })
    }

    pub(crate) fn span_enabled(&self, span: SurfaceSpanId) -> bool {
        self.spans[span.0 as usize]
    }

    pub(crate) fn set(&mut self, rules: &Rules, map: &StaticMap, id: SurfaceSpanId, enabled: bool) {
        self.spans[id.0 as usize] = enabled;
        for node in span_nodes(rules, id) {
            let index = map.node_index(node).expect("validated surface span");
            self.enabled_nodes[index.as_usize()] = enabled;
        }
    }

    pub(crate) fn hash(&self, hash: &mut Fnv) {
        hash.u64(self.spans.len() as u64);
        for enabled in &self.spans {
            hash.u8(u8::from(*enabled));
        }
    }
}

pub(crate) fn span_nodes(rules: &Rules, id: SurfaceSpanId) -> impl Iterator<Item = SurfaceNode> + '_ {
    let span = &rules.surface_spans[id.0 as usize];
    (span.from.1..=span.to.1).flat_map(move |y| {
        (span.from.0..=span.to.0).map(move |x| SurfaceNode {
            surface: SurfaceId(span.surface_id),
            cell: CellCoord { x, y },
        })
    })
}

impl Sim {
    pub(crate) fn surface_enabled(&self, node: SurfaceNode) -> bool {
        self.map.as_deref().is_none_or(|map| self.surface_passability.enabled(map, node))
    }

    /// Both in-flight leases and nonexclusive or footprint occupants are included.
    pub(crate) fn surface_span_occupants(&self, span: SurfaceSpanId) -> Vec<SlotHandle> {
        let mut occupants = Vec::new();
        for node in span_nodes(&self.rules, span) {
            occupants.extend(self.movement.occupants_node(node).into_iter().flatten());
            occupants.extend_from_slice(self.nonexclusive.entries(node));
        }
        occupants.sort_unstable();
        occupants.dedup();
        occupants
    }
}
