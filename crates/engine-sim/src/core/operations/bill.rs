// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One price list and one fraction. Resolve account scope once per line.
//! Admission, escrow, commit, refunds and UI consume the same canonical list.
use super::*;

impl Sim {
    fn account_for_line(
        &self,
        house: HouseId,
        primary: PayerAccount,
        counter: CounterId,
    ) -> PayerAccount {
        if self.rules.counters()[counter.0 as usize].scope == Scope::House {
            PayerAccount::House(house)
        } else {
            primary
        }
    }
    pub(crate) fn bill(
        &self,
        ability: AbilityId,
        house: HouseId,
        primary: PayerAccount,
    ) -> impl Iterator<Item = (PayerAccount, AbilityCost)> + '_ {
        self.rules.abilities[ability.0 as usize]
            .costs()
            .iter()
            .copied()
            .map(move |cost| (self.account_for_line(house, primary, cost.counter), cost))
    }
    pub(super) fn bill_len(&self, record: OperationRecord) -> usize {
        self.rules.abilities[record.ability.0 as usize]
            .costs()
            .len()
    }
    pub(super) fn installment_at(
        &self,
        record: OperationRecord,
        i: usize,
        from: i64,
        to: i64,
    ) -> Option<(PayerAccount, AbilityCost)> {
        let basis = record.payment?;
        let mut cost = self.rules.abilities[record.ability.0 as usize].costs()[i];
        cost.amount = basis.amount(cost.amount, to) - basis.amount(cost.amount, from);
        let payer = self.account_for_line(record.initiator_house, record.payer?, cost.counter);
        (cost.amount > 0).then_some((payer, cost))
    }
    pub(crate) fn installments(
        &self,
        record: OperationRecord,
        from: i64,
        to: i64,
    ) -> impl Iterator<Item = (PayerAccount, AbilityCost)> + '_ {
        (0..self.bill_len(record)).filter_map(move |i| self.installment_at(record, i, from, to))
    }
    pub(crate) fn funding_gap(
        &self,
        record: OperationRecord,
        from: i64,
        to: i64,
    ) -> Option<(PayerAccount, CounterId)> {
        self.installments(record, from, to)
            .find_map(|(payer, cost)| {
                (!self.operation_payment_allowed(Some(payer), cost))
                    .then_some((payer, cost.counter))
            })
    }
    pub(crate) fn can_fund_ability(
        &self,
        ability: AbilityId,
        payer: Option<PayerAccount>,
        first: AbilityCost,
    ) -> bool {
        if self.rules.abilities[ability.0 as usize].costs().len() <= 1 {
            return self.operation_payment_allowed(payer, first);
        }
        let Some(payer) = payer else { return false };
        let house = match payer {
            PayerAccount::House(id) => id,
            PayerAccount::Entity(e) => {
                let Some(id) = self.owner_slot(e) else {
                    return false;
                };
                id
            }
        };
        self.bill(ability, house, payer)
            .all(|(p, c)| self.operation_payment_allowed(Some(p), c))
    }
    /// Caller has checked every line. No event dispatch between writes.
    pub(crate) fn debit_installments(&mut self, record: OperationRecord, from: i64, to: i64) {
        for i in 0..self.bill_len(record) {
            if let Some((payer, line)) = self.installment_at(record, i, from, to)
                && let Some(event) = self.operation_debit(payer, line.counter, line.amount)
            {
                self.operation_counter_events.push(event);
            }
        }
    }
}
