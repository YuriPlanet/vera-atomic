// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A provider loss can trigger ordinary structure abilities after a quiet period.
use super::*;

#[derive(Default)]
pub(super) struct LossMonitor {
    had_provider: bool,
    quiet_since: Option<u64>,
    structures: Vec<EntityId>,
    committed: bool,
    next: u64,
    cursor: usize,
}

impl LossMonitor {
    pub(super) fn observe(&mut self, sim: &Sim, response: &LossResponse, victim: EntityId) {
        if sim.has_tag(ScopeTarget::Entity(victim), response.structures)
            || self.structures.binary_search(&victim).is_ok()
        {
            self.quiet_since = Some(sim.frame());
        }
    }

    pub(super) fn active(
        &mut self,
        response: &LossResponse,
        p: &Policy,
        c: &Context<'_>,
        w: &mut Work,
    ) -> bool {
        let providers = &p.library.targets[response.providers];
        if !w.reserve(c.own().len()) {
            return false;
        }
        if !w.reserve(providers.len().saturating_mul(c.own().len())) {
            return false;
        }
        self.structures.clear();
        let mut present = false;
        for &u in c.own() {
            if u.blueprint {
                continue;
            }
            if c.has(u, response.structures) {
                self.structures.push(u.id);
            }
            present |= providers.iter().any(|&t| c.has(u, t));
        }
        // Retain the previous observation for lethal hits after entity removal.
        self.structures.sort_unstable();
        if present {
            self.had_provider = true;
            self.committed = false;
            self.quiet_since = None;
            return false;
        }
        if !self.had_provider {
            return false;
        }
        if self.committed {
            return true;
        }
        let since = *self.quiet_since.get_or_insert(c.frame);
        self.committed = c.frame.saturating_sub(since) >= response.wait;
        self.committed
    }

    pub(super) fn plan(
        &mut self,
        response: &LossResponse,
        p: &Policy,
        c: &Context<'_>,
        w: &mut Work,
    ) -> Option<Command> {
        for &u in c.own() {
            if !w.spend() {
                return None;
            }
            if !u.blueprint
                && c.has(u, response.structures)
                && let Some(command) = execute::dispatch(c, w, &[u.id], response.sell, None)
            {
                return Some(command);
            }
        }
        if c.frame < self.next {
            return None;
        }
        for _ in 0..c.own().len() {
            if !w.spend() {
                return None;
            }
            let u = c.own()[self.cursor % c.own().len()];
            self.cursor = self.cursor.wrapping_add(1);
            if u.blueprint
                || c.sim.exit_tethered(u.id)
                || c.sim.movement_status(u.id).is_none_or(|s| !s.ready)
            {
                continue;
            }
            let target = Target::Tag(response.target)
                .find(p, c, w, u.id, Distance::Near, target::Side::Hostile)
                .map(|t| t.cell)
                .or_else(|| {
                    p.starts.iter().copied().max_by_key(|cell| {
                        u.cell
                            .x
                            .abs_diff(cell.x)
                            .saturating_add(u.cell.y.abs_diff(cell.y))
                    })
                })?;
            self.next = c.frame.saturating_add(p.retry);
            return Some(Command::AttackMove {
                house: c.house,
                entities: vec![u.id],
                target,
                append: false,
            });
        }
        None
    }
}
