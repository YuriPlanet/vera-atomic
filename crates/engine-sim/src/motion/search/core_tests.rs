// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{SearchClosure, compile_ini};

struct WeightedGraph {
    visits: [Visit<u8>; 4],
    closure: SearchClosure,
}

impl Graph for WeightedGraph {
    type State = u8;

    fn stamp(&self) -> u32 {
        1
    }

    fn search_closure(&self) -> SearchClosure {
        self.closure
    }

    fn visit(&mut self, state: u8) -> &mut Visit<u8> {
        &mut self.visits[usize::from(state)]
    }

    fn goal(&self, state: u8) -> bool {
        state == 3
    }

    fn heuristic(&self, _: u8) -> u64 {
        0
    }

    fn expand(
        &mut self,
        state: u8,
        _: Visit<u8>,
        _: &mut usize,
        edges: &mut Vec<Edge<u8>>,
    ) -> Result<(), SearchFailure> {
        let mut edge = |state, cost| {
            edges.push(Edge {
                state,
                cost,
                direction_bias: 0,
                via_link: false,
            });
        };
        match state {
            0 => {
                edge(2, 100);
                edge(1, 1);
            }
            1 => edge(2, 1),
            2 => edge(3, 1),
            _ => {}
        }
        Ok(())
    }
}

#[test]
fn ini_selects_discovery_once_or_legacy_relaxation() {
    for (ini, expected_path, expected_cost) in [
        ("", vec![3, 2], 101),
        ("[Pathfinding]\nSearchClosure=WriteOnce\n", vec![3, 2], 101),
        ("[Pathfinding]\nSearchClosure=Exact\n", vec![3, 2, 1], 3),
    ] {
        let closure = compile_ini("search-closure.ini", ini)
            .unwrap()
            .rules
            .pathfinding
            .search_closure;
        let mut graph = WeightedGraph {
            visits: [Visit::default(); 4],
            closure,
        };
        let mut path = Vec::new();
        let mut budget = 100;
        run(
            &mut graph,
            &mut Open::default(),
            &mut Vec::new(),
            0,
            &mut budget,
            |state, _| path.push(state),
        )
        .unwrap();
        assert_eq!(path, expected_path, "{ini}");
        assert_eq!(graph.visits[3].cost, expected_cost, "{ini}");
    }
}
