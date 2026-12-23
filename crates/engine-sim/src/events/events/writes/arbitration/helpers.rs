// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn append_operation_refund(
        &self,
        writes: &mut Vec<PendingWrite>,
        operation: crate::operation_store::OperationHandle,
        origin: PendingWrite,
        retired: &[SlotHandle],
    ) {
        let record = *self.operation_store.record(operation);
        for ((payer, counter), amount) in self.operation_refund_credits(record, retired) {
            writes.push(PendingWrite {
                target: payer.target(),
                op: Write::Counter(
                    counter,
                    CounterWrite {
                        prior: None,
                        attributable: false,
                        amount,
                        set: None,
                    },
                ),
                rule: origin.rule,
                event: origin.event,
                damage_origin: None,
            });
        }
    }
    pub(super) fn counter_write_candidate(
        &self,
        target: SlotTarget,
        id: CounterId,
        write: CounterWrite,
    ) -> Option<i64> {
        let staged = self.damage.stage_counter(target, id);
        if staged.is_none() && write.set.is_none() {
            return self.counter_candidate(target, id, write.amount);
        }
        let old =
            staged.unwrap_or_else(|| self.counter_slot(target, id).expect("valid counter target"));
        let base = write.set.unwrap_or(old);
        let def = &self.rules.counters()[id.0 as usize];
        let value = (i128::from(base) + write.amount)
            .clamp(i128::from(def.min), i128::from(def.max)) as i64;
        (value != old).then_some(value)
    }

    pub(super) fn reserve_tile_capacity(&self, writes: &[PendingWrite]) -> BucketResult {
        if !self.rules.cell_fields.is_empty() {
            let mut space = self.fields.available();
            for write in writes {
                if let Write::AddField(id, cell, _, radius) = write.op {
                    space = space
                        .checked_sub(self.fields.reservation(cell, id, radius))
                        .ok_or((write.rule, DiagnosticKind::TileCapacityLimit))?;
                }
            }
        }
        let available = MAX_ACTIVE_TILE_EFFECTS - self.active_tile_effects();
        if writes.len() <= available {
            return Ok(());
        }
        let mut pending = Vec::new();
        let mut rule = None;
        for write in writes {
            if let Write::TileEffect(id, cell) = write.op
                && let Some(pair) = self.tile_effects.new_pair(cell, id)
            {
                pending.push(pair);
                rule = Some(rule.map_or(write.rule, |previous: EffectOrigin| {
                    previous.min(write.rule)
                }));
            }
        }
        if let Some(rule) = rule {
            pending.sort_unstable();
            pending.dedup();
            if pending.len() > available {
                return Err((rule, DiagnosticKind::TileCapacityLimit));
            }
        }
        Ok(())
    }
}
