// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, deterministic layered formation assignment.
use super::*;

pub(super) struct Candidate {
    pub(super) cell: CellCoord,
    pub(super) snapshot: CellSnapshot,
    pub(super) edges: Vec<(usize, bool)>,
    pub(super) assigned: Vec<usize>,
}

pub(super) struct FormationActors<'a> {
    pub(super) entities: &'a [SlotHandle],
    pub(super) accesses: &'a [GroundAccess],
    pub(super) shared: &'a [bool],
}

pub(super) struct WaitingActors {
    pub(super) head: Option<usize>,
    pub(super) next: Vec<Option<usize>>,
    pub(super) previous: Vec<Option<usize>>,
}

impl WaitingActors {
    pub(super) fn new(count: usize) -> Self {
        Self {
            head: (count != 0).then_some(0),
            next: (0..count)
                .map(|index| (index + 1 < count).then_some(index + 1))
                .collect(),
            previous: (0..count).map(|index| index.checked_sub(1)).collect(),
        }
    }

    pub(super) fn remove(&mut self, actor: usize) {
        let previous = self.previous[actor];
        let next = self.next[actor];
        if let Some(previous) = previous {
            self.next[previous] = next;
        } else {
            self.head = next;
        }
        if let Some(next) = next {
            self.previous[next] = previous;
        }
        self.next[actor] = None;
        self.previous[actor] = None;
    }
}

#[derive(Default)]
pub(super) struct AugmentWork {
    queue: VecDeque<usize>,
    parent: Vec<Option<(usize, usize)>>,
    seen: Vec<u32>,
    stamp: u32,
}

impl AugmentWork {
    fn begin(&mut self, count: usize, root: usize) {
        self.parent.resize(count, None);
        self.seen.resize(count, 0);
        if self.stamp == u32::MAX {
            self.seen.fill(0);
            self.stamp = 0;
        }
        self.stamp += 1;
        self.queue.clear();
        self.queue.push_back(root);
        self.seen[root] = self.stamp;
    }
}

pub(super) fn cached_edge(
    candidate: &mut Candidate,
    actor: usize,
    remaining: &mut usize,
    evaluate: &mut impl FnMut(usize, CellCoord, &mut usize) -> Result<bool, ()>,
) -> Result<bool, ()> {
    match candidate
        .edges
        .binary_search_by_key(&actor, |&(index, _)| index)
    {
        Ok(index) => Ok(candidate.edges[index].1),
        Err(index) => {
            let value = evaluate(actor, candidate.cell, remaining)?;
            *remaining = remaining
                .checked_sub(candidate.edges.len() - index)
                .ok_or(())?;
            candidate.edges.insert(index, (actor, value));
            Ok(value)
        }
    }
}

pub(super) fn available_after_removing(
    candidate: &Candidate,
    actor: usize,
    removed: Option<usize>,
    actors: &FormationActors<'_>,
) -> bool {
    if actors.shared[actor] {
        return true;
    }
    let mut snapshot = candidate.snapshot;
    for &other in &candidate.assigned {
        if Some(other) == removed || actors.shared[other] {
            continue;
        }
        let Some(slot) = snapshot.select(actors.accesses[other], None) else {
            return false;
        };
        if !snapshot.reserve(actors.entities[other], actors.accesses[other], slot) {
            return false;
        }
    }
    snapshot.select(actors.accesses[actor], None).is_some()
}

pub(super) fn augment(
    root: usize,
    candidates: &mut [Candidate],
    assignments: &mut [Option<usize>],
    actors: &FormationActors<'_>,
    remaining: &mut usize,
    evaluate: &mut impl FnMut(usize, CellCoord, &mut usize) -> Result<bool, ()>,
    work: &mut AugmentWork,
) -> Result<bool, ()> {
    work.begin(actors.entities.len(), root);
    let mut found = None;
    while let Some(actor) = work.queue.pop_front() {
        for (index, candidate) in candidates.iter_mut().enumerate() {
            *remaining = remaining.checked_sub(1).ok_or(())?;
            if assignments[actor] == Some(index)
                || !cached_edge(candidate, actor, remaining, evaluate)?
            {
                continue;
            }
            if available_after_removing(candidate, actor, None, actors) {
                found = Some((actor, index));
                break;
            }
            for &other in &candidate.assigned {
                *remaining = remaining.checked_sub(1).ok_or(())?;
                if work.seen[other] != work.stamp
                    && available_after_removing(candidate, actor, Some(other), actors)
                {
                    work.seen[other] = work.stamp;
                    work.parent[other] = Some((actor, index));
                    work.queue.push_back(other);
                }
            }
        }
        if found.is_some() {
            break;
        }
    }
    let Some((mut actor, mut destination)) = found else {
        return Ok(false);
    };
    loop {
        if let Some(old) = assignments[actor]
            && !actors.shared[actor]
        {
            let index = candidates[old]
                .assigned
                .iter()
                .position(|&value| value == actor)
                .expect("assigned actor");
            *remaining = remaining
                .checked_sub(candidates[old].assigned.len() - index - 1)
                .ok_or(())?;
            candidates[old].assigned.remove(index);
        }
        if !actors.shared[actor] {
            candidates[destination].assigned.push(actor);
        }
        assignments[actor] = Some(destination);
        if actor != root {
            let (previous, next) = work.parent[actor].expect("augment parent");
            actor = previous;
            destination = next;
        } else {
            break;
        }
    }
    Ok(true)
}
