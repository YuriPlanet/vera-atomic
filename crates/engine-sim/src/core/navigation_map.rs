// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Assemble authored navigation surfaces once, before runtime subsystems initialize.
use std::sync::Arc;

use engine_map::{
    CellCoord, StaticMap, SurfaceCell, SurfaceId, SurfaceLink, SurfaceNode, TerrainCell,
};
use engine_schema::{Rules, SurfacePoint};

/// Identifies the compiled navigation definition rejected during initialization.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NavigationInitError {
    Span {
        index: usize,
        problem: NavigationProblem,
    },
    Link {
        index: usize,
        problem: NavigationProblem,
    },
    ExistingTopology,
    Capacity,
    InvalidTopology,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NavigationProblem {
    RequiresMap,
    OutsideMap,
    Duplicate,
    Invalid,
    MissingOrBlockedEndpoint,
}

fn node(point: SurfacePoint) -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(point.surface_id),
        cell: CellCoord {
            x: point.x,
            y: point.y,
        },
    }
}

pub(super) fn assemble(
    rules: &Rules,
    map: Option<Arc<StaticMap>>,
) -> Result<Option<Arc<StaticMap>>, NavigationInitError> {
    if rules.surface_spans.is_empty() && rules.surface_links.is_empty() {
        return Ok(map);
    }
    let map = match map {
        Some(map) => map,
        None if !rules.surface_spans.is_empty() => {
            return Err(NavigationInitError::Span {
                index: 0,
                problem: NavigationProblem::RequiresMap,
            });
        }
        None => {
            return Err(NavigationInitError::Link {
                index: 0,
                problem: NavigationProblem::RequiresMap,
            });
        }
    };
    let bounds = map.bounds();
    // Bound the aggregate before allocating or expanding any authored span.
    let mut total = map.additional_surface_count();
    for (index, span) in rules.surface_spans.iter().enumerate() {
        let reject = |problem| NavigationInitError::Span { index, problem };
        let Some(bounds) = bounds else {
            return Err(reject(NavigationProblem::OutsideMap));
        };
        let from = CellCoord {
            x: span.from.0,
            y: span.from.1,
        };
        let to = CellCoord {
            x: span.to.0,
            y: span.to.1,
        };
        if span.surface_id == 0 || from.x > to.x || from.y > to.y {
            return Err(reject(NavigationProblem::Invalid));
        }
        if bounds.index(from).is_none() || bounds.index(to).is_none() {
            return Err(reject(NavigationProblem::OutsideMap));
        }
        let width = (i64::from(to.x) - i64::from(from.x) + 1) as usize;
        let height = (i64::from(to.y) - i64::from(from.y) + 1) as usize;
        total = width
            .checked_mul(height)
            .and_then(|n| total.checked_add(n))
            .ok_or(NavigationInitError::Capacity)?;
        if total > map.surface_cell_capacity() {
            return Err(NavigationInitError::Capacity);
        }
    }
    let mut spans: Vec<_> = rules.surface_spans.iter().enumerate().collect();
    spans.sort_unstable_by_key(|(index, span)| (span.surface_id, *index));
    let mut cells = Vec::with_capacity(total);
    let mut seen = Vec::new();
    let mut current = None;
    for (index, span) in spans {
        let reject = |problem| NavigationInitError::Span { index, problem };
        let bounds = bounds.expect("span bounds validated before expansion");
        let from = CellCoord {
            x: span.from.0,
            y: span.from.1,
        };
        let to = CellCoord {
            x: span.to.0,
            y: span.to.1,
        };
        if current != Some(span.surface_id) {
            seen = vec![false; bounds.len()];
            current = Some(span.surface_id);
        }
        for y in from.y..=to.y {
            for x in from.x..=to.x {
                let cell = CellCoord { x, y };
                let slot = bounds.index(cell).expect("checked rectangle").as_usize();
                if map.cell(cell).is_none() {
                    return Err(reject(NavigationProblem::OutsideMap));
                }
                if map
                    .surface_cell(SurfaceNode {
                        surface: SurfaceId(span.surface_id),
                        cell,
                    })
                    .is_some()
                {
                    return Err(NavigationInitError::ExistingTopology);
                }
                if seen[slot] {
                    return Err(reject(NavigationProblem::Duplicate));
                }
                seen[slot] = true;
                cells.push(SurfaceCell {
                    node: SurfaceNode {
                        surface: SurfaceId(span.surface_id),
                        cell,
                    },
                    terrain: TerrainCell {
                        ramp: 0,
                        height: span.height,
                        blocked: false,
                        edges: 15,
                        land_type: span.land_type as u8,
                    },
                });
            }
        }
    }
    cells.sort_unstable_by_key(|cell| cell.node);
    let exists = |node: SurfaceNode| {
        if node.surface.0 == 0 {
            map.cell(node.cell).is_some_and(|cell| !cell.blocked)
        } else {
            map.surface_cell(node).is_some_and(|v| !v.blocked)
                || cells.binary_search_by_key(&node, |cell| cell.node).is_ok()
        }
    };
    let mut indexed_links: Vec<_> = rules
        .surface_links
        .iter()
        .enumerate()
        .map(|(index, link)| {
            (
                index,
                SurfaceLink {
                    from: node(link.from),
                    to: node(link.to),
                    entry_mask: link.entry_mask,
                    transit_ticks: link.transit_ticks,
                },
            )
        })
        .collect();
    indexed_links.sort_unstable_by_key(|(index, link)| (link.from, link.to, *index));
    let mut previous = None;
    for &(index, link) in &indexed_links {
        let reject = |problem| NavigationInitError::Link { index, problem };
        if link.from == link.to || link.entry_mask == 0 {
            return Err(reject(NavigationProblem::Invalid));
        }
        if !exists(link.from) || !exists(link.to) {
            return Err(reject(NavigationProblem::MissingOrBlockedEndpoint));
        }
        if map
            .surface_links(link.from)
            .iter()
            .any(|orig| orig.to == link.to)
        {
            return Err(NavigationInitError::ExistingTopology);
        }
        if previous == Some((link.from, link.to)) {
            return Err(reject(NavigationProblem::Duplicate));
        }
        previous = Some((link.from, link.to));
    }
    let links = indexed_links.into_iter().map(|(_, link)| link).collect();
    let map = Arc::try_unwrap(map).unwrap_or_else(|map| (*map).clone());
    map.with_rule_topology(cells, links)
        .map(Arc::new)
        .map(Some)
        .map_err(|_| NavigationInitError::InvalidTopology)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HouseSetup, InitialScene, Sim};

    const BRIDGE: &str = "[SurfaceSpan:Bridge]\nSurfaceId=1\nFrom=0,0\nTo=1,0\nHeight=2\nLandType=Road\n[SurfaceLink:Up]\nFrom=0,0,0\nTo=0,0,1\nEntryDirections=E\n";

    fn rules(ini: &str) -> Rules {
        engine_schema::compile_ini("navigation.ini", ini)
            .unwrap()
            .rules
    }

    fn map() -> Arc<StaticMap> {
        Arc::new(
            StaticMap::from_cells(
                (0..3)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        )
    }

    fn house() -> Vec<HouseSetup> {
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }]
    }

    #[test]
    fn normal_and_scene_entry_assemble_once_and_flat_map_is_unchanged() {
        let base = map();
        let flat = Sim::try_new_on_map(rules(""), house(), Arc::clone(&base)).unwrap();
        assert!(Arc::ptr_eq(flat.map.as_ref().unwrap(), &base));
        let normal = Sim::try_new_on_map(rules(BRIDGE), house(), Arc::clone(&base)).unwrap();
        let scene = Sim::try_start_on_map(
            rules(BRIDGE),
            house(),
            Arc::clone(&base),
            &InitialScene::default(),
            &[],
        )
        .unwrap();
        let assembled = normal.map.as_ref().unwrap();
        let deck = SurfaceNode {
            surface: SurfaceId(1),
            cell: CellCoord { x: 0, y: 0 },
        };
        assert_eq!(assembled.surface_cell(deck).unwrap().height, 2);
        assert_eq!(
            assembled.surface_links(node(SurfacePoint {
                x: 0,
                y: 0,
                surface_id: 0
            }))[0]
                .to,
            deck
        );
        assert_eq!(
            assembled.fingerprint(),
            scene.map.as_ref().unwrap().fingerprint()
        );
        assert_ne!(assembled.fingerprint(), base.fingerprint());
        assert_eq!(base.node_slots(), 3);
    }

    #[test]
    fn rejects_missing_map_invalid_bounds_duplicates_and_missing_endpoints() {
        let error = Sim::try_new(rules(BRIDGE), 1).err().unwrap();
        assert_eq!(
            error.navigation,
            Some(NavigationInitError::Span {
                index: 0,
                problem: NavigationProblem::RequiresMap
            })
        );
        let cases = [
            (
                "[SurfaceSpan:A]\nSurfaceId=1\nFrom=2147483646,0\nTo=2147483647,0\nHeight=0\nLandType=Clear\n",
                NavigationInitError::Span {
                    index: 0,
                    problem: NavigationProblem::OutsideMap,
                },
            ),
            (
                "[SurfaceSpan:A]\nSurfaceId=1\nFrom=1,0\nTo=1,0\nHeight=0\nLandType=Clear\n[SurfaceSpan:B]\nSurfaceId=1\nFrom=1,0\nTo=1,0\nHeight=0\nLandType=Clear\n",
                NavigationInitError::Span {
                    index: 1,
                    problem: NavigationProblem::Duplicate,
                },
            ),
            (
                "[SurfaceSpan:A]\nSurfaceId=1\nFrom=0,0\nTo=1,0\nHeight=0\nLandType=Clear\n[SurfaceSpan:B]\nSurfaceId=2\nFrom=1,0\nTo=2,0\nHeight=0\nLandType=Clear\n",
                NavigationInitError::Capacity,
            ),
            (
                "[SurfaceLink:A]\nFrom=0,0,0\nTo=1,0,1\n",
                NavigationInitError::Link {
                    index: 0,
                    problem: NavigationProblem::MissingOrBlockedEndpoint,
                },
            ),
        ];
        for (ini, expected) in cases {
            let error = Sim::try_new_on_map(rules(ini), house(), map())
                .err()
                .unwrap();
            assert_eq!(error.navigation, Some(expected));
        }
    }

    #[test]
    fn combine_independent_topology_and_reject_duplicate_cells_or_links() {
        let ini = "[SurfaceLink:A]\nFrom=0,0,0\nTo=1,0,1\n";
        let error = Sim::try_new(rules(ini), 1).err().unwrap();
        assert_eq!(
            error.navigation,
            Some(NavigationInitError::Link {
                index: 0,
                problem: NavigationProblem::RequiresMap
            })
        );
        let error =
            Sim::try_start_on_map(rules(ini), house(), map(), &InitialScene::default(), &[])
                .err()
                .unwrap();
        assert!(
            matches!(error, crate::SceneInitError::Rules(error) if error.navigation == Some(NavigationInitError::Link { index: 0, problem: NavigationProblem::MissingOrBlockedEndpoint }))
        );
        let base = map();
        let existing = base
            .as_ref()
            .clone()
            .with_topology(
                vec![],
                vec![SurfaceLink {
                    from: SurfaceNode {
                        surface: SurfaceId(0),
                        cell: CellCoord { x: 0, y: 0 },
                    },
                    to: SurfaceNode {
                        surface: SurfaceId(0),
                        cell: CellCoord { x: 1, y: 0 },
                    },
                    entry_mask: u8::MAX,
                    transit_ticks: 0,
                }],
            )
            .unwrap();
        let existing = Arc::new(existing);
        let duplicate = "[SurfaceLink:Same]\nFrom=0,0,0\nTo=1,0,0\n";
        let error = Sim::try_new_on_map(rules(duplicate), house(), existing.clone())
            .err()
            .unwrap();
        assert_eq!(
            error.navigation,
            Some(NavigationInitError::ExistingTopology)
        );
        let joined = assemble(&rules(BRIDGE), Some(existing.clone()))
            .unwrap()
            .unwrap();
        assert_eq!(existing.additional_surface_count(), 0);
        assert_eq!(joined.additional_surface_count(), 2);
        let start = SurfaceNode {
            surface: SurfaceId(0),
            cell: CellCoord { x: 0, y: 0 },
        };
        assert_eq!(joined.surface_links(start).len(), 2);
        let reverse = "[SurfaceLink:Down]\nFrom=0,0,1\nTo=0,0,0\n";
        assert!(Sim::try_new_on_map(rules(reverse), house(), joined.clone()).is_ok());
        // A complete second copy exceeds the 3-cell aggregate before expansion.
        let error = Sim::try_new_on_map(rules(BRIDGE), house(), joined.clone())
            .err()
            .unwrap();
        assert_eq!(error.navigation, Some(NavigationInitError::Capacity));
        let one = BRIDGE.replace("To=1,0\n", "To=0,0\n");
        let error = Sim::try_new_on_map(rules(&one), house(), joined)
            .err()
            .unwrap();
        assert_eq!(
            error.navigation,
            Some(NavigationInitError::ExistingTopology)
        );
    }
}
