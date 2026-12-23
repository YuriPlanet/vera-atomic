// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(in crate::events_domain::events) fn prepare_damage_stages<const TRACE: bool>(
        &mut self,
        event: Event,
        responses: &[usize],
        writes: &mut BucketWrites,
        budget: &mut WriteBudget,
        derived: &mut DerivedBudget,
    ) -> BucketResult {
        let Some(bucket @ Bucket::Damage(Phase::PreArmor | Phase::PreTake | Phase::PreFatal)) =
            event.bucket
        else {
            return Ok(());
        };
        let template = event
            .entity()
            .and_then(|entity| self.template_slot(entity))
            .map_or(&[][..], |id| {
                self.event_rules.templates[id.0 as usize].get(bucket)
            });
        let mut ordered = std::mem::take(&mut writes.ordered_rules);
        for &id in self
            .event_rules
            .global
            .get(bucket)
            .iter()
            .chain(template)
            .chain(responses)
        {
            if let Some(order) = self.rules.rules()[id].order {
                let origin = EffectOrigin::Event(EventId(id as u32));
                if let Err(error) = spend_effect_work(&mut budget.effects, 1, origin) {
                    ordered.clear();
                    writes.ordered_rules = ordered;
                    return Err(error);
                }
                ordered.push((order, id));
            }
        }
        if ordered.is_empty() {
            writes.ordered_rules = ordered;
            return Ok(());
        }
        ordered.sort_unstable();
        ordered.dedup();

        let damage_before = (self.damage.remaining, self.damage.absorbed);
        let mut stage_rules = std::mem::take(&mut writes.stage_rule_ids);
        let mut prepared = std::mem::take(&mut writes.stage_pending);
        let mut retired = std::mem::take(&mut writes.stage_retired);
        let result = ordered.chunk_by(|a, b| a.0 == b.0).try_for_each(|stage| {
            stage_rules.clear();
            stage_rules.extend(stage.iter().map(|&(_, id)| id));
            let order = stage[0].0;
            writes.clear();
            let mut lanes = Vec::new();
            self.collect_effects::<TRACE>(
                event,
                &stage_rules,
                &mut writes.leaves,
                &mut lanes,
                &mut budget.effects,
                Some(order),
            )?;
            debug_assert!(lanes.is_empty(), "ordered damage rules cannot suspend");
            self.collect_leaves(event, writes, budget)?;
            let old = self.damage.remaining;
            let prepared_stage = self.prepare_writes(&mut writes.pending, derived, None)?;
            assert!(
                prepared_stage.refund_operations.is_empty(),
                "ordered damage stages cannot retire operations"
            );
            retired.extend_from_slice(&prepared_stage.retired);
            debug_assert!(
                prepared_stage.topology.is_empty(),
                "ordered damage stages cannot change topology"
            );
            let remaining = prepared_stage.remaining;
            let absorbed = old.saturating_sub(remaining).max(0);
            self.damage.remaining = remaining;
            self.damage.absorbed = self.damage.absorbed.saturating_add(absorbed);
            if TRACE {
                self.trace_event(RuleTraceEvent::DamageStage {
                    order,
                    before: old,
                    after: remaining,
                    absorbed,
                });
            }
            for write in &writes.pending {
                if let Write::Counter(id, value) = write.op {
                    let key = (write.target, id);
                    match self
                        .damage
                        .stage_counters
                        .binary_search_by_key(&key, |entry| entry.0)
                    {
                        Ok(index) => self.damage.stage_counters[index].1 = value.amount as i64,
                        Err(index) => self
                            .damage
                            .stage_counters
                            .insert(index, (key, value.amount as i64)),
                    }
                }
            }
            prepared.append(&mut writes.pending);
            Ok(())
        });
        self.damage.stage_counters.clear();
        if result.is_err() {
            if TRACE {
                self.trace_event(RuleTraceEvent::DamageRollback);
            }
            (self.damage.remaining, self.damage.absorbed) = damage_before;
            prepared.clear();
            retired.clear();
        }
        ordered.clear();
        writes.ordered_rules = ordered;
        writes.stage_rule_ids = stage_rules;
        writes.stage_pending = prepared;
        writes.stage_retired = retired;
        writes.clear();
        result
    }

    pub(in crate::events_domain::events) fn commit_damage_stages<const TRACE: bool>(
        &mut self,
        writes: &mut BucketWrites,
        context: EventContext,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
    ) {
        if !writes.stage_pending.is_empty() {
            let mut authorized = AuthorizedWrites {
                bindings: Vec::new(),
                fog: None,
                topology: Vec::new(),
                retired: std::mem::take(&mut writes.stage_retired),
                revoked: Vec::new(),
                placement_diagnostics: Vec::new(),
                cell_contacts: Vec::new(),
                owner_changes: Vec::new(),
                transforms: Vec::new(),
            };
            self.commit_writes::<TRACE>(
                &writes.stage_pending,
                &mut authorized,
                context,
                queue,
                chain,
            );
            writes.stage_pending.clear();
            authorized.retired.clear();
            writes.stage_retired = authorized.retired;
        }
    }
}
