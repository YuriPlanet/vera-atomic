// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

mod arbitration;
mod expansion;
mod submission;
use engine_schema::{ArmorId, DamageOverflow, ModifierKind, StatusId, TileEffectId, WarheadId};

/// The variant order is the canonical write order within one target.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Tag(TagId),
    Counter(CounterId),
    Signal(EventId),
    Damage(Option<WarheadId>),
    Heal,
    TileEffect(TileEffectId),
    PreventDeath,
    SetDamage,
    Absorbed,
    Destroy,
    Modifier(ModifierKind, SlotHandle),
    Status(StatusId),
}

#[derive(Clone, Copy)]
enum Write {
    Tag(TagId, bool),
    Counter(CounterId, CounterWrite),
    Signal(EventId, TimerWrite),
    Damage(Option<WarheadId>, i128),
    Heal(i128),
    TileEffect(TileEffectId),
    PreventDeath,
    SetDamage(i64),
    Absorbed(i64),
    Destroy,
    Modifier(ModifierKind, SlotHandle, ModifierWrite),
    Status(StatusId, bool),
}

#[derive(Clone, Copy)]
struct CounterWrite {
    amount: i128,
    intercept: Option<Interception>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Interception {
    Legacy,
    Redirect(ArmorId, i64, i64, DamageOverflow),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DamageRewrite {
    Intercept(SlotTarget, CounterId, Interception),
    Replace(SlotTarget, i64),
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
            Self::Signal(id, _) => Field::Signal(id),
            Self::Damage(id, _) => Field::Damage(id),
            Self::Heal(_) => Field::Heal,
            Self::TileEffect(id) => Field::TileEffect(id),
            Self::PreventDeath => Field::PreventDeath,
            Self::SetDamage(_) => Field::SetDamage,
            Self::Absorbed(_) => Field::Absorbed,
            Self::Destroy => Field::Destroy,
            Self::Modifier(kind, source, _) => Field::Modifier(kind, source),
            Self::Status(id, _) => Field::Status(id),
        }
    }

    fn merge(&mut self, other: Self) {
        match (self, other) {
            (Self::Tag(_, a), Self::Tag(_, b)) | (Self::Status(_, a), Self::Status(_, b)) => {
                *a &= b
            }
            (Self::Counter(_, a), Self::Counter(_, b)) => {
                a.amount += b.amount;
                a.intercept = a.intercept.or(b.intercept);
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
            (Self::Modifier(_, _, a), Self::Modifier(_, _, b)) => *a = (*a).min(b),
            (
                Self::TileEffect(_)
                | Self::PreventDeath
                | Self::SetDamage(_)
                | Self::Absorbed(_)
                | Self::Destroy,
                _,
            ) => {}
            _ => unreachable!("writes are grouped by field"),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PendingWrite {
    target: SlotTarget,
    op: Write,
    rule: EventId,
    event: Event,
    damage_origin: Option<DamageOrigin>,
}

#[derive(Clone, Copy)]
struct DamageOrigin {
    source: SlotHandle,
    house: HouseId,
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
        (Some(origin.house), Some(origin.source), None)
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
    pub(super) leaves: Vec<(EventId, Effect, Event)>,
    expanded: Vec<(EventId, Effect, Event)>,
    pub(super) pending: Vec<PendingWrite>,
}

fn spend_effect_work(budget: &mut usize, count: usize, rule: EventId) -> BucketResult {
    if count > *budget {
        *budget = 0;
        Err((rule, DiagnosticKind::EffectWorkLimit))
    } else {
        *budget -= count;
        Ok(())
    }
}

impl BucketWrites {
    pub(super) fn clear(&mut self) {
        self.leaves.clear();
        self.expanded.clear();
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
}

impl DerivedBudget {
    pub(super) fn new(depth: u8, chain: usize, frame: usize) -> Self {
        Self {
            depth,
            chain,
            frame,
            reserved: 0,
        }
    }

    pub(super) fn reserve(&mut self, rule: EventId) -> BucketResult {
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
}
