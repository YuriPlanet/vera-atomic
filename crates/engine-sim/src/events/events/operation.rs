// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::production::AbilityBirthPlan;

pub(super) struct OperationBirth<'a> {
    pub(super) caster: SlotHandle,
    pub(super) house: HouseId,
    pub(super) ability: AbilityId,
    pub(super) target: Option<SlotHandle>,
    pub(super) plan: &'a AbilityBirthPlan,
}

pub(super) struct OperationBucket<'a> {
    pub(super) context: EventContext,
    pub(super) writes: &'a mut BucketWrites,
    pub(super) lanes: Vec<sequence::Lane>,
    pub(super) queue: &'a mut Vec<Event>,
    pub(super) chain: &'a mut ChainProgress,
    pub(super) frame_derived: &'a mut usize,
    pub(super) birth: Option<OperationBirth<'a>>,
    pub(super) relocation_contacts: Option<(usize, EffectOrigin)>,
    pub(super) relocation_cells: &'a [(
        SlotHandle,
        engine_map::SurfaceNode,
        Option<crate::movement::CellLease>,
    )],
}

impl Sim {
    fn materialize_operation_product(
        &mut self,
        birth: &OperationBirth<'_>,
        burst_index: u16,
    ) -> SlotHandle {
        self.materialize_ability_birth(
            birth.caster,
            birth.house,
            birth.ability,
            birth.plan,
            birth.target,
            burst_index,
        )
    }

    pub(super) fn commit_operation<const TRACE: bool>(
        &mut self,
        bucket: OperationBucket<'_>,
    ) -> BucketResult<Option<(bool, Option<SlotHandle>)>> {
        let OperationBucket {
            context,
            writes,
            lanes,
            queue,
            chain,
            frame_derived,
            birth,
            relocation_contacts,
            relocation_cells,
        } = bucket;
        let mut budget =
            DerivedBudget::new(context.event.depth, chain.status.derived, *frame_derived);
        budget.topology_remaining = self.topology_work_remaining;
        if let Some(lane) = lanes.first() {
            budget.reserve(lane.rule)?;
        }
        if let Some((count, origin)) = relocation_contacts {
            for _ in 0..count {
                budget.reserve(origin)?;
            }
        }
        let mut external_cells: Vec<_> = relocation_cells
            .iter()
            .filter_map(|&(_, node, _)| (node.surface.0 == 0).then_some(node.cell))
            .collect();
        let mut external_leases: Vec<_> = relocation_cells
            .iter()
            .filter_map(|&(entity, _, lease)| {
                lease.map(|lease| (lease, self.ground_access(entity)))
            })
            .collect();
        if let Some(birth) = &birth
            && let Some(lease) = birth.plan.lease
            && let Some(cells) =
                self.template_cells(birth.plan.template, birth.plan.position.cell_floor())
        {
            let access = self.ground_access_for_template(birth.plan.template, birth.house);
            external_leases.push((lease, access));
            for &cell in &cells {
                if cell != lease.cell {
                    external_leases.push((
                        crate::movement::CellLease {
                            surface: lease.surface,
                            cell,
                            slot: crate::movement::SubSlot::Whole,
                        },
                        access,
                    ));
                }
            }
            if lease.surface.0 == 0 {
                external_cells.extend(cells);
            }
        }
        let external_birth_launch = birth.as_ref().map(|birth| {
            (
                birth.caster,
                birth.plan.template,
                EffectOrigin::Ability(birth.ability, birth.caster),
            )
        });
        let prepared = self.prepare_writes_with_claims(
            &mut writes.pending,
            &mut budget,
            context.firepower,
            &external_cells,
            &external_leases,
            usize::from(birth.is_some()),
            external_birth_launch,
        );
        self.topology_work_remaining = budget.topology_remaining;
        let prepared = prepared?;
        if birth.is_some() && !writes.birth_fits(self) {
            return Ok(None);
        }
        let committed = lanes.is_empty() || !writes.pending.is_empty();
        chain.status.derived += budget.reserved;
        *frame_derived += budget.reserved;
        self.damage.remaining = prepared.remaining;
        // Preserve the existing authorization order around sequence creation.
        let mut prepared = Some(prepared);
        let mut authorized = birth
            .as_ref()
            .map(|_| self.authorize_prepared_writes(prepared.take().expect("prepared writes")));
        let child =
            birth.map(|birth| self.materialize_operation_product(&birth, context.burst_index));
        let mut commit_context = context;
        if !lanes.is_empty() {
            let token = chain.token(&mut self.damage);
            let id = self.sequences.push(
                sequence::Group::new(context, lanes, token),
                context.event.sequence_parent,
            );
            commit_context.event.sequence_parent = Some(id);
        }
        let mut authorized = authorized.take().unwrap_or_else(|| {
            self.authorize_prepared_writes(prepared.take().expect("prepared writes"))
        });
        if let Some(child) = child {
            authorized.retired.push(child);
        }
        self.commit_writes::<TRACE>(
            &writes.pending,
            &mut authorized,
            commit_context,
            queue,
            chain,
        );
        if committed {
            for ray in writes.rays.drain(..) {
                self.record_presentation(ray);
            }
        }
        Ok(Some((committed, child)))
    }
}

/// The only point where an effect batch accepts an operation debit.
/// Empty stages carry the fee forward. A suspended operation keeps its
/// original payer until its account is credited.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Settlement {
    Effective,
    Empty,
    WaitingForFunds,
}

impl Sim {
    pub(super) fn stage_operation_payment(
        &mut self,
        writes: &mut BucketWrites,
        budget: &mut DerivedBudget,
        debit: Option<PendingWrite>,
        operation: Option<crate::operation_store::OperationHandle>,
        external_gameplay: bool,
    ) -> BucketResult<Settlement> {
        let can_pay = debit.is_none() || operation.is_none_or(|op| self.cast_can_pay(op));
        if !external_gameplay
            && !writes.preview_gameplay_writes(self, budget, debit.filter(|_| can_pay))?
        {
            writes.pending.clear();
            return Ok(Settlement::Empty);
        }
        if let Some(debit) = debit {
            if let Some(op) = operation
                && !can_pay
                && self.wait_cast_payment(op)
            {
                writes.pending.clear();
                return Ok(Settlement::WaitingForFunds);
            }
            writes.pending.extend(debit.payment_writes(self));
        }
        Ok(Settlement::Effective)
    }

    pub(super) fn settle_operation_root(
        &mut self,
        context: PaymentContext,
        writes: &mut BucketWrites,
        lanes: &mut [sequence::Lane],
        derived: (usize, usize),
    ) -> BucketResult<Settlement> {
        let mut preview = DerivedBudget::new(context.event.depth, derived.0, derived.1);
        preview.topology_remaining = self.topology_work_remaining;
        let result = self.stage_operation_payment(
            writes,
            &mut preview,
            context.debit,
            context.operation,
            context.external_gameplay,
        );
        self.topology_work_remaining = preview.topology_remaining;
        let settlement = result?;
        if settlement == Settlement::Empty
            && let Some(first) = lanes.first_mut()
        {
            first.initial_debit = context.debit;
        }
        Ok(settlement)
    }
}

pub(super) struct PaymentContext {
    pub(super) event: Event,
    pub(super) debit: Option<PendingWrite>,
    pub(super) operation: Option<crate::operation_store::OperationHandle>,
    pub(super) external_gameplay: bool,
}
