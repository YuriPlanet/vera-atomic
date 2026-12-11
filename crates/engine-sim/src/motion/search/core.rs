// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared deterministic, budgeted A* executor for navigation graphs.
use super::SearchFailure;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Clone, Copy)]
pub(super) struct Visit<S> {
    pub stamp: u32,
    pub cost: u64,
    pub parent: Option<S>,
    pub via_link: bool,
    pub expanded: bool,
}

impl<S> Default for Visit<S> {
    fn default() -> Self {
        Self {
            stamp: 0,
            cost: 0,
            parent: None,
            via_link: false,
            expanded: false,
        }
    }
}

struct Arrival<S> {
    visit: Visit<S>,
    next: usize,
    heading: u8,
}

/// Keep the direct index for ordinary visits and allocate arrival headings
/// only for cells reached by the active search.
pub(super) struct DirectionalVisits<S> {
    heads: Vec<(u32, usize)>,
    arrivals: Vec<Arrival<S>>,
}

impl<S> Default for DirectionalVisits<S> {
    fn default() -> Self {
        Self {
            heads: Vec::new(),
            arrivals: Vec::new(),
        }
    }
}

impl<S> DirectionalVisits<S> {
    pub fn begin(&mut self, slots: usize, reset: bool) {
        self.heads.resize(slots, (0, 0));
        if reset {
            self.heads.fill((0, 0));
        }
        self.arrivals.clear();
    }

    pub fn visit(&mut self, index: usize, stamp: u32, heading: u8) -> &mut Visit<S> {
        let head = &mut self.heads[index];
        if head.0 != stamp {
            *head = (stamp, 0);
        }
        let mut link = head.1;
        while link != 0 {
            let arrival = &self.arrivals[link - 1];
            if arrival.heading == heading {
                return &mut self.arrivals[link - 1].visit;
            }
            link = arrival.next;
        }
        self.arrivals.push(Arrival {
            visit: Visit::default(),
            next: head.1,
            heading,
        });
        head.1 = self.arrivals.len();
        &mut self.arrivals[head.1 - 1].visit
    }
}

type Node<S> = Reverse<(u64, u64, u8, u64, S, u64)>;
pub(super) type Open<S> = BinaryHeap<Node<S>>;

// Hold the best generated child outside the heap, preserving the complete
// existing ordering key when choosing between it and the heap root.
fn offer<S: Ord>(held: &mut Option<Node<S>>, open: &mut Open<S>, node: Node<S>) {
    match held {
        Some(best) if node > *best => open.push(std::mem::replace(best, node)),
        Some(_) => open.push(node),
        None => *held = Some(node),
    }
}

fn next<S: Ord>(held: &mut Option<Node<S>>, open: &mut Open<S>) -> Option<Node<S>> {
    match held.take() {
        Some(best) => match open.peek_mut() {
            Some(mut root) if *root >= best => Some(std::mem::replace(&mut *root, best)),
            _ => Some(best),
        },
        None => open.pop(),
    }
}

pub(super) struct Edge<S> {
    pub state: S,
    pub cost: u64,
    pub direction_bias: u8,
    pub via_link: bool,
}

pub(super) trait Graph {
    type State: Copy + Ord;
    fn stamp(&self) -> u32;
    fn search_closure(&self) -> engine_schema::SearchClosure;
    fn popped(&mut self) {}
    fn visit(&mut self, state: Self::State) -> &mut Visit<Self::State>;
    fn goal(&self, state: Self::State) -> bool;
    fn heuristic(&self, state: Self::State) -> u64;
    fn expand(
        &mut self,
        state: Self::State,
        visit: Visit<Self::State>,
        remaining: &mut usize,
        edges: &mut Vec<Edge<Self::State>>,
    ) -> Result<(), SearchFailure>;
}

pub(super) fn run<G: Graph>(
    graph: &mut G,
    open: &mut Open<G::State>,
    edges: &mut Vec<Edge<G::State>>,
    start: G::State,
    remaining: &mut usize,
    mut emit: impl FnMut(G::State, bool),
) -> Result<(), SearchFailure> {
    let stamp = graph.stamp();
    let closure = graph.search_closure();
    *graph.visit(start) = Visit {
        stamp,
        cost: 0,
        parent: None,
        via_link: false,
        expanded: false,
    };
    let h = graph.heuristic(start);
    open.push(Reverse((h, h, 0, 0, start, 0)));
    let mut sequence = 0_u64;
    let mut held = None;
    while held.is_some() || !open.is_empty() {
        *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
        let Reverse((_, _, _, _, state, cost)) = next(&mut held, open).expect("nonempty open set");
        graph.popped();
        let visit = {
            let visit = graph.visit(state);
            if visit.stamp != stamp || visit.cost != cost {
                continue;
            }
            if closure == engine_schema::SearchClosure::ExpandOnce {
                visit.expanded = true;
            }
            *visit
        };
        if graph.goal(state) {
            let mut cursor = state;
            while let Some(parent) = graph.visit(cursor).parent {
                emit(cursor, graph.visit(cursor).via_link);
                cursor = parent;
            }
            return Ok(());
        }
        edges.clear();
        graph.expand(state, visit, remaining, edges)?;
        for edge in edges.drain(..) {
            let next_cost = cost.saturating_add(edge.cost);
            let next_visit = graph.visit(edge.state);
            if next_visit.stamp == stamp
                && (closure == engine_schema::SearchClosure::WriteOnce
                    || (closure == engine_schema::SearchClosure::ExpandOnce && next_visit.expanded)
                    || next_cost >= next_visit.cost)
            {
                continue;
            }
            *next_visit = Visit {
                stamp,
                cost: next_cost,
                parent: Some(state),
                via_link: edge.via_link,
                expanded: false,
            };
            let h = graph.heuristic(edge.state);
            sequence = sequence.checked_add(1).ok_or(SearchFailure::Budget)?;
            offer(
                &mut held,
                open,
                Reverse((
                    next_cost.saturating_add(h),
                    h,
                    edge.direction_bias,
                    sequence,
                    edge.state,
                    next_cost,
                )),
            );
        }
    }
    Err(SearchFailure::NoPath)
}

#[cfg(test)]
#[path = "core_tests.rs"]
mod tests;
