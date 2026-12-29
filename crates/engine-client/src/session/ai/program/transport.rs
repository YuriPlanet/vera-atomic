// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

// The admission preview is per rider, with no reservation for peers.
// Limit each batch to physical free slots before sending a group order.
pub(super) fn board(
    c: &Context<'_>,
    w: &mut Work,
    riders: &[EntityId],
    ability: AbilityId,
    host: EntityId,
) -> Option<Command> {
    let def = &c.rules.templates()[c.sim.template(host)?.0 as usize];
    let mut free =
        usize::from(def.container_capacity?).saturating_sub(c.sim.container_slots(host).count());
    let mut batch = Vec::new();
    for &id in riders {
        if free == 0 || !w.spend() {
            break;
        }
        let size = c.rules.templates()[c.sim.template(id)?.0 as usize].cargo_size;
        let cost = def.slot_cost(size);
        if cost <= free
            && c.sim.cast_sessions(id).is_empty()
            && c.sim.context_cast(c.house, id, host) == Some(ability)
        {
            batch.push(id);
            free -= cost;
        }
    }
    if batch.is_empty() {
        return None;
    }
    execute::dispatch(c, w, &batch, ability, Some(host))
}

impl Mission {
    // A facility is not a member of this mission. Release only riders
    // confirmed in its seats and keep the remainder for the following step.
    pub(super) fn enter(
        &mut self,
        c: &Context<'_>,
        w: &mut Work,
        ids: &[EntityId],
        ability: AbilityId,
        tag: TagId,
    ) -> Option<Command> {
        let mut hosts = Vec::new();
        let mut admitted = Vec::new();
        for &u in c.own() {
            if !w.spend() {
                return None;
            }
            if u.blueprint || !c.has(u, tag) {
                continue;
            }
            for i in 0..c.sim.container_templates(u.id).count() {
                if !w.spend() {
                    return None;
                }
                if let Some(id) = c.sim.seat_handle(u.id, i) {
                    admitted.push(id);
                }
            }
            hosts.push(u);
        }
        if !admitted.is_empty() {
            admitted.sort_unstable();
            self.slots
                .retain(|(_, id)| id.is_none_or(|id| admitted.binary_search(&id).is_err()));
            self.joined
                .retain(|(id, _, _)| admitted.binary_search(id).is_err());
        }
        if ids.iter().any(|&id| !c.sim.cast_sessions(id).is_empty()) {
            return None;
        }
        let mut best = None;
        for host in hosts {
            if let Some(cmd) = board(c, w, ids, ability, host.id) {
                let d = ids
                    .iter()
                    .filter_map(|&id| c.sim.position(id))
                    .map(|pos| super::target::distance(pos.cell_floor(), host.cell))
                    .min()?;
                if best.as_ref().is_none_or(|(old, _, _)| d < *old) {
                    best = Some((d, host.id, cmd));
                }
            }
            if w.0 == 0 {
                return None;
            }
        }
        if let Some((_, host, cmd)) = best {
            self.target = Some(host);
            self.aim = Some((ability, host));
            self.protected = true;
            self.dispatched = Some(c.frame);
            Some(cmd)
        } else {
            self.protected = false;
            let empty = self.members().next().is_none();
            self.done = empty;
            self.advance(c.frame);
            None
        }
    }

    pub(super) fn land(
        &mut self,
        id: EntityId,
        from: CellCoord,
        p: &Policy,
        c: &Context<'_>,
        w: &mut Work,
    ) -> Option<Command> {
        // A failed landing can leave a moving aircraft
        // circling a blocked cell indefinitely. Bound the
        // wait by the last actual order, not by each poll.
        if c.frame
            .saturating_sub(self.dispatched.unwrap_or(self.progress))
            < p.retry.saturating_mul(2)
        {
            return None;
        }
        let anchor = *c.own().iter().find(|u| u.id == id)?;
        let attempt = (c.frame - self.progress) / p.retry;
        let target = tactics::approach(c, anchor, from, attempt, w)?;
        self.dispatched = Some(c.frame);
        Some(Command::Move {
            house: c.house,
            entities: vec![id],
            target,
            append: false,
        })
    }
}
