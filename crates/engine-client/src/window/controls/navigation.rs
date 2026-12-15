// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Keep only generation handles between key presses. Categories are re-sampled
//! from the observer's current packet, so repairs and promotions apply at once.
use super::{Action, Handle};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Navigation {
    kind: Option<Action>,
    source: BTreeSet<Handle>,
    last: BTreeSet<Handle>,
    category: Option<usize>,
}

impl Navigation {
    pub(super) fn apply(
        &mut self,
        kind: Action,
        selected: &mut BTreeSet<Handle>,
        candidates: BTreeMap<Handle, (usize, bool)>,
        append: bool,
    ) {
        let continuing = self.kind == Some(kind) && self.last == *selected;
        if kind == Action::Combat {
            let screen: BTreeSet<_> = candidates
                .iter()
                .filter_map(|(&h, &(_, visible))| visible.then_some(h))
                .collect();
            let targets = if screen.is_empty() || continuing && screen.is_subset(selected) {
                candidates.into_keys().collect()
            } else {
                screen
            };
            if !targets.is_empty() {
                if append {
                    selected.extend(targets)
                } else {
                    *selected = targets
                }
            }
            self.source.clear();
            self.category = None;
        } else {
            if !continuing {
                self.category = None;
                self.source = candidates
                    .iter()
                    .filter_map(|(&h, &(_, visible))| {
                        (if selected.is_empty() {
                            visible
                        } else {
                            selected.contains(&h)
                        })
                        .then_some(h)
                    })
                    .collect();
            } else {
                self.source.retain(|id| candidates.contains_key(id));
            }
            let levels = self
                .source
                .iter()
                .map(|id| candidates[id].0)
                .collect::<BTreeSet<_>>();
            let Some(&next) = levels
                .iter()
                .find(|&&k| self.category.is_none_or(|prev| k > prev))
                .or_else(|| levels.first())
            else {
                *self = Self::default();
                return;
            };
            if !continuing || !append {
                selected.clear()
            }
            selected.extend(
                self.source
                    .iter()
                    .filter(|id| candidates[id].0 == next)
                    .copied(),
            );
            self.category = Some(next);
        }
        self.last.clone_from(selected);
        self.kind = Some(kind);
    }
}

#[test]
fn scope_and_category_continue_only_for_an_unchanged_selection() {
    let mut nav = Navigation::default();
    let [a, b, c, d] = [1, 2, 3, 4].map(Handle);
    let mut candidates = BTreeMap::from([
        (a, (0, true)),
        (b, (1, true)),
        (c, (2, true)),
        (d, (2, false)),
    ]);
    let mut selection = BTreeSet::new();
    for (shift, want) in [
        (false, vec![a]),
        (true, vec![a, b]),
        (false, vec![c]),
        (false, vec![a]),
    ] {
        nav.apply(Action::Health, &mut selection, candidates.clone(), shift);
        assert_eq!(selection.iter().copied().collect::<Vec<_>>(), want);
    }
    candidates.remove(&b);
    nav.apply(Action::Health, &mut selection, candidates.clone(), false);
    assert_eq!(selection, BTreeSet::from([c]));
    selection = BTreeSet::from([a, d]);
    nav.apply(Action::Rank, &mut selection, candidates.clone(), false);
    assert_eq!(selection, BTreeSet::from([a]));
    nav.apply(Action::Rank, &mut selection, candidates.clone(), false);
    assert_eq!(selection, BTreeSet::from([d]));
    nav.apply(Action::Combat, &mut selection, candidates.clone(), false);
    assert_eq!(selection, BTreeSet::from([a, c]));
    nav.apply(Action::Combat, &mut selection, candidates, false);
    assert_eq!(selection, BTreeSet::from([a, c, d]));
}
