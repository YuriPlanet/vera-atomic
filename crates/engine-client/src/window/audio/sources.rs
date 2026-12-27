// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Event edges which cannot be inferred from a visible carrier's passenger count.
use super::*;
use crate::presentation::tag_edges::TagEdge;
use engine_sim::{AbilityTarget, CastId, OperationId, OperationPhase};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct SourceEdges {
    last: Option<u64>,
    charges: Vec<Option<i64>>,
    watches: Vec<Watch>,
}

/// Reset the edge baseline on gaps and failed authorization. A reminder keeps
/// its own last played tick even if the condition toggles between samples.
#[derive(Default)]
struct Watch {
    previous: Option<bool>,
    last: Option<u64>,
}

impl Watch {
    fn edge(&mut self, current: Option<bool>, tick: u64, repeat: u16) -> Option<bool> {
        let previous = std::mem::replace(&mut self.previous, current)?;
        let active = current?;
        if !active {
            return previous.then_some(false);
        }
        let due = if repeat == 0 {
            !previous
        } else {
            self.last
                .is_none_or(|at| tick.saturating_sub(at) >= u64::from(repeat))
        };
        if due {
            self.last = Some(tick);
            Some(true)
        } else {
            None
        }
    }
}

#[test]
fn house_edge_rearms_without_replaying_or_shortening_a_reminder() {
    let mut notice = Watch::default();
    for (tick, active, expected) in [
        (1, Some(false), None),
        (2, Some(true), Some(true)),
        (3, Some(false), Some(false)),
        (4, Some(true), None),
        (1801, Some(true), None),
        (1802, Some(true), Some(true)),
        (1803, None, None),
        (1804, Some(false), None),
    ] {
        assert_eq!(notice.edge(active, tick, 1800), expected);
    }
    let mut edge = Watch::default();
    assert_eq!(edge.edge(Some(true), 5, 0), None);
    assert_eq!(edge.edge(Some(true), 6, 0), None);
    assert_eq!(edge.edge(Some(false), 7, 0), Some(false));
    assert_eq!(edge.edge(Some(true), 8, 0), Some(true));
}

impl Prompt {
    pub(super) fn order_response(
        mut self,
        config: &AudioConfig,
        host: &SessionHost,
        cues: &[Cue],
    ) -> Self {
        match self.event {
            AudioEvent::Attack => {
                // Query the accepted order even on approach or during reload.
                // A shot may already have consumed its target in this frame.
                let weapon = self
                    .actor
                    .and_then(EntityId::from_wire)
                    .and_then(|id| host.sim().ordered_weapon(LOCAL_HOUSE, id))
                    .map(|id| id.0)
                    .or_else(|| {
                        cues.iter().find_map(|cue| match cue.kind {
                            CueKind::WeaponFired {
                                source, ability, ..
                            } if Some(source.0) == self.actor => Some(ability),
                            _ => None,
                        })
                    });
                if let Some(event) = weapon
                    .map(AudioEvent::Order)
                    .filter(|&e| config.event_binding(e, self.template).is_some())
                {
                    self.event = event;
                }
            }
            AudioEvent::Gather | AudioEvent::Deliver
                if config.event_binding(self.event, self.template).is_none() =>
            {
                self.event = AudioEvent::Move
            }
            _ => {}
        }
        self
    }
}

/// An input step needs a real target receipt. A direct dispatch can select
/// on admission, a cursor confirms later, and a consumed actor may already
/// have disappeared when the first effect reaches this frame.
pub(super) fn targeted_order(
    host: &SessionHost,
    id: EntityId,
    cast: CastId,
    selection: Option<(u16, AbilityTarget)>,
) -> Option<engine_schema::AbilityId> {
    let sim = host.sim();
    if sim.owner(id) == Some(LOCAL_HOUSE)
        && let Some(active) = sim.cast_session(id, cast)
        && active.house == LOCAL_HOUSE
        && active.stage == 0
        && let Some(selected) = active.selected
        && selection.is_none_or(|expected| expected == (active.attempt, selected))
    {
        return Some(active.ability);
    }
    let operation = OperationId::Cast {
        caster: id.into(),
        cast,
    };
    sim.operation_feedback(LOCAL_HOUSE).find_map(|r| {
        (r.operation == operation && r.phase == OperationPhase::FirstEffect).then_some(r.ability)
    })
}

impl SourceEdges {
    /// Only a new, accepted local request can speak. The old packet is
    /// required for a transformation that retired its caster in this tick.
    pub(super) fn admitted_voice(
        &self,
        config: &AudioConfig,
        host: &SessionHost,
        previous: &RenderFramePacket,
        frame: &RenderFramePacket,
    ) -> Option<Prompt> {
        if !Self::local_snapshot(host, frame)
            || !self.continues(frame)
            || previous.observer != frame.observer
            || previous.frame.checked_add(1) != Some(frame.frame)
        {
            return None;
        }
        host.sim()
            .operation_feedback(LOCAL_HOUSE)
            .find_map(|feedback| {
                let event = AudioEvent::Order(feedback.ability.0);
                if feedback.phase != engine_sim::OperationPhase::Waiting
                    || !config.has_audio_event(event)
                {
                    return None;
                }
                let OperationId::Cast {
                    caster: engine_sim::AbilityCaster::Entity(id),
                    cast,
                } = feedback.operation
                else {
                    return None;
                };
                let actor = owned(previous, Handle(id.to_wire()))?;
                config.event_binding(event, Some(actor.template_id))?;
                let rules = host.rules();
                if rules.abilities[feedback.ability.0 as usize]
                    .cast_steps
                    .first()
                    .is_some_and(|step| {
                        let step = &rules.cast_steps[step.0 as usize];
                        step.input.is_some() && step.auto_search_area.is_none()
                    })
                    && targeted_order(host, id, cast, None) != Some(feedback.ability)
                {
                    return None;
                }
                Some(Prompt::for_entity(event, actor))
            })
    }

    fn local_snapshot(host: &SessionHost, frame: &RenderFramePacket) -> bool {
        frame.frame == host.sim().frame()
            && frame.observer == Some(LOCAL_HOUSE.0)
            && frame
                .fog
                .as_ref()
                .is_none_or(|fog| fog.observer == LOCAL_HOUSE.0)
    }

    fn continues(&self, frame: &RenderFramePacket) -> bool {
        self.last
            .is_some_and(|last| frame.frame.checked_sub(last) == Some(1))
    }

    pub(super) fn observe(
        &mut self,
        config: &AudioConfig,
        host: &SessionHost,
        frame: &RenderFramePacket,
        edges: &mut Vec<TagEdge>,
    ) -> Vec<Prompt> {
        if !Self::local_snapshot(host, frame) {
            *self = Self::default();
            return Vec::new();
        }
        if self.last == Some(frame.frame) {
            return Vec::new();
        }
        let live = self.continues(frame);
        if !live {
            self.watches.clear();
        }
        self.last = Some(frame.frame);
        let mut changes = Vec::new();
        let counters = config.events.range(
            (AudioEvent::CounterPositive(0), None)..=(AudioEvent::CounterPositive(u32::MAX), None),
        );
        for (index, (&(event, _), _)) in counters.enumerate() {
            let AudioEvent::CounterPositive(id) = event else {
                continue;
            };
            let now = host
                .sim()
                .counter(ScopeTarget::House(LOCAL_HOUSE), CounterId(id));
            if self.charges.len() <= index {
                self.charges.push(now);
            } else {
                let was = std::mem::replace(&mut self.charges[index], now);
                if live && was == Some(0) && now.is_some_and(|value| value > 0) {
                    changes.push(Prompt::global(event));
                }
            }
        }
        let mut budget = engine_sim::MAX_UI_BUTTON_CONDITION_WORK;
        self.watches
            .resize_with(config.watches.len(), Watch::default);
        for ((&id, &repeat), watch) in config.watches.iter().zip(&mut self.watches) {
            let current = host
                .sim()
                .observe_house_condition(LOCAL_HOUSE, engine_schema::ConditionId(id), &mut budget)
                .ok();
            if let Some(active) = watch.edge(current, frame.frame, repeat) {
                let event = if active {
                    AudioEvent::ConditionEntered(id)
                } else {
                    AudioEvent::ConditionExited(id)
                };
                if config.has_audio_event(event) {
                    changes.push(Prompt::global(event));
                }
            }
        }
        if live {
            changes.extend(
                host.sim()
                    .operation_feedback(LOCAL_HOUSE)
                    .filter(|update| update.phase == engine_sim::OperationPhase::FirstEffect)
                    .map(|update| AudioEvent::Activated(update.ability.0))
                    .chain(
                        host.sim()
                            .broadcast_activations(LOCAL_HOUSE)
                            .map(|id| AudioEvent::Broadcast(id.0)),
                    )
                    .filter(|&event| config.has_audio_event(event))
                    .map(Prompt::global),
            );
            if config.has_audio_event(AudioEvent::Discovered) {
                for site in host
                    .sim()
                    .site_announcements(LOCAL_HOUSE)
                    .filter(|s| !s.allied)
                {
                    changes.push(Prompt {
                        template: Some(site.template.0),
                        ..Prompt::global(AudioEvent::Discovered)
                    });
                }
            }
            airborne(config, frame, host.sim().airborne_exits(), edges);
        }
        changes
    }
}

/// Join committed departures to the authorized snapshot, never inspect hidden cargo.
/// New sightings alone, stale handles or either endpoint in fog cannot produce a sound.
pub(super) fn airborne(
    config: &AudioConfig,
    frame: &RenderFramePacket,
    exits: &[(EntityId, EntityId)],
    edges: &mut Vec<TagEdge>,
) {
    let event = AudioEvent::PassengerReleased;
    if exits.is_empty() || !config.has_audio_event(event) {
        return;
    }
    // Mark only the endpoints of this frame's releases, even on a 20k-unit scene.
    let mut visible: HashMap<_, _> = exits
        .iter()
        .flat_map(|&(host, passenger)| [host, passenger])
        .map(|actor| (Handle(actor.to_wire()), None))
        .collect();
    for entity in &frame.entities {
        if entity.identity.identified()
            && !entity.blueprint_pending
            && let Some(slot) = visible.get_mut(&entity.handle)
        {
            *slot = Some(entity);
        }
    }
    for &(carrier, passenger) in exits {
        let Some(Some(source)) = visible.get(&Handle(carrier.to_wire())) else {
            continue;
        };
        if !config
            .events
            .contains_key(&(event, Some(source.template_id)))
        {
            continue;
        }
        let Some(Some(released)) = visible.get(&Handle(passenger.to_wire())) else {
            continue;
        };
        edges.push(TagEdge {
            entity: source.handle,
            template: source.template_id,
            event,
            position: Point {
                x: released.x,
                y: released.y,
                z: released.z,
            },
        });
    }
}
