// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, bounded route-cycle tasks. Cargo and settlement remain event effects.

use crate::slot_deadline::{InlineDeadline, SlotDeadline, SlotDeadlineHeap};
use crate::{CellCoord, HouseId, InitError, Rules, SlotHandle, TemplateId, conditions};
use engine_schema::TileResourceId;

mod hash;
mod route_cycle;
mod validation;

use validation::validate;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Deadline {
    due: u64,
    owner: SlotHandle,
}
impl SlotDeadline for Deadline {
    type Owner = SlotHandle;

    fn owner(self) -> SlotHandle {
        self.owner
    }
}
impl InlineDeadline for Deadline {
    fn frame(self) -> u64 {
        self.due
    }
}

#[derive(Clone, Copy)]
struct Task {
    owner: SlotHandle,
    house: HouseId,
    source: TaskSource,
    mine: Option<CellCoord>,
    excluded: Option<CellCoord>,
    depot: Option<SlotHandle>,
    depot_anchor: Option<CellCoord>,
    depot_template: Option<TemplateId>,
    failed_depot: Option<SlotHandle>,
    failed_destination: Option<CellCoord>,
    prefer_other_depot: bool,
    destination: Option<CellCoord>,
    issued: Option<CellCoord>,
    returning: bool,
    service_since: Option<u64>,
    last_cell: CellCoord,
    progress_frame: u64,
    search_origin: CellCoord,
    cursor: usize,
    subcursor: usize,
    best: Option<(u64, CellCoord, SlotHandle)>,
    best_anchor: Option<CellCoord>,
    best_template: Option<TemplateId>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TaskSource {
    Resource(TileResourceId),
    Entity,
}

#[derive(Default)]
pub(crate) struct Gather {
    tasks: Vec<Option<Task>>,
    deadlines: SlotDeadlineHeap<Deadline>,
    diagnostic: Option<u64>,
    filter_costs: Vec<usize>,
}
impl Gather {
    pub(crate) fn new(rules: &Rules, has_map: bool, errors: &mut InitError) -> Self {
        if !rules
            .templates()
            .iter()
            .any(|entity| entity.route_cycle.is_some())
        {
            return Self::default();
        }
        let mut costs = vec![usize::MAX; rules.filters.len()];
        let mut conditions = conditions::UiConditions::new(rules.conditions.len());
        validate(rules, has_map, errors, &mut costs, &mut conditions);
        Self {
            filter_costs: costs,
            ..Self::default()
        }
    }
    fn put(&mut self, task: Task, due: u64) {
        let i = task.owner.slot as usize;
        if self.tasks.len() <= i {
            self.tasks.resize(i + 1, None);
        }
        self.deadlines.set(Deadline {
            due,
            owner: task.owner,
        });
        self.tasks[i] = Some(task);
    }
    fn remove(&mut self, owner: SlotHandle) {
        if self
            .tasks
            .get(owner.slot as usize)
            .and_then(Option::as_ref)
            .is_some_and(|t| t.owner == owner)
        {
            self.tasks[owner.slot as usize] = None;
            self.deadlines.remove(owner);
        }
    }
}
