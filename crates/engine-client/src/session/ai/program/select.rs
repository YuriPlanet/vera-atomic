// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Comparison {
    fn test(self, actual: u32, required: u32, exact: bool) -> bool {
        match self {
            Self::Less => exact && actual < required,
            Self::AtMost => exact && actual <= required,
            Self::Equal => exact && actual == required,
            Self::AtLeast => actual >= required,
            Self::Greater => actual > required,
            Self::Different => actual > required || exact && actual != required,
        }
    }
}

impl Policy {
    pub(in crate::session::ai) fn observe_contacts(
        &self,
        ctx: &Context<'_>,
        contacts: &mut Vec<Option<CellCoord>>,
        work: &mut Work,
    ) -> bool {
        if let Some(tag) = self.remember {
            contacts.resize(ctx.units.len(), None);
            for (index, units) in ctx.units.iter().enumerate() {
                let house = HouseId(index as u32);
                let point = &mut contacts[index];
                if !ctx.hostile(house) || self.neutral(ctx, house) {
                    *point = None;
                    continue;
                }
                if point.is_some_and(|at| {
                    ctx.sim.fog_at(ctx.house, at) == Some(engine_sim::FogCell::Visible)
                }) {
                    *point = None;
                }
                for &unit in units {
                    if !work.spend() {
                        return false;
                    }
                    if !unit.blueprint && ctx.has(unit, tag) {
                        *point = Some(unit.cell);
                        break;
                    }
                }
            }
        }
        true
    }

    pub(super) fn neutral(&self, c: &Context<'_>, house: HouseId) -> bool {
        self.neutral
            .is_some_and(|tag| c.sim.has_tag(ScopeTarget::House(house), tag))
    }
    fn allows(&self, c: &Context<'_>, gate: Gate, w: &mut Work) -> bool {
        let count = |units: &[Unit], tag: TagId| {
            units
                .iter()
                .filter(|u| !u.blueprint && c.has(**u, tag))
                .count() as u32
        };
        match gate {
            Gate::Always => true,
            Gate::Own(tag, op, n) => {
                w.reserve(c.own().len()) && op.test(count(c.own(), tag), n, true)
            }
            Gate::Charged(ability, minimum) => c.own().iter().any(|&u| {
                if u.blueprint || !w.spend() {
                    return false;
                }
                if let Some((left, total, paused)) =
                    c.sim
                        .observe_ability_timer(c.house, u.id, ability, std::num::NonZeroU8::MIN)
                {
                    return !paused
                        && total > 0
                        && u128::from(total.saturating_sub(left)) * 10000
                            >= u128::from(total) * u128::from(minimum);
                }
                c.mounted(u, ability, w).is_some_and(|a| {
                    !a.suspended
                        && (matches!(
                            a.phase,
                            engine_sim::UiAbilityPhase::Ready
                                | engine_sim::UiAbilityPhase::WaitingTarget
                        ) || a.progress.is_some_and(|v| {
                            v.total > 0
                                && ((u128::from(v.whole) << 32) + u128::from(v.fraction_q32))
                                    * 10000
                                    >= (u128::from(v.total) << 32) * u128::from(minimum)
                        }))
                })
            }),
            _ => c.units.iter().enumerate().any(|(i, units)| {
                let h = HouseId(i as u32);
                if !w.spend() || h == c.house {
                    return false;
                }
                let neutral = self.neutral(c, h);
                if matches!(gate, Gate::Neutral(..)) != neutral || !neutral && !c.hostile(h) {
                    return false;
                }
                match gate {
                    Gate::Opponent => true,
                    Gate::Hostile(tag, op, n) | Gate::Neutral(tag, op, n) => {
                        w.reserve(units.len()) && op.test(count(units, tag), n, false)
                    }
                    _ => false,
                }
            }),
        }
    }
}

impl Record {
    fn finish(&mut self, t: &Tactic, p: &Policy, won: bool) {
        let balance = i64::from(self.successes) * 2 - i64::from(self.attempts);
        let (delta, adjustment) = if won {
            (p.success, balance.max(0))
        } else {
            (p.failure, balance.min(0) * i64::from(p.history))
        };
        // Retain half points across updates. Only the draw uses integer weights.
        self.weight_twice = (self.weight_twice + i64::from(delta) * 2 + adjustment)
            .clamp(i64::from(t.min) * 2, i64::from(t.max) * 2);
        self.attempts = self.attempts.saturating_add(1);
        self.successes = self.successes.saturating_add(u32::from(won));
    }
}
impl Director {
    pub(super) fn retire(&mut self, p: &Policy, c: &Context<'_>) {
        self.active.retain_mut(|m| {
            m.release_links(c);
            for (_, id) in &mut m.slots {
                if id.is_some_and(|u| c.sim.owner(u) != Some(c.house) || !c.sim.is_alive(u)) {
                    *id = None;
                }
            }
            m.orders
                .retain(|&(_, op)| c.sim.observe_production_operation(c.house, op).is_some());
            let def = &p.library.teams[m.team];
            let lost = m.started && m.slots.iter().all(|s| s.1.is_none());
            if m.started
                && m.slots.iter().any(|s| s.1.is_none())
                && let Some(index) = def.steps.iter().rposition(|s| matches!(s, Step::Load(_)))
                && m.pc <= index + 1
                && m.pc < def.steps.len()
                && (m.pc <= index || matches!(def.steps[m.pc], Step::AwaitCargo))
            {
                // A lost rider or aircraft cannot silently turn a transport
                // mission into a ground attack.
                m.started = false;
                m.pc = m.pc.min(index);
                m.dispatched = None;
                m.aim = None;
                m.cast = None;
            }
            let empty = !m.started && m.members().next().is_none();
            let stalled = if empty {
                c.frame.saturating_sub(m.progress) >= p.empty_timeout
            } else {
                c.frame.saturating_sub(m.progress) >= p.timeout
                    && !(m.started
                        && matches!(def.steps.get(m.pc), Some(Step::Hold | Step::Guard(_))))
                    && m.orders.is_empty()
            };
            if !m.done && !lost && !stalled && m.pc < def.steps.len() {
                return true;
            }
            #[cfg(test)]
            self.departures.push((
                m.origin.is_some(),
                if m.pc >= def.steps.len() {
                    "end"
                } else if m.done {
                    "released"
                } else if lost {
                    "lost"
                } else {
                    "timeout"
                },
            ));
            if let Some(origin) = m.origin.take() {
                self.records[origin].finish(&p.library.tactics[origin], p, m.success)
            }
            false
        });
    }

    pub(super) fn choose(&mut self, p: &Policy, c: &Context<'_>, w: &mut Work) {
        if self.active.len() >= p.limit {
            return;
        }
        if self.records.is_empty() {
            self.records = p
                .library
                .tactics
                .iter()
                .map(|t| Record {
                    weight_twice: i64::from(t.weight) * 2,
                    ..Default::default()
                })
                .collect();
        }
        let mut counts = vec![0usize; p.library.teams.len()];
        for m in &self.active {
            counts[m.team] += 1;
        }
        let defenders = self
            .active
            .iter()
            .filter(|m| p.library.teams[m.team].defense)
            .count();
        let available = |team: usize| counts[team] < p.library.teams[team].max;
        // Check both references against the pre-draw inventory. At creation the
        // primary occupies its slot before a repeated template is considered.
        let secondary = |t: &Tactic| {
            t.secondary.filter(|&other| {
                other != t.primary || counts[other] + 1 < p.library.teams[other].max
            })
        };
        self.pool.clear();
        // A force may use units already present even if their original
        // producer has since been lost. Otherwise require a legal producer.
        let mut supply = BTreeMap::new();
        let mut claims = BTreeMap::new();
        for m in &self.active {
            if !w.reserve(m.slots.len()) {
                return;
            }
            for id in m.members() {
                claims.insert(id, m);
            }
        }
        let mut reserved = std::collections::BTreeSet::new();
        let mut priority = (i32::MIN, false);
        for &index in &p.candidates {
            if !w.spend() {
                return;
            }
            let t = &p.library.tactics[index];
            let weight = (self.records[index].weight_twice / 2) as u32;
            let required = usize::from(p.library.teams[t.primary].defense)
                + usize::from(secondary(t).is_some_and(|i| p.library.teams[i].defense));
            let rank = (t.priority, required > 0 && defenders < p.defense_min);
            if defenders + required > p.defense_limit
                || weight == 0
                || rank < priority
                || !available(t.primary)
                || t.secondary.is_some_and(|other| !available(other))
                || secondary(t).is_some() && self.active.len() + 2 > p.limit
                || !p.allows(c, t.gate, w)
            {
                continue;
            }
            let mut possible = true;
            reserved.clear();
            for team in std::iter::once(t.primary).chain(secondary(t)) {
                for &(tag, count) in p.library.teams[team].members.iter() {
                    if !w.spend() {
                        return;
                    }
                    let (owned, producible) = supply.entry(tag).or_insert_with(|| {
                        let mut owned = Vec::new();
                        let mut possible = false;
                        for &u in c.own() {
                            if !w.spend() {
                                break;
                            }
                            if u.blueprint {
                                continue;
                            }
                            if c.has(u, tag)
                                && !c.claimed.contains(&u.id)
                                && !self.control.contains(u.id)
                                && !c.sim.exit_tethered(u.id)
                                && c.sim
                                    .visibility_access(c.house, u.id, &mut w.0)
                                    .is_ok_and(|a| a.controllable)
                            {
                                owned.push(u.id);
                            }
                            if p.auto_produce && !possible {
                                possible = p.library.products[&tag].iter().any(|&ability| {
                                    let def = &c.rules.templates()[u.template.0 as usize];
                                    def.abilities.contains(&ability)
                                        && c.sim.observe_production_admission(
                                            c.house, u.id, ability, &mut w.0,
                                        ) == Ok(true)
                                });
                            }
                        }
                        (owned, possible)
                    });
                    if *producible {
                        continue;
                    }
                    let mut remaining = count;
                    for &id in owned.iter() {
                        if !w.spend() {
                            return;
                        }
                        if claims
                            .get(&id)
                            .is_some_and(|m| !m.release_allowed(&p.library.teams[team], p, c, id))
                        {
                            continue;
                        }
                        if reserved.insert(id) {
                            remaining -= 1;
                            if remaining == 0 {
                                break;
                            }
                        }
                    }
                    if remaining > 0 {
                        possible = false;
                        break;
                    }
                }
                if !possible {
                    break;
                }
            }
            if !possible {
                continue;
            }
            if rank > priority {
                self.pool.clear();
                priority = rank;
            }
            self.pool.push(Candidate {
                index,
                weight,
                may_start: true,
            });
        }
        if w.0 == 0 {
            return;
        }
        let key = c.frame ^ (u64::from(c.house.0) << 32);
        if let Some(choice) = draw(&mut self.pool, key, w) {
            let t = &p.library.tactics[choice.index];
            #[cfg(test)]
            self.departures.clear();
            self.active.push(Mission::new(
                t.primary,
                Some(choice.index),
                &p.library.teams[t.primary],
                c.frame,
            ));
            if let Some(other) = secondary(t) {
                self.active
                    .push(Mission::new(other, None, &p.library.teams[other], c.frame));
            }
            self.next = c.frame.saturating_add(p.interval);
        } else if w.0 > 0 {
            self.next = c.frame.saturating_add(p.retry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m11_unknown_is_a_lower_bound_not_an_empty_army() {
        for test in [
            Comparison::Equal,
            Comparison::Less,
            Comparison::AtMost,
            Comparison::Different,
        ] {
            assert!(!test.test(0, 1, false));
        }
        assert!(Comparison::AtLeast.test(1, 1, false));
        assert!(Comparison::Greater.test(2, 1, false));
        assert!(Comparison::Different.test(2, 1, false));
        assert!(Comparison::Equal.test(0, 0, true));
    }
}
