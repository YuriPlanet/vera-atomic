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
        (
            "[Pathfinding]\nSearchClosure=ExpandOnce\n",
            vec![3, 2, 1],
            3,
        ),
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

struct ReopenGraph {
    visits: [Visit<u8>; 5],
    closure: SearchClosure,
    expanded: Vec<u8>,
    multiple_improvements: bool,
}

impl Graph for ReopenGraph {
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
        state == 4
    }
    fn heuristic(&self, state: u8) -> u64 {
        match state {
            2 if !self.multiple_improvements => 20,
            4 => 1_000,
            _ => 0,
        }
    }
    fn expand(
        &mut self,
        state: u8,
        _: Visit<u8>,
        _: &mut usize,
        edges: &mut Vec<Edge<u8>>,
    ) -> Result<(), SearchFailure> {
        self.expanded.push(state);
        let neighbors: &[(u8, u64)] = match state {
            0 => &[(1, 100), (2, 1), (3, 2)],
            2 if self.multiple_improvements => &[(1, 60)],
            2 => &[(1, 1)],
            3 => &[(1, 10)],
            1 => &[(4, 100)],
            _ => &[],
        };
        edges.extend(neighbors.iter().map(|&(state, cost)| Edge {
            state,
            cost,
            direction_bias: 0,
            via_link: false,
        }));
        Ok(())
    }
}

#[test]
fn expand_once_improves_open_nodes_but_does_not_reopen_expanded_nodes() {
    for (closure, goal_cost, expanded) in [
        (SearchClosure::WriteOnce, 200, vec![0, 3, 2, 1]),
        (SearchClosure::ExpandOnce, 112, vec![0, 3, 1, 2]),
        (SearchClosure::Exact, 102, vec![0, 3, 1, 2, 1]),
    ] {
        let mut graph = ReopenGraph {
            visits: [Visit::default(); 5],
            closure,
            expanded: Vec::new(),
            multiple_improvements: false,
        };
        let mut budget = 100;
        run(
            &mut graph,
            &mut Open::default(),
            &mut Vec::new(),
            0,
            &mut budget,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(graph.visits[4].cost, goal_cost, "{closure:?}");
        assert_eq!(graph.expanded, expanded, "{closure:?}");
    }
}

#[test]
fn multiple_improvements_leave_stale_entries_budgeted() {
    for (budget, succeeds) in [(6, false), (7, true)] {
        let mut graph = ReopenGraph {
            visits: [Visit::default(); 5],
            closure: SearchClosure::ExpandOnce,
            expanded: Vec::new(),
            multiple_improvements: true,
        };
        let mut remaining = budget;
        let result = run(
            &mut graph,
            &mut Open::default(),
            &mut Vec::new(),
            0,
            &mut remaining,
            |_, _| {},
        );
        assert_eq!(result.is_ok(), succeeds);
        assert_eq!(remaining, 0);
        assert_eq!(graph.expanded, vec![0, 2, 3, 1]);
        assert_eq!(graph.visits[4].cost, 112);
    }
}

#[test]
fn held_nodes_preserve_full_heap_order() {
    let nodes = [
        Reverse((10, 4, 2, 1, 1_u8, 6)),
        Reverse((10, 3, 3, 2, 2, 7)),
        Reverse((10, 3, 1, 3, 3, 7)),
        Reverse((9, 8, 1, 4, 4, 1)),
    ];
    let mut baseline = Open::from(nodes);
    let expected: Vec<_> = std::iter::from_fn(|| baseline.pop()).collect();
    let mut open = Open::default();
    let mut held = None;
    for node in nodes {
        offer(&mut held, &mut open, node);
    }
    let actual: Vec<_> = std::iter::from_fn(|| next(&mut held, &mut open)).collect();
    assert_eq!(actual, expected);
}

#[test]
fn saturated_path_cost_still_reaches_the_goal() {
    struct Saturated([Visit<u8>; 3]);
    impl Graph for Saturated {
        type State = u8;
        fn stamp(&self) -> u32 {
            1
        }
        fn search_closure(&self) -> SearchClosure {
            SearchClosure::ExpandOnce
        }
        fn visit(&mut self, state: u8) -> &mut Visit<u8> {
            &mut self.0[usize::from(state)]
        }
        fn goal(&self, state: u8) -> bool {
            state == 2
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
            let cost = match state {
                0 => u64::MAX - 1,
                1 => 10,
                _ => return Ok(()),
            };
            edges.push(Edge {
                state: state + 1,
                cost,
                direction_bias: 0,
                via_link: false,
            });
            Ok(())
        }
    }
    let mut graph = Saturated([Visit::default(); 3]);
    let mut path = Vec::new();
    run(
        &mut graph,
        &mut Open::default(),
        &mut Vec::new(),
        0,
        &mut 3,
        |state, _| path.push(state),
    )
    .unwrap();
    assert_eq!(path, [2, 1]);
    assert_eq!(graph.0[2].cost, u64::MAX);
}
