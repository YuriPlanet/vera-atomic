// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

mod arbitration;
mod damage_stages;
mod enqueue;
mod expansion;
#[cfg(test)]
mod outcome_tests;
mod ownership;
mod placement;
mod submission;
mod transfer;
use engine_schema::{ModifierKind, StatusId, TileEffectId, TileResourceId, WarheadId};

fn preferred_event(event: Event) -> (bool, Option<HouseId>, bool, Option<SlotHandle>) {
    (
        event.caster_house.is_none(),
        event.caster_house,
        event.source.is_none(),
        event.source,
    )
}

/// The variant order is the canonical write order within one target.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Tag(TagId),
    Counter(CounterId),
    Signal(EventId),
    Damage(Option<WarheadId>, bool),
    Heal,
    TileEffect(TileEffectId, CellCoord),
    PreventDeath,
    SetDamage,
    Destroy,
    Modifier(ModifierKind, SlotHandle),
    Status(StatusId),
    Impulse,
    Launch(TemplateId, SlotHandle),
    Transfer(CounterId, SlotTarget, CounterId, i64, Option<i64>),
    TileTransfer(TileResourceId, CellCoord, CounterId, i64, Option<i64>),
    TileAdd(TileResourceId, CellCoord),
    TileSet(TileResourceId, CellCoord),
    Topology(u8, Option<SlotHandle>),
    Owner(u8, Option<HouseId>),
    Transform(TemplateId, engine_schema::TransformInherit),
    Enqueue(AbilityId),
    Move(i32, i32),
    HouseOutcome,
    PlaceEntity(Option<CellCoord>),
}

#[derive(Clone, Copy)]
enum Write {
    Tag(TagId, bool),
    Counter(CounterId, CounterWrite),
    /// A validated operation fee, retained until lifecycle preflight completes.
    OperationDebit(CounterId, CounterWrite),
    Signal(EventId, TimerWrite),
    Damage(Option<WarheadId>, i128),
    Heal(i128),
    TileEffect(TileEffectId, CellCoord),
    PreventDeath,
    SetDamage(i64),
    Destroy,
    Modifier(ModifierKind, SlotHandle, ModifierWrite),
    Status(StatusId, bool),
    Impulse(i128, i128, i128, engine_schema::LocomotorId, bool),
    Launch(TemplateId, SlotHandle),
    Transfer(CounterId, SlotTarget, CounterId, i64, Option<i64>),
    TileTransfer(TileResourceId, CellCoord, CounterId, i64, Option<i64>),
    TileAdd(TileResourceId, CellCoord, i128),
    TileSet(TileResourceId, CellCoord, i64),
    Topology(crate::topology::TopologyOp),
    RecordOwner,
    TransferOwner(HouseId),
    RestoreOwner,
    Transform(TemplateId, engine_schema::TransformInherit),
    Enqueue(AbilityId, Option<crate::production::ProductionCandidate>),
    Move(CellCoord),
    HouseOutcome(crate::HouseOutcome),
    PlaceEntity(engine_schema::CellPlacementId, Option<CellCoord>),
}

#[derive(Clone, Copy)]
struct CounterWrite {
    amount: i128,
    set: Option<i64>,
}

#[derive(Clone, Copy, Default)]
struct TimerWrite {
    reset: Option<u64>,
    extend: u64,
    cancel: bool,
}

impl TimerWrite {
    fn reset(delay: i64) -> Self {
        Self {
            reset: Some(delay as u64),
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ModifierWrite {
    Remove,
    Set(i64),
}

impl Write {
    fn field(self) -> Field {
        match self {
            Self::Tag(id, _) => Field::Tag(id),
            Self::Counter(id, _) => Field::Counter(id),
            Self::OperationDebit(..) => unreachable!("operation debit must be normalized"),
            Self::Signal(id, _) => Field::Signal(id),
            Self::Damage(id, damage) => Field::Damage(id, damage < 0),
            Self::Heal(_) => Field::Heal,
            Self::TileEffect(id, cell) => Field::TileEffect(id, cell),
            Self::PreventDeath => Field::PreventDeath,
            Self::SetDamage(_) => Field::SetDamage,
            Self::Destroy => Field::Destroy,
            Self::Modifier(kind, source, _) => Field::Modifier(kind, source),
            Self::Status(id, _) => Field::Status(id),
            Self::Impulse(..) => Field::Impulse,
            Self::Launch(id, source) => Field::Launch(id, source),
            Self::Transfer(from, target, to, factor, limit) => {
                Field::Transfer(from, target, to, factor, limit)
            }
            Self::TileTransfer(id, cell, counter, factor, limit) => {
                Field::TileTransfer(id, cell, counter, factor, limit)
            }
            Self::TileAdd(id, cell, _) => Field::TileAdd(id, cell),
            Self::TileSet(id, cell, _) => Field::TileSet(id, cell),
            Self::Topology(op) => match op {
                crate::topology::TopologyOp::Enter { host, .. } => Field::Topology(0, Some(host)),
                crate::topology::TopologyOp::Exit { .. } => Field::Topology(1, None),
                crate::topology::TopologyOp::Attach { host, .. } => Field::Topology(2, Some(host)),
                crate::topology::TopologyOp::Detach { .. } => Field::Topology(3, None),
                crate::topology::TopologyOp::Place { .. } => Field::Topology(4, None),
                crate::topology::TopologyOp::PlaceAt { .. } => Field::Topology(5, None),
            },
            Self::RecordOwner => Field::Owner(0, None),
            Self::TransferOwner(house) => Field::Owner(1, Some(house)),
            Self::RestoreOwner => Field::Owner(2, None),
            Self::Transform(template, inherit) => Field::Transform(template, inherit),
            Self::Enqueue(ability, _) => Field::Enqueue(ability),
            Self::Move(cell) => Field::Move(cell.x, cell.y),
            Self::HouseOutcome(_) => Field::HouseOutcome,
            Self::PlaceEntity(_, cell) => Field::PlaceEntity(cell),
        }
    }

    fn merge(&mut self, other: Self) {
        match (self, other) {
            (Self::Tag(_, a), Self::Tag(_, b)) | (Self::Status(_, a), Self::Status(_, b)) => {
                *a &= b
            }
            (Self::Counter(_, a), Self::Counter(_, b)) => {
                a.amount += b.amount;
                a.set = a.set.or(b.set);
            }
            (Self::Signal(_, a), Self::Signal(_, b)) => {
                a.reset = match (a.reset, b.reset) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                a.extend = a.extend.saturating_add(b.extend);
                a.cancel |= b.cancel;
            }
            (Self::Damage(_, a), Self::Damage(_, b)) | (Self::Heal(a), Self::Heal(b)) => *a += b,
            (
                Self::Impulse(ax, ay, az, profile, explicit),
                Self::Impulse(bx, by, bz, other_profile, other_explicit),
            ) => {
                *ax = ax.saturating_add(bx);
                *ay = ay.saturating_add(by);
                *az = az.saturating_add(bz);
                if other_explicit && !*explicit
                    || other_explicit == *explicit && other_profile < *profile
                {
                    *profile = other_profile;
                    *explicit = other_explicit;
                }
            }
            (Self::Modifier(_, _, a), Self::Modifier(_, _, b)) => *a = (*a).min(b),
            (Self::TileAdd(_, _, a), Self::TileAdd(_, _, b)) => *a = a.saturating_add(b),
            (Self::TileEffect(..) | Self::PreventDeath | Self::SetDamage(_) | Self::Destroy, _) => {
            }
            (Self::HouseOutcome(a), Self::HouseOutcome(b)) => debug_assert_eq!(*a, b),
            _ => unreachable!("writes are grouped by field"),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PendingWrite {
    target: SlotTarget,
    op: Write,
    rule: EffectOrigin,
    event: Event,
    damage_origin: Option<DamageOrigin>,
}

pub(super) struct PreparedWrites {
    pub(super) remaining: i64,
    pub(super) topology: Vec<crate::topology::PreparedTopology>,
    pub(super) retired: Vec<SlotHandle>,
    pub(super) refund_operations: Vec<crate::operation_store::OperationHandle>,
    pub(super) placement_diagnostics: Vec<(EffectOrigin, DiagnosticKind)>,
    pub(super) cell_contacts: Vec<Event>,
    pub(super) owner_changes: Vec<Event>,
}

/// Preflighted lifecycle writes whose operation refunds are committed.
pub(super) struct AuthorizedWrites {
    pub(super) topology: Vec<crate::topology::PreparedTopology>,
    pub(super) retired: Vec<SlotHandle>,
    pub(super) placement_diagnostics: Vec<(EffectOrigin, DiagnosticKind)>,
    pub(super) cell_contacts: Vec<Event>,
    pub(super) owner_changes: Vec<Event>,
}

#[derive(Clone, Copy)]
struct DamageOrigin {
    source: SlotHandle,
    house: HouseId,
    weapon_cast: bool,
}

// Preserve a captured generation even if it has since died; only a missing
// source in an ordinary event falls back to its subject.
fn damage_source(event: Event) -> Option<SlotHandle> {
    if matches!(
        event.bucket,
        Some(Bucket::ReachTarget | Bucket::TilePulse(_) | Bucket::Damage(_))
    ) {
        event.source
    } else {
        event.source.or_else(|| event.entity())
    }
}

fn damage_group(
    write: &PendingWrite,
    firepower: Option<i64>,
) -> (Option<HouseId>, Option<SlotHandle>, Option<i64>) {
    if let Some(origin) = write.damage_origin {
        let firepower = firepower.filter(|_| {
            matches!(write.rule, EffectOrigin::Ability(_, caster) if caster == origin.source)
                || origin.weapon_cast && write.event.source == Some(origin.source)
        });
        (Some(origin.house), Some(origin.source), firepower)
    } else {
        (
            write.event.caster_house,
            damage_source(write.event),
            firepower,
        )
    }
}

#[derive(Default)]
pub(crate) struct BucketWrites {
    pub(super) leaves: Vec<(EffectOrigin, Effect, Event)>,
    expanded: Vec<(EffectOrigin, Effect, Event)>,
    expanded_rebound: Vec<bool>,
    bound_targets: Vec<Option<SlotHandle>>,
    pub(super) pending: Vec<PendingWrite>,
    ordered_rules: Vec<(i32, usize)>,
    stage_rule_ids: Vec<usize>,
    stage_pending: Vec<PendingWrite>,
    stage_retired: Vec<SlotHandle>,
}

fn spend_effect_work(budget: &mut usize, count: usize, rule: EffectOrigin) -> BucketResult {
    if count > *budget {
        *budget = 0;
        Err((rule, DiagnosticKind::EffectWorkLimit))
    } else {
        *budget -= count;
        Ok(())
    }
}

impl PendingWrite {
    pub(super) fn impulse_rule(self) -> Option<EffectOrigin> {
        matches!(self.op, Write::Impulse(..)).then_some(self.rule)
    }

    pub(super) fn place_at_target(self) -> Option<(SlotHandle, CellCoord, EffectOrigin)> {
        match self.op {
            Write::Topology(crate::topology::TopologyOp::PlaceAt { entity, cell }) => {
                Some((entity, cell, self.rule))
            }
            _ => None,
        }
    }

    pub(super) fn ability_debit(
        event: Event,
        origin: EffectOrigin,
        target: SlotTarget,
        counter: CounterId,
        amount: i64,
    ) -> Self {
        Self {
            target,
            op: Write::OperationDebit(
                counter,
                CounterWrite {
                    amount: -i128::from(amount),
                    set: None,
                },
            ),
            rule: origin,
            event,
            damage_origin: None,
        }
    }
}

impl BucketWrites {
    /// Reserve the product alongside allocations and cell claims already
    /// accepted by the prepared write set.
    pub(super) fn birth_fits(
        &self,
        sim: &Sim,
        birth: &crate::production::AbilityBirthPlan,
        topology: &[crate::topology::PreparedTopology],
        budget: &mut DerivedBudget,
        origin: EffectOrigin,
    ) -> BucketResult<bool> {
        let (retired_storage, retired_external) = sim.transform_retired_slots(&self.pending);
        let launches = self
            .pending
            .iter()
            .filter(|w| matches!(w.op, Write::Launch(..) | Write::PlaceEntity(_, Some(_))))
            .count();
        if sim.registry.available().saturating_sub(retired_external) <= launches
            || sim.entities.available().saturating_sub(retired_storage) <= launches
        {
            return Ok(false);
        }
        let mut claims = sim.prepared_topology_cells(topology);
        budget.spend_topology(claims.len().saturating_add(birth.claims.len()), origin)?;
        for write in &self.pending {
            match (write.target, write.op) {
                (_, Write::Move(to)) => {
                    budget.spend_topology(1, origin)?;
                    claims.push(to);
                }
                (_, Write::PlaceEntity(id, Some(cell))) => {
                    let template = sim.rules.cell_placements[id.0 as usize].template;
                    let cells = sim
                        .template_cells(template, cell)
                        .expect("preflighted placement");
                    budget.spend_topology(cells.len(), origin)?;
                    claims.extend(cells);
                }
                (SlotTarget::Entity(entity), Write::Transform(template, _)) => {
                    if sim.nonexclusive_template(template) {
                        continue;
                    }
                    budget.spend_topology(
                        sim.rules.templates()[template.0 as usize]
                            .footprint
                            .len()
                            .max(1),
                        origin,
                    )?;
                    if let Some(cells) = sim
                        .transform_pose(entity, template)
                        .and_then(|pose| sim.template_cells(template, pose.position.cell_floor()))
                    {
                        claims.extend(cells);
                    }
                }
                _ => {}
            }
        }
        claims.sort_unstable();
        Ok(!birth
            .claims
            .iter()
            .any(|cell| claims.binary_search(cell).is_ok()))
    }

    /// A proposed cast fee must not turn an otherwise empty stage into a cast.
    pub(super) fn preview_gameplay_writes(
        &mut self,
        sim: &Sim,
        budget: &mut DerivedBudget,
        debit: Option<PendingWrite>,
        strict: bool,
    ) -> BucketResult<bool> {
        if self.pending.is_empty() {
            return Ok(false);
        }
        let fee = debit.map(|debit| {
            let Write::OperationDebit(counter, fee) = debit.op else {
                unreachable!("cast debit is a counter write");
            };
            let current = sim
                .damage
                .stage_counter(debit.target, counter)
                .or_else(|| sim.counter_slot(debit.target, counter))
                .expect("validated cast debit counter");
            let def = &sim.rules.counters()[counter.0 as usize];
            let fee_only = (i128::from(fee.set.unwrap_or(current)) + fee.amount)
                .clamp(i128::from(def.min), i128::from(def.max));
            (debit.target, counter, i128::from(current), fee_only)
        });
        let mut all_budget = *budget;
        let result = (|| {
            // Compare the result with the fee alone. Counter writes can merge
            // with the fee, so merely excluding a fee-tagged write is unsound.
            self.stage_pending.clone_from(&self.pending);
            if let Some(debit) = debit {
                self.stage_pending.push(debit);
            }
            sim.prepare_writes(&mut self.stage_pending, &mut all_budget, None)?;
            let other = self.stage_pending.iter().any(|write| {
                match write.op {
                    Write::PlaceEntity(_, None) => false,
                    Write::Counter(id, counter) => {
                        if let Some((target, fee_id, _, fee_only)) = fee
                            && write.target == target
                            && id == fee_id
                        {
                            counter.amount != fee_only
                        } else if strict {
                            sim.damage
                                .stage_counter(write.target, id)
                                .or_else(|| sim.counter_slot(write.target, id))
                                .is_some_and(|current| counter.amount != i128::from(current))
                        } else {
                            true
                        }
                    }
                    Write::Tag(tag, present) => {
                        // Entity tags have an independent base even when a
                        // DataLink supplies the same effective tag.
                        let old = match write.target {
                            SlotTarget::Entity(entity) => sim.entities.entity_components
                                [entity.slot as usize]
                                .tags
                                .binary_search(&tag.0)
                                .is_ok(),
                            target => sim.has_tag_slot(target, tag),
                        };
                        old != present
                    }
                    Write::Status(id, present) => {
                        let SlotTarget::Entity(entity) = write.target else {
                            return false;
                        };
                        let exists = sim.entities.statuses.contains(entity, id);
                        if present {
                            !exists || sim.rules.statuses[id.0 as usize].duration.is_some()
                        } else {
                            exists
                        }
                    }
                    Write::Modifier(kind, source, modifier) => {
                        let SlotTarget::Entity(entity) = write.target else {
                            return false;
                        };
                        let requested = match modifier {
                            ModifierWrite::Remove => None,
                            ModifierWrite::Set(factor) => Some(factor),
                        };
                        sim.entities.modifiers.get(entity, source, kind) != requested
                    }
                    _ => true,
                }
            });
            Ok(other
                || fee.is_some_and(|(target, id, current, fee_only)| {
                    !self.stage_pending.iter().any(|write| {
                        write.target == target
                            && matches!(write.op, Write::Counter(counter, _) if counter == id)
                    }) && current != fee_only
                }))
        })();
        // Preview work is real work, even when preparation fails. Derived
        // event reservations remain provisional until the actual commit.
        budget.topology_remaining = all_budget.topology_remaining;
        self.stage_pending.clear();
        result
    }

    pub(super) fn clear(&mut self) {
        self.leaves.clear();
        self.expanded.clear();
        self.expanded_rebound.clear();
        self.bound_targets.clear();
        self.pending.clear();
    }
}

/// Check an entire write set before any of its derived work is committed.
pub(crate) fn derived_limit(
    depth: u8,
    chain: usize,
    frame: usize,
    count: usize,
) -> Result<(), DiagnosticKind> {
    if count == 0 {
        Ok(())
    } else if depth >= MAX_EVENT_DEPTH {
        Err(DiagnosticKind::DepthLimit)
    } else if count > MAX_DERIVED_EVENTS.saturating_sub(chain) {
        Err(DiagnosticKind::EventLimit)
    } else if count > MAX_FRAME_DERIVED_EVENTS.saturating_sub(frame) {
        Err(DiagnosticKind::FrameEventLimit)
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(super) struct DerivedBudget {
    depth: u8,
    chain: usize,
    frame: usize,
    pub(super) reserved: usize,
    pub(super) topology_remaining: usize,
}

impl DerivedBudget {
    pub(super) fn new(depth: u8, chain: usize, frame: usize) -> Self {
        Self {
            depth,
            chain,
            frame,
            reserved: 0,
            topology_remaining: crate::topology::preflight::MAX_TOPOLOGY_WORK,
        }
    }

    pub(super) fn reserve(&mut self, rule: EffectOrigin) -> BucketResult {
        derived_limit(
            self.depth,
            self.chain.saturating_add(self.reserved),
            self.frame.saturating_add(self.reserved),
            1,
        )
        .map_err(|kind| (rule, kind))?;
        self.reserved += 1;
        Ok(())
    }

    pub(super) fn spend_topology(&mut self, work: usize, origin: EffectOrigin) -> BucketResult {
        self.topology_remaining = self
            .topology_remaining
            .checked_sub(work)
            .ok_or((origin, DiagnosticKind::TopologyWorkLimit))?;
        Ok(())
    }
}
