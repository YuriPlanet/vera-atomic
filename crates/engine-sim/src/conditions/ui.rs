// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Condition, MAX_VISITS, Rules};
use engine_schema::{ConditionDef, ConditionId};

#[derive(Clone, Copy)]
struct Check {
    work: usize,
    frontier: Option<usize>,
    stack: Option<usize>,
    supported: bool,
}

impl Check {
    fn leaf(work: usize, supported: bool) -> Self {
        Self {
            work,
            frontier: None,
            stack: None,
            supported,
        }
    }

    fn append(&mut self, next: Self, pending: usize) {
        self.frontier = self.frontier.max(
            next.frontier
                .map(|n| self.work.saturating_add(n).saturating_add(pending)),
        );
        self.stack = self
            .stack
            .max(next.stack.map(|n| n.saturating_add(pending)));
        self.work = self.work.saturating_add(next.work);
        self.supported = next.supported;
    }

    fn debit(self, pending: usize, budget: &mut usize) -> Option<Result<(), bool>> {
        if self.work == usize::MAX
            || *budget < self.work
            || self
                .frontier
                .is_some_and(|n| n > budget.saturating_sub(pending) || pending > *budget)
            || self
                .stack
                .is_some_and(|n| n.saturating_add(pending) > MAX_VISITS)
        {
            return None;
        }
        *budget -= self.work;
        Some(self.supported.then_some(()).ok_or(false))
    }
}

#[derive(Clone, Copy)]
struct Named {
    check: Check,
    direct: Option<Check>,
}

fn group(def: &ConditionDef) -> &[ConditionId] {
    if def.all.is_empty() {
        &def.any
    } else {
        &def.all
    }
}

/// One summary per reachable authored condition and UI context, even when the
/// same subtree is reached repeatedly through differently named wrappers.
pub(crate) struct UiConditions(Vec<Option<Named>>);

impl UiConditions {
    pub(crate) fn new(count: usize) -> Self {
        Self(vec![None; count])
    }

    pub(crate) fn button(
        &mut self,
        rules: &Rules,
        lists: [&[Condition]; 2],
        supports: impl Fn(Condition) -> bool,
    ) -> UiButtonValidation {
        let mut summary = Check::leaf(0, true);
        let mut roots = Vec::new();
        'lists: for list in lists {
            if list.len() > MAX_VISITS {
                summary.supported = false;
                break;
            }
            for &op in list {
                let check = self.profile(rules, op, &supports);
                roots.push((op, check));
                summary.append(check, 0);
                if !check.supported {
                    break 'lists;
                }
            }
        }
        UiButtonValidation { summary, roots }
    }

    fn profile(
        &mut self,
        rules: &Rules,
        op: Condition,
        supports: &impl Fn(Condition) -> bool,
    ) -> Check {
        let Condition::Ref(id) = op else {
            let mut remaining = usize::MAX;
            let supported = supports(op)
                && crate::values::spend_condition_values(rules, op, &mut remaining, false).is_ok();
            return Check::leaf(1usize.saturating_add(usize::MAX - remaining), supported);
        };
        let Some(def) = rules.conditions.get(id.0 as usize) else {
            return Check::leaf(1, false);
        };
        if let Some(cached) = self.0[id.0 as usize] {
            return cached.check;
        }
        // Rule compilation rejects cycles and bounds reference depth.
        let mut check = Check::leaf(1, true);
        let mut direct = None;
        if let Some(op) = def.op {
            check.frontier = Some(2);
            let child = self.profile(rules, op, supports);
            check.append(child, 0);
            direct = Some(child);
        } else if let Some(id) = def.not {
            check.frontier = Some(3);
            check.append(self.profile(rules, Condition::Ref(id), supports), 1);
            check.work = check.work.saturating_add(usize::from(check.supported));
        } else {
            let children = group(def);
            check.frontier = Some(children.len().saturating_add(2));
            check.stack = Some(children.len());
            check.supported = !children.is_empty() && children.len() <= MAX_VISITS;
            if check.supported {
                for (index, &id) in children.iter().enumerate() {
                    check.append(
                        self.profile(rules, Condition::Ref(id), supports),
                        children.len() - index,
                    );
                    if !check.supported {
                        break;
                    }
                }
                check.work = check.work.saturating_add(usize::from(check.supported));
            }
        }
        self.0[id.0 as usize] = Some(Named { check, direct });
        check
    }

    fn visit(
        &self,
        rules: &Rules,
        op: Condition,
        check: Check,
        pending: usize,
        budget: &mut usize,
    ) -> Result<(), bool> {
        if let Some(result) = check.debit(pending, budget) {
            return result;
        }
        let Condition::Ref(id) = op else {
            *budget = 0;
            return Err(true);
        };
        *budget = budget.checked_sub(1).ok_or(true)?;
        let def = rules.conditions.get(id.0 as usize).ok_or(false)?;
        let children = group(def);
        let pushed = if def.op.is_some() {
            1
        } else if def.not.is_some() {
            2
        } else {
            children.len().saturating_add(1)
        };
        if pending.saturating_add(pushed) > *budget {
            return Err(true);
        }
        if let Some(op) = def.op {
            return self.visit(
                rules,
                op,
                self.0[id.0 as usize]
                    .expect("profiled definition")
                    .direct
                    .expect("direct condition"),
                pending,
                budget,
            );
        }
        if let Some(child) = def.not {
            self.visit_ref(rules, child, pending + 1, budget)?;
        } else {
            if children.is_empty() || children.len() > MAX_VISITS.saturating_sub(pending) {
                return Err(false);
            }
            for (index, &child) in children.iter().enumerate() {
                self.visit_ref(rules, child, pending + children.len() - index, budget)?;
            }
        }
        *budget = budget.checked_sub(1).ok_or(true)?;
        Ok(())
    }

    fn visit_ref(
        &self,
        rules: &Rules,
        id: ConditionId,
        pending: usize,
        budget: &mut usize,
    ) -> Result<(), bool> {
        let check = self
            .0
            .get(id.0 as usize)
            .and_then(|entry| *entry)
            .map_or(Check::leaf(1, false), |entry| entry.check);
        self.visit(rules, Condition::Ref(id), check, pending, budget)
    }
}

pub(crate) struct UiButtonValidation {
    summary: Check,
    roots: Vec<(Condition, Check)>,
}

impl UiButtonValidation {
    pub(crate) fn charge(
        &self,
        rules: &Rules,
        conditions: &UiConditions,
        budget: &mut usize,
    ) -> Result<usize, bool> {
        if let Some(result) = self.summary.debit(0, budget) {
            return result.map(|()| self.summary.work);
        }
        // Find the first unfunded subtree by skipping complete cached subtrees.
        // This never reevaluates capabilities or value expression definitions.
        let before = *budget;
        for &(op, check) in &self.roots {
            conditions.visit(rules, op, check, 0, budget)?;
        }
        self.summary
            .supported
            .then_some(before - *budget)
            .ok_or(false)
    }
}
