// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use damage::{ChainProgress, Hit, Phase};
use engine_schema::{AbilityId, EffectId, RuleDef};
pub(crate) use writes::BucketWrites;
use writes::{DerivedBudget, PendingWrite};
mod cast;
mod cell_query;
mod collect;
mod dispatch;
mod eject;
mod operation;
mod sequence;
mod writes;
pub(crate) use sequence::Sequences;
use timers::{TimerKind, TimerOccurrence, TimerTarget};

mod index;
pub(crate) use index::{Bucket, EventRules};

#[derive(Clone, Copy)]
pub(crate) struct Event {
    pub(crate) bucket: Option<Bucket>,
    pub(crate) subject: SlotTarget,
    pub(crate) source: Option<SlotHandle>,
    pub(crate) caster_house: Option<HouseId>,
    pub(crate) target: Option<SlotHandle>,
    pub(crate) target_cell: Option<CellCoord>,
    pub(crate) target_surface: Option<SurfaceTarget>,
    pub(crate) depth: u8,
    pub(crate) sequence_parent: Option<usize>,
}

impl Event {
    pub(crate) fn pair(source: SlotHandle, house: Option<HouseId>, target: SlotHandle) -> Self {
        Self {
            bucket: None,
            subject: SlotTarget::Entity(source),
            source: Some(source),
            caster_house: house,
            target: Some(target),
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        }
    }

    pub(crate) fn counter(target: SlotTarget, id: CounterId, depth: u8) -> Self {
        Self {
            bucket: Some(Bucket::Counter(id)),
            subject: target,
            source: None,
            caster_house: None,
            target: None,
            target_cell: None,
            target_surface: None,
            depth,
            sequence_parent: None,
        }
    }

    fn entity(self) -> Option<SlotHandle> {
        match self.subject {
            SlotTarget::Entity(entity) => Some(entity),
            _ => None,
        }
    }

    pub(crate) fn house(self, sim: &Sim) -> Option<HouseId> {
        match self.subject {
            SlotTarget::Entity(entity) => sim.owner_slot(entity),
            SlotTarget::House(house) => Some(house),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EffectOrigin {
    Event(EventId),
    Ability(AbilityId, SlotHandle),
    Cast(CastId, u16, AbilityId),
    /// A previously accepted ownership lease expires with its source.
    /// No live cast or authored event necessarily owns this transaction.
    Retirement,
}

type BucketResult<T = ()> = Result<T, (EffectOrigin, DiagnosticKind)>;
#[derive(Clone, Copy)]
struct EventContext {
    burst_index: u16,
    event: Event,
    firepower: Option<i64>,
}
struct WriteBudget {
    tile_placements: usize,
    effects: usize,
    area: usize,
    ground_impact: bool,
}

impl TimerTarget {
    fn from_subject(subject: SlotTarget) -> Option<Self> {
        match subject {
            SlotTarget::Entity(entity) => Some(Self::Entity(entity)),
            SlotTarget::Global => Some(Self::Global),
            SlotTarget::House(h) => Some(Self::House(h)),
            _ => None,
        }
    }

    fn subject(self) -> SlotTarget {
        match self {
            Self::Entity(entity) => SlotTarget::Entity(entity),
            Self::Global => SlotTarget::Global,
            Self::House(h) => SlotTarget::House(h),
        }
    }
}

impl Sim {
    pub(crate) fn note_cell_entry(&mut self, entity: SlotHandle, cell: CellCoord) {
        let bucket = Bucket::CellEntered;
        if self.event_rules.tracks_cell_entries
            && let Some(template) = self.template_slot(entity)
            && self.event_rules.listens(bucket, template)
        {
            self.cell_entry_events.push(Event {
                bucket: Some(bucket),
                subject: SlotTarget::Entity(entity),
                source: None,
                caster_house: self.owner_slot(entity),
                target: None,
                target_cell: Some(cell),
                target_surface: None,
                depth: 0,
                sequence_parent: None,
            });
        }
        self.note_cell_contact(entity, cell);
    }

    pub(crate) fn note_cell_contact(&mut self, entity: SlotHandle, cell: CellCoord) {
        let mut remaining = self.cell_contact_work_remaining;
        let contacts = self.cell_contact_events(entity, cell, None, &mut remaining);
        self.cell_contact_work_remaining = remaining;
        match contacts {
            Ok(contacts) => self.cell_entry_events.extend(contacts),
            Err(()) => self.cell_contact_budget_exhausted = true,
        }
    }

    pub(crate) fn actor_target(&self, event: Event, actor: ActorSelector) -> Option<SlotTarget> {
        match actor {
            ActorSelector::Self_ => event
                .entity()
                .filter(|&id| self.is_alive_slot(id))
                .map(SlotTarget::Entity),
            ActorSelector::Source => event
                .source
                .filter(|&id| self.is_alive_slot(id))
                .map(SlotTarget::Entity),
            ActorSelector::Target => event
                .target
                .filter(|&id| self.is_alive_slot(id))
                .map(SlotTarget::Entity),
            // Child is admitted only by production's ejection context, whose
            // subject remains the produced child even inside area effects.
            ActorSelector::Child => event
                .entity()
                .filter(|&id| self.is_alive_slot(id))
                .map(SlotTarget::Entity),
            ActorSelector::CasterHouse => event.caster_house.map(SlotTarget::House),
            ActorSelector::SourceHouse => event
                .source
                .and_then(|id| self.owner_slot(id))
                .map(SlotTarget::House),
            ActorSelector::PreviousOwner => match event.bucket {
                Some(Bucket::OwnerChanged(Some((previous, _)))) => {
                    Some(SlotTarget::House(previous))
                }
                _ => None,
            },
            ActorSelector::NewOwner => match event.bucket {
                Some(Bucket::OwnerChanged(Some((_, new)))) => Some(SlotTarget::House(new)),
                _ => None,
            },
            ActorSelector::OwnerHouse => event.house(self).map(SlotTarget::House),
            ActorSelector::OwnerAlliance => match event.subject {
                SlotTarget::Ally(alliance) => Some(SlotTarget::Ally(alliance)),
                _ => event.house(self).map(|house| {
                    SlotTarget::Ally(AllianceId(self.house_setup[house.0 as usize].alliance))
                }),
            },
            ActorSelector::OwnerSide => event
                .house(self)
                .map(|house| SlotTarget::Side(SideId(self.house_setup[house.0 as usize].side))),
            ActorSelector::Global => Some(SlotTarget::Global),
            _ => None,
        }
    }

    pub(crate) fn matches(&self, event: Event, condition: Condition) -> bool {
        match condition {
            Condition::OwnerBound(a) => {
                matches!(self.actor_target(event,a),Some(SlotTarget::Entity(id)) if self.entities.ownership.get(id.slot).is_some())
            }
            Condition::OwnerLinksGte(a, n) => {
                matches!(self.actor_target(event,a),Some(SlotTarget::Entity(id)) if self.dependents(id).len()>=n as usize)
            }
            Condition::HitBy(id) => {
                matches!(event.bucket, Some(Bucket::Damage(_)))
                    && self.damage.context_active
                    && self.damage.warhead == Some(id)
            }
            Condition::HasStatus(actor, status) => match self.actor_target(event, actor) {
                Some(SlotTarget::Entity(entity)) => self.active_status(entity, status),
                _ => false,
            },
            Condition::Ref(id) => conditions::evaluate(self, event, id),
            Condition::LinkedSurface(actor, enabled) => {
                matches!(self.actor_target(event,actor),Some(SlotTarget::Entity(id)) if self.position_slot(id).is_some_and(|pos| self.surface_passability.linked(pos.cell_floor()).any(|id| self.surface_passability.span_enabled(id)==enabled)))
            }
            Condition::InPassRange(actor, radius) => {
                let Some(SlotTarget::Entity(id)) = self.actor_target(event, actor) else {
                    return false;
                };
                self.in_pass_range(id, radius)
            }
            Condition::OnLand(actor, lands) => {
                let node = if actor == ActorSelector::TargetCell {
                    event.target_surface.map(|t| t.node).or_else(|| {
                        event.target_cell.map(|cell| engine_map::SurfaceNode {
                            surface: engine_map::SurfaceId(0),
                            cell,
                        })
                    })
                } else {
                    self.event_pose(event, actor)
                        .filter(|p| p.layer == Layer::Ground)
                        .map(|p| engine_map::SurfaceNode {
                            surface: engine_map::SurfaceId(p.surface_id),
                            cell: p.position.cell_floor(),
                        })
                };
                node.and_then(|node| self.surface_land(node))
                    .is_some_and(|land| lands.contains_code(land))
            }
            Condition::OnLayer(actor, layer) => {
                matches!(self.actor_target(event,actor), Some(SlotTarget::Entity(id)) if self.spatial_pose_slot(id).is_some_and(|pose|pose.layer==crate::area_effects::layer(layer)))
            }
            Condition::ContentTag(actor, index, tag) => {
                matches!(self.actor_target(event,actor),Some(SlotTarget::Entity(id)) if self.is_alive_slot(id)
                    && self.container_children(id).get(usize::from(index)).is_some_and(|&child|
                       self.is_alive_slot(child) && self.has_tag_slot(SlotTarget::Entity(child),tag)))
            }
            Condition::HasContents(actor) => {
                matches!(self.actor_target(event,actor), Some(SlotTarget::Entity(id)) if self.is_alive_slot(id) && !self.container_children(id).is_empty())
            }
            Condition::HasAttachments(actor) => {
                matches!(self.actor_target(event,actor), Some(SlotTarget::Entity(id)) if self.is_alive_slot(id) && !self.attachment_children(id).is_empty())
            }
            Condition::Contains(host, child) => matches!(
                (self.actor_target(event, host), self.actor_target(event, child)),
                (Some(SlotTarget::Entity(host)), Some(SlotTarget::Entity(child)))
                    if self.is_container_child_of(child, host)
            ),
            Condition::CanEnterContainer(child, host) => matches!(
                (self.actor_target(event,child),self.actor_target(event,host)),
                (Some(SlotTarget::Entity(child)),Some(SlotTarget::Entity(host))) if self.can_enter_container(child,host)),
            Condition::TransformFits(actor, template, carry) => {
                let inherit = if carry {
                    engine_schema::TransformInherit::CONTENTS
                } else {
                    engine_schema::TransformInherit::NONE
                };
                matches!(self.actor_target(event,actor),Some(SlotTarget::Entity(id))
                    if self.is_alive_slot(id) && self.transform_pose(id,template,(0,0),inherit).is_some())
            }
            Condition::NavigationIdle(actor) => {
                matches!(self.actor_target(event, actor), Some(SlotTarget::Entity(id)) if self.navigation_idle(id))
            }
            Condition::EntityAlive(actor) => {
                matches!(self.actor_target(event, actor), Some(SlotTarget::Entity(id)) if self.is_alive_slot(id))
            }
            Condition::WeaponEngaged(actor) => {
                matches!(self.actor_target(event, actor), Some(SlotTarget::Entity(id)) if self.is_alive_slot(id) && self.weapons.weapon_engaged_slot(id))
            }
            Condition::SameAlliance(a, b) | Condition::SameOwner(a, b) => {
                let owner = |actor| {
                    self.actor_target(event, actor)
                        .and_then(CastActor::from_target)
                        .and_then(|caster| caster.owner(self))
                };
                owner(a).zip(owner(b)).is_some_and(|(a, b)| {
                    a == b
                        || matches!(condition, Condition::SameAlliance(..))
                            && self.house_setup[a.0 as usize].alliance
                                == self.house_setup[b.0 as usize].alliance
                })
            }
            Condition::OwnerHasEntityWithTag(tag) => event
                .house(self)
                .is_some_and(|house| self.house_has_tagged_entity(house, tag)),
            Condition::TriggeredTimesGte(actor, id, count) => self
                .actor_target(event, actor)
                .and_then(TimerTarget::from_subject)
                .is_some_and(|target| {
                    count >= 0 && self.timers.triggered(target, id) >= count as u64
                }),
            Condition::HasTag {
                actor,
                tag,
                present,
            } => self
                .actor_target(event, actor)
                .is_some_and(|target| self.has_tag_slot(target, tag) == present),
            Condition::CompareValue {
                left,
                right,
                comparison,
            } => self.compare_values(event, left, right, comparison),
            Condition::Chance { pct, salt } => {
                conditions::passes_chance(self.frame, event, pct, salt)
            }
            Condition::FramePhase { period, offset } => {
                self.frame.checked_rem(u64::from(period)) == Some(u64::from(offset))
            }
            Condition::Always => true,
        }
    }

    fn event_context(&self, event: Event) -> EventContext {
        let firepower = if event.bucket == Some(Bucket::ReachTarget) {
            event
                .entity()
                .and_then(|entity| self.impact_firepower(entity))
        } else {
            None
        };
        EventContext {
            event,
            firepower,
            burst_index: 0,
        }
    }

    pub(crate) fn has_post_deal_response(&self, source: SlotHandle) -> bool {
        self.template_slot(source).is_some_and(|template| {
            !self.event_rules.templates[template.0 as usize]
                .get(Bucket::Damage(Phase::PostDeal))
                .is_empty()
        })
    }
    fn write_budget(&self) -> WriteBudget {
        WriteBudget {
            tile_placements: self.tile_placements_remaining,
            effects: self.effect_work_remaining,
            area: self.area_work_remaining,
            ground_impact: false,
        }
    }
    fn save_write_budget(&mut self, budget: WriteBudget) {
        self.tile_placements_remaining = budget.tile_placements;
        self.effect_work_remaining = budget.effects;
        self.area_work_remaining = budget.area;
    }
    fn fail_bucket<const TRACE: bool>(
        &mut self,
        error: (EffectOrigin, DiagnosticKind),
        chain: &mut ChainProgress,
        fused: &mut bool,
    ) {
        chain.status.stopped = true;
        *fused |= error.1 == DiagnosticKind::FrameEventLimit;
        if TRACE {
            self.trace_event(RuleTraceEvent::BucketRejected {
                rule: match error.0 {
                    EffectOrigin::Event(id) => Some(id),
                    _ => None,
                },
                kind: error.1,
            });
        }
        match error.0 {
            EffectOrigin::Event(rule) => self.diagnostics.push(Diagnostic {
                frame: self.frame,
                rule,
                kind: error.1,
            }),
            EffectOrigin::Ability(_, source) => self.reject_weapon_effect(source, error.1),
            EffectOrigin::Retirement => {
                self.reject_ability(AbilityDiagnosticKind::EffectFailure(error.1))
            }
            EffectOrigin::Cast(cast, stage, _) => {
                let reason = AbilityDiagnosticKind::EffectFailure(error.1);
                self.reject_ability(reason);
                if TRACE {
                    self.trace_cast_outcome(None, cast, stage, CastTraceOutcome::Rejected(reason));
                }
            }
        }
    }
    fn commit_bucket<const TRACE: bool>(
        &mut self,
        context: EventContext,
        writes: &mut BucketWrites,
        lanes: Vec<sequence::Lane>,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
        frame_derived: &mut usize,
    ) -> BucketResult<bool> {
        self.commit_operation::<TRACE>(operation::OperationBucket {
            context,
            writes,
            lanes,
            queue,
            chain,
            frame_derived,
            birth: None,
            relocation_contacts: None,
            relocation_cells: &[],
        })
        .map(|result| result.expect("a bucket without a birth cannot block").0)
    }
}

mod validation;
pub(crate) use validation::compute_unsupported;
pub(crate) use validation::validate_placement_houses;

#[cfg(test)]
mod tests;
