// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

mod arbitration;
mod bindings;
mod damage_stages;
mod emission;
mod enqueue;
mod expansion;
#[cfg(test)]
mod outcome_tests;
mod ownership;
mod ownership_slots;
mod placement;
mod sortie;
mod submission;
mod transfer;
use engine_schema::{CellFieldId, ModifierKind, StatusId, TileEffectId, TileResourceId, WarheadId};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct TransferTerms {
    share: Option<i64>,
    limit: Option<i64>,
    scale: Option<(i64, CounterId)>,
}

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
    Fog(bool, bool, u32, CellCoord, u16, u32),
    Notice(TagId, Option<HouseId>),
    MapSight,
    MapShroud(u16),
    PreventDeath,
    SetDamage,
    Destroy,
    Modifier(ModifierKind, SlotHandle),
    Status(StatusId),
    Impulse,
    Launch(TemplateId, SlotHandle),
    Transfer(CounterId, SlotTarget, CounterId, i64, TransferTerms),
    TileTransfer(TileResourceId, CellCoord, CounterId, i64, Option<i64>),
    Deposit(CellFieldId, CellCoord),
    TileAdd(TileResourceId, CellCoord),
    TileSet(TileResourceId, CellCoord),
    Topology(u8, Option<SlotHandle>),
    Appearance,
    LinkEntities,
    Owner(u8, Option<HouseId>),
    Transform(TemplateId, engine_schema::TransformInherit, (i32, i32)),
    Enqueue(AbilityId),
    Move(i32, i32),
    HouseOutcome,
    SurfaceSpan(engine_schema::SurfaceSpanId),
    PlaceEntity(Option<CellCoord>),
    PlacementSignal(engine_schema::CellPlacementId),
    Emit(TemplateId, CellCoord, u16),
    Flight(TemplateId, Option<TemplateId>, u16, CellCoord),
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
    Fog(crate::FogOp),
    Notice(TagId, Option<HouseId>),
    MapSight(bool),
    MapShroud(u16, bool),
    PreventDeath,
    SetDamage(i64),
    Destroy,
    Modifier(ModifierKind, SlotHandle, ModifierWrite),
    Status(StatusId, bool),
    Impulse(i128, i128, i128, engine_schema::LocomotorId, bool),
    Launch(TemplateId, SlotHandle),
    Transfer(CounterId, SlotTarget, CounterId, i64, TransferTerms),
    TileTransfer(TileResourceId, CellCoord, CounterId, i64, Option<i64>),
    AddField(CellFieldId, CellCoord, u32, u16),
    TileAdd(TileResourceId, CellCoord, i128),
    TileSet(TileResourceId, CellCoord, i64),
    Topology(crate::topology::TopologyOp),
    Appearance(Option<crate::ObservedIdentity>),
    LinkEntities(SlotHandle, SlotHandle, engine_schema::DataLinkId),
    RecordOwner,
    BindOwner(SlotHandle, u16, bool),
    ClaimOwner(HouseId),
    ReleaseOwners,
    TransferOwner(HouseId),
    RestoreOwner,
    Transform(TemplateId, engine_schema::TransformInherit, (i32, i32)),
    Enqueue(AbilityId, enqueue::Request),
    Move(CellCoord),
    HouseOutcome(crate::HouseOutcome),
    SurfaceSpan(
        engine_schema::SurfaceSpanId,
        bool,
        engine_schema::OccupiedSurfacePolicy,
    ),
    Emit(
        TemplateId,
        CellCoord,
        u16,
        Option<crate::projectile::EmissionOrigin>,
    ),
    Flight(sortie::Flight),
    PlacementSignal(engine_schema::CellPlacementId, EventId),
    PlaceEntity(
        engine_schema::CellPlacementId,
        Option<(CellCoord, engine_schema::TemplateId)>,
    ),
}

#[derive(Clone, Copy)]
struct CounterWrite {
    prior: Option<i64>,
    // Presentation only. Mixed writes cannot be attributed to one source.
    attributable: bool,
    amount: i128,
    set: Option<i64>,
}

#[derive(Clone, Copy, Default)]
struct TimerWrite {
    paused: Option<bool>,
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
            Self::Fog(op) => Field::Fog(
                op.full_map,
                op.reveal,
                op.house_mask,
                op.center,
                op.radius,
                op.duration,
            ),
            Self::Notice(tag, receiver) => Field::Notice(tag, receiver),
            Self::MapSight(_) => Field::MapSight,
            Self::MapShroud(radius, _) => Field::MapShroud(radius),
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
            Self::AddField(id, cell, ..) => Field::Deposit(id, cell),
            Self::TileAdd(id, cell, _) => Field::TileAdd(id, cell),
            Self::TileSet(id, cell, _) => Field::TileSet(id, cell),
            Self::Appearance(_) => Field::Appearance,
            Self::LinkEntities(..) => Field::LinkEntities,
            Self::Topology(op) => match op {
                crate::topology::TopologyOp::Enter { host, .. } => Field::Topology(0, Some(host)),
                crate::topology::TopologyOp::Exit { .. } => Field::Topology(1, None),
                crate::topology::TopologyOp::Release { .. } => Field::Topology(6, None),
                crate::topology::TopologyOp::Attach { host, .. } => Field::Topology(2, Some(host)),
                crate::topology::TopologyOp::Detach { .. } => Field::Topology(3, None),
                crate::topology::TopologyOp::Place { .. } => Field::Topology(4, None),
                crate::topology::TopologyOp::PlaceAt { .. } => Field::Topology(5, None),
            },
            Self::RecordOwner => Field::Owner(0, None),
            Self::BindOwner(..) | Self::ClaimOwner(_) | Self::ReleaseOwners => {
                Field::Owner(3, None)
            }
            Self::TransferOwner(house) => Field::Owner(1, Some(house)),
            Self::RestoreOwner => Field::Owner(2, None),
            Self::Transform(template, inherit, offset) => {
                Field::Transform(template, inherit, offset)
            }
            Self::Enqueue(ability, _) => Field::Enqueue(ability),
            Self::Move(cell) => Field::Move(cell.x, cell.y),
            Self::HouseOutcome(_) => Field::HouseOutcome,
            Self::SurfaceSpan(id, _, _) => Field::SurfaceSpan(id),
            Self::Emit(t, c, h, _) => Field::Emit(t, c, h),
            Self::Flight(f) => Field::Flight(f.host, f.member, f.count, f.target),
            Self::PlaceEntity(_, cell) => Field::PlaceEntity(cell.map(|(pos, _)| pos)),
            Self::PlacementSignal(placement, _) => Field::PlacementSignal(placement),
        }
    }

    fn merge(&mut self, other: Self) {
        match (self, other) {
            (Self::Tag(_, a), Self::Tag(_, b)) | (Self::Status(_, a), Self::Status(_, b)) => {
                *a &= b
            }
            (Self::Counter(_, a), Self::Counter(_, b)) => {
                a.attributable = false;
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
                a.paused = a.paused.max(b.paused);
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
            (Self::AddField(_, _, a, r), Self::AddField(_, _, b, s)) => {
                *a = a.saturating_add(b);
                *r = (*r).max(s);
            }
            (Self::TileAdd(_, _, a), Self::TileAdd(_, _, b)) => *a = a.saturating_add(b),
            (Self::MapSight(a), Self::MapSight(b))
            | (Self::MapShroud(_, a), Self::MapShroud(_, b)) => *a &= b,
            (
                Self::TileEffect(..)
                | Self::Fog(_)
                | Self::Notice(..)
                | Self::MapSight(_)
                | Self::MapShroud(..)
                | Self::PreventDeath
                | Self::SetDamage(_)
                | Self::Destroy,
                _,
            ) => {}
            (Self::Appearance(a), Self::Appearance(b)) => debug_assert_eq!(*a, b),
            (Self::HouseOutcome(a), Self::HouseOutcome(b)) => debug_assert_eq!(*a, b),
            (Self::SurfaceSpan(_, a, policy), Self::SurfaceSpan(_, b, other)) => {
                *a &= b;
                *policy = (*policy).min(other);
            }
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
    pub(super) fog: Option<crate::PreparedFog>,
    pub(super) remaining: i64,
    pub(super) topology: Vec<crate::topology::PreparedTopology>,
    pub(super) retired: Vec<SlotHandle>,
    pub(super) refund_operations: Vec<crate::operation_store::OperationHandle>,
    pub(super) revoked: Vec<crate::operation_store::OperationHandle>,
    pub(super) placement_diagnostics: Vec<(EffectOrigin, DiagnosticKind)>,
    pub(super) cell_contacts: Vec<Event>,
    pub(super) bindings: Vec<(SlotHandle, crate::world::owner::Ownership)>,
    pub(super) owner_changes: Vec<Event>,
    pub(super) transforms: Vec<(
        SlotHandle,
        TemplateId,
        SpatialPose,
        Option<crate::movement::CellLease>,
    )>,
}

/// Preflighted lifecycle writes whose operation refunds are committed.
pub(super) struct AuthorizedWrites {
    pub(super) fog: Option<crate::PreparedFog>,
    pub(super) topology: Vec<crate::topology::PreparedTopology>,
    pub(super) retired: Vec<SlotHandle>,
    pub(super) revoked: Vec<crate::operation_store::OperationHandle>,
    pub(super) placement_diagnostics: Vec<(EffectOrigin, DiagnosticKind)>,
    pub(super) cell_contacts: Vec<Event>,
    pub(super) bindings: Vec<(SlotHandle, crate::world::owner::Ownership)>,
    pub(super) owner_changes: Vec<Event>,
    pub(super) transforms: Vec<(
        SlotHandle,
        TemplateId,
        SpatialPose,
        Option<crate::movement::CellLease>,
    )>,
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
    expanded_rebound: Vec<Option<i64>>,
    pub(super) rays: Vec<crate::PresentationEvent>,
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

    /// Carry a single payment intent through deferred sequences. Expand
    /// only at the boundary shared by the dry run and the real write set.
    pub(super) fn payment_writes(self, sim: &Sim) -> impl Iterator<Item = Self> + '_ {
        let ability = match self.rule {
            EffectOrigin::Ability(id, _) | EffectOrigin::Cast(_, _, id) => id,
            EffectOrigin::Event(_) | EffectOrigin::Retirement => {
                unreachable!("operation fee requires an ability")
            }
        };
        let other = sim.rules.abilities[ability.0 as usize]
            .costs()
            .iter()
            .skip(1)
            .map(move |c| {
                let target = if sim.rules.counters()[c.counter.0 as usize].scope
                    == engine_schema::Scope::House
                {
                    SlotTarget::House(self.event.caster_house.expect("initiating house"))
                } else {
                    self.target
                };
                Self::ability_debit(self.event, self.rule, target, c.counter, c.amount)
            });
        std::iter::once(self).chain(other)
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
                    prior: None,
                    attributable: false,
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
    /// Check allocator capacity after all of the bucket's other births.
    pub(super) fn birth_fits(&self, sim: &Sim) -> bool {
        let (retired_storage, retired_external) = sim.transform_retired_slots(&self.pending);
        let launches = self.pending.iter().map(|w| w.op.births()).sum::<usize>();
        sim.registry.available().saturating_sub(retired_external) > launches
            && sim.entities.available().saturating_sub(retired_storage) > launches
    }

    /// A proposed cast fee must not turn an otherwise empty stage into a cast.
    pub(super) fn preview_gameplay_writes(
        &mut self,
        sim: &Sim,
        budget: &mut DerivedBudget,
        debit: Option<PendingWrite>,
    ) -> BucketResult<bool> {
        if self.pending.is_empty() {
            return Ok(false);
        }
        let fee = |debit: PendingWrite| {
            let Write::OperationDebit(counter, fee) = debit.op else {
                unreachable!("cast debit is a counter write");
            };
            let current = sim
                .damage
                .stage_counter(debit.target, counter)
                .or_else(|| sim.counter_slot(debit.target, counter))
                .expect("validated cast debit counter");
            let def = &sim.rules.counters()[counter.0 as usize];
            let fee_only =
                (i128::from(current) + fee.amount).clamp(i128::from(def.min), i128::from(def.max));
            (debit.target, counter, i128::from(current), fee_only)
        };
        let fees = || {
            debit
                .into_iter()
                .flat_map(|d| d.payment_writes(sim))
                .map(fee)
        };
        let mut all_budget = *budget;
        let result = (|| {
            // Compare the result with the fee alone. Counter writes can merge
            // with the fee, so merely excluding a fee-tagged write is unsound.
            self.stage_pending.clone_from(&self.pending);
            if let Some(debit) = debit {
                self.stage_pending.extend(debit.payment_writes(sim));
            }
            sim.prepare_writes(&mut self.stage_pending, &mut all_budget, None)?;
            let other = self.stage_pending.iter().any(|write| {
                match write.op {
                    Write::PlaceEntity(_, None) => false,
                    Write::Counter(id, counter) => {
                        if let Some((_, _, _, fee_only)) =
                            fees().find(|&(t, i, _, _)| t == write.target && i == id)
                        {
                            counter.amount != fee_only
                        } else {
                            sim.damage
                                .stage_counter(write.target, id)
                                .or_else(|| sim.counter_slot(write.target, id))
                                .is_some_and(|current| counter.amount != i128::from(current))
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
                || fees().any(|(target, id, current, fee_only)| {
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
        self.rays.clear();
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
