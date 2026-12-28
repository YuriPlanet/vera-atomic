// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::typed::{ConditionOp, EffectOp, TypedTables};
use super::{Diagnostic, Kind, Section, error};
use crate::Symbols;
use std::collections::{BTreeMap, BTreeSet};

type Node = (Kind, u32);
type Graph = BTreeMap<Node, Vec<Node>>;

fn graph(t: &TypedTables) -> Graph {
    let mut edges = Graph::new();
    for (id, event) in t.events.iter().enumerate() {
        if let super::EventOp::Receipt(origin, _) = event.event {
            let origin = (Kind::Event, origin.0);
            edges.entry(origin).or_default();
            edges.insert((Kind::Event, id as u32), vec![origin]);
        }
    }
    for (id, armor) in t.armors.iter().enumerate() {
        edges.insert(
            (Kind::Armor, id as u32),
            armor
                .parent
                .into_iter()
                .map(|parent| (Kind::Armor, parent.0))
                .collect(),
        );
    }
    for (id, c) in t.conditions.iter().enumerate() {
        let mut targets: Vec<_> = c.all.iter().chain(&c.any).copied().collect();
        targets.extend(c.not);
        if let Some(ConditionOp::Ref(x)) = c.op {
            targets.push(x);
        }
        edges.insert(
            (Kind::Condition, id as u32),
            targets
                .into_iter()
                .map(|x| (Kind::Condition, x.0))
                .collect(),
        );
    }
    for (id, e) in t.effects.iter().enumerate() {
        let mut targets = e.sequence.clone();
        targets.extend_from_slice(&e.set);
        if let Some(
            EffectOp::Ref(x)
            | EffectOp::VisitOwned(_, _, x)
            | EffectOp::VisitContents(_, x)
            | EffectOp::VisitAttachmentHost(_, x)
            | EffectOp::VisitAttachments(_, x)
            | EffectOp::VisitLinks(_, _, x)
            | EffectOp::Distribute(_, _, _, _, x)
            | EffectOp::Relocate(_, _, super::typed::RelocationMode::AvailableOnMismatch(x))
            | EffectOp::SearchArea(_, _, x)
            | EffectOp::SearchCells(_, _, x),
        ) = e.op
        {
            targets.push(x);
        }
        if let Some(EffectOp::ChooseWeighted(id)) = e.op {
            targets.extend(
                t.weighted_choices[id.0 as usize]
                    .choices
                    .iter()
                    .map(|choice| choice.effect),
            );
        }
        edges.insert(
            (Kind::Effect, id as u32),
            targets.into_iter().map(|x| (Kind::Effect, x.0)).collect(),
        );
    }
    edges
}

pub(super) fn acyclic(t: &TypedTables) -> bool {
    let edges = graph(t);
    let mut incoming: BTreeMap<Node, usize> = edges.keys().map(|&n| (n, 0)).collect();
    for targets in edges.values() {
        for target in targets {
            let Some(count) = incoming.get_mut(target) else {
                return false;
            };
            *count += 1;
        }
    }
    let mut ready: Vec<Node> = incoming
        .iter()
        .filter_map(|(&n, &v)| (v == 0).then_some(n))
        .collect();
    let mut visited = 0;
    while let Some(node) = ready.pop() {
        visited += 1;
        for target in &edges[&node] {
            let count = incoming.get_mut(target).expect("validated graph");
            *count -= 1;
            if *count == 0 {
                ready.push(*target);
            }
        }
    }
    visited == edges.len()
}

pub(super) fn check(
    t: &TypedTables,
    symbols: &Symbols,
    sections: &BTreeMap<(String, String), Section>,
    errors: &mut Vec<Diagnostic>,
) {
    let mut edges = graph(t);
    // Iterative Kosaraju keeps long valid chains and cycles off the call stack.
    let mut reverse: Graph = edges.keys().map(|&n| (n, Vec::new())).collect();
    for (&node, targets) in &mut edges {
        targets.sort_unstable();
        targets.dedup();
        for &target in targets.iter() {
            reverse.get_mut(&target).unwrap().push(node);
        }
    }
    let mut visited = BTreeSet::new();
    let mut finished = Vec::new();
    for &root in edges.keys() {
        if !visited.insert(root) {
            continue;
        }
        let mut stack = vec![(root, 0)];
        while let Some((node, next)) = stack.last_mut() {
            if *next == edges[node].len() {
                finished.push(*node);
                stack.pop();
            } else {
                let target = edges[node][*next];
                *next += 1;
                if visited.insert(target) {
                    stack.push((target, 0));
                }
            }
        }
    }
    visited.clear();
    let mut components = Vec::new();
    while let Some(root) = finished.pop() {
        if !visited.insert(root) {
            continue;
        }
        let mut component = Vec::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            component.push(node);
            for &target in &reverse[&node] {
                if visited.insert(target) {
                    stack.push(target);
                }
            }
        }
        component.sort_unstable();
        if component.len() > 1 || edges[&root].contains(&root) {
            components.push(component);
        }
    }
    components.sort();
    let by_id: BTreeMap<_, _> = symbols
        .entries
        .iter()
        .map(|s| ((s.kind, s.id), s))
        .collect();
    for component in components {
        let members: BTreeSet<_> = component.iter().copied().collect();
        // Every internal edge in a strongly connected component belongs to a cycle.
        // Listing the edges preserves overlapping loops without enumerating all paths.
        let mut references = Vec::new();
        for node in &component {
            for target in edges[node].iter().filter(|target| members.contains(target)) {
                let from = by_id[node];
                let to = by_id[target];
                references.push(format!(
                    "{:?}:{} -> {:?}:{}",
                    from.kind, from.name, to.kind, to.name
                ));
            }
        }
        let mut state = BTreeMap::new();
        let root = component[0];
        state.insert(root, 1);
        let mut stack = vec![(root, 0usize)];
        while let Some((node, next)) = stack.last_mut() {
            if *next == edges[node].len() {
                state.insert(*node, 2);
                stack.pop();
                continue;
            }
            let target = edges[node][*next];
            *next += 1;
            if !members.contains(&target) {
                continue;
            }
            match state.get(&target) {
                Some(1) => {
                    let symbol = by_id[node];
                    let section = &sections[&(format!("{:?}", symbol.kind), symbol.name.clone())];
                    let field = section
                        .fields
                        .values()
                        .find(|f| {
                            super::parse::list(&f.value).is_ok_and(|items| {
                                items.iter().any(|item| {
                                    *item == by_id[&target].name
                                        || super::parse::call(item).is_ok_and(|(_, args)| {
                                            args.contains(&by_id[&target].name.as_str())
                                        })
                                })
                            })
                        })
                        .map(|f| &f.location)
                        .unwrap_or(&section.location);
                    let start = stack.iter().position(|(n, _)| *n == target).unwrap();
                    let mut path: Vec<_> = stack[start..]
                        .iter()
                        .map(|(n, _)| format!("{:?}:{}", by_id[n].kind, by_id[n].name))
                        .collect();
                    path.push(format!("{:?}:{}", by_id[&target].kind, by_id[&target].name));
                    errors.push(error(
                        &field.source,
                        &field.section,
                        field.line,
                        format!(
                            "eager composition cycle: {}. Cyclic references: {}",
                            path.join(" -> "),
                            references.join(", ")
                        ),
                    ));
                    break;
                }
                Some(2) => {}
                _ => {
                    state.insert(target, 1);
                    stack.push((target, 0));
                }
            }
        }
    }
}
