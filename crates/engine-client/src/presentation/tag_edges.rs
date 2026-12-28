// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local presentation edges derived from authored tags and visible carriers.
use super::audio::{AudioConfig, AudioEvent};
use engine_render_proto::{
    Handle, RenderFramePacket,
    fx::{AudioTrigger, Point},
};
use std::collections::HashMap;

/// A visible entity entered an authored phase. This is presentation state only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TagEdge {
    pub entity: Handle,
    pub template: u32,
    pub event: AudioEvent,
    pub position: Point,
}

/// A newly revealed template or a reused handle is not a capture. Both
/// callers only supply a prior observation of this exact generation.
pub(crate) fn gained(
    observer: u32,
    current: &engine_render_proto::Entity,
    previous: Option<(u32, u32)>,
) -> bool {
    !current.blueprint_pending
        && current.identity.controlled_by(observer)
        && previous
            .is_some_and(|(template, owner)| template == current.template_id && owner != observer)
}

/// Compare at most 64 checked tag bindings. Additional observers each own their
/// sampling history, so muted audio and rendering visibility remain independent.
pub(crate) fn sample_tags(
    tags: &[u32],
    previous: Option<u64>,
    mut test: impl FnMut(u32) -> bool,
) -> (u64, u64) {
    let mut current = 0;
    for (i, &t) in tags.iter().enumerate() {
        if test(t) {
            current |= 1u64 << i;
        }
    }
    (current, current & !previous.unwrap_or(current))
}

#[derive(Default, Clone, Copy)]
struct Observed {
    template: u32,
    owner: u32,
    owner_tags: u64,
    controllable: bool,
    passengers: Option<usize>,
    phases: u8,
    detected: bool,
}

#[derive(Default)]
pub struct TagEdges {
    observer: Option<u32>,
    last_frame: Option<u64>,
    previous: HashMap<Handle, Observed>,
    next: HashMap<Handle, Observed>,
}

impl TagEdges {
    /// Only pass an observer-filtered packet. New and re-observed entities seed
    /// their state without replaying edges that happened out of view.
    pub fn observe(
        &mut self,
        observer: u32,
        frame: &RenderFramePacket,
        config: &AudioConfig,
        mut detected: impl FnMut(&engine_render_proto::Entity) -> bool,
        mut has_tag: impl FnMut(Handle, u32) -> bool,
        mut passengers: impl FnMut(Handle) -> Option<usize>,
    ) -> Vec<TagEdge> {
        let muted = frame.observer.is_some_and(|id| id != observer)
            || frame.fog.as_ref().is_some_and(|f| f.observer != observer);
        let detect = config.has_audio_event(AudioEvent::Detected);
        let control = frame.observer == Some(observer)
            && (config.has_audio_event(AudioEvent::ControlLost)
                || config.has_audio_event(AudioEvent::ControlRestored));
        let carriers = config.has_audio_event(AudioEvent::PassengerEntered)
            || config.has_audio_event(AudioEvent::PassengerExited);
        let changes =
            frame.observer == Some(observer) && config.has_audio_event(AudioEvent::OwnershipGained);
        if muted
            || (!detect
                && !carriers
                && !changes
                && !control
                && !config.has_tag_edges()
                && config.watched_tags.is_empty())
        {
            self.previous.clear();
            self.last_frame = None;
            return Vec::new();
        }
        let baseline = self.observer != Some(observer)
            || self
                .last_frame
                .is_none_or(|last| frame.frame < last || frame.frame - last > 1);
        if baseline {
            self.previous.clear();
        }
        self.observer = Some(observer);
        self.last_frame = Some(frame.frame);
        let mut edges = Vec::new();
        // Walk the authorized packet in producer order. Hash maps only provide
        // lookups and recycle their allocations across successive frames.
        for e in frame.entities.iter().filter(|e| !e.blueprint_pending) {
            let Some(owner) = e.identity.known_house() else {
                continue;
            };
            let known = self
                .previous
                .get(&e.handle)
                .filter(|p| p.template == e.template_id);
            let was = known.filter(|p| p.owner == owner);
            let mut emit = |event| {
                edges.push(TagEdge {
                    entity: e.handle,
                    template: e.template_id,
                    event,
                    position: Point {
                        x: e.x,
                        y: e.y,
                        z: e.z,
                    },
                })
            };
            let mut state = Observed {
                template: e.template_id,
                owner,
                ..Default::default()
            };
            let mut watch = changes
                && config
                    .events
                    .contains_key(&(AudioEvent::OwnershipGained, Some(e.template_id)));
            if watch
                && gained(
                    observer,
                    e,
                    known.map(|before| (before.template, before.owner)),
                )
            {
                emit(AudioEvent::OwnershipGained);
            }
            if control && owner == observer {
                let bound = |event| config.events.contains_key(&(event, Some(e.template_id)));
                if bound(AudioEvent::ControlLost) || bound(AudioEvent::ControlRestored) {
                    watch = true;
                    state.controllable = e.identity.controlled_by(observer);
                    if was.is_some_and(|old| old.controllable != state.controllable) {
                        emit(if state.controllable {
                            AudioEvent::ControlRestored
                        } else {
                            AudioEvent::ControlLost
                        });
                    }
                }
            }
            if e.identity.controlled_by(observer) && !config.watched_tags.is_empty() {
                watch = true;
                let (tags, mut entered) =
                    sample_tags(&config.watched_tags, was.map(|p| p.owner_tags), |tag| {
                        has_tag(e.handle, tag)
                    });
                state.owner_tags = tags;
                while entered != 0 {
                    emit(AudioEvent::TagEntered(
                        config.watched_tags[entered.trailing_zeros() as usize],
                    ));
                    entered &= entered - 1;
                }
            }
            if carriers && e.identity.controlled_by(observer) {
                let bound = |event| config.events.contains_key(&(event, Some(e.template_id)));
                if bound(AudioEvent::PassengerEntered) || bound(AudioEvent::PassengerExited) {
                    watch = true;
                    state.passengers = passengers(e.handle);
                    if let Some((before, after)) =
                        was.and_then(|p| p.passengers).zip(state.passengers)
                    {
                        if after > before && bound(AudioEvent::PassengerEntered) {
                            emit(AudioEvent::PassengerEntered);
                        } else if after < before && bound(AudioEvent::PassengerExited) {
                            emit(AudioEvent::PassengerExited);
                        }
                    }
                }
            }
            if config.has_tag_edges() {
                for (n, (event, tag)) in config.tag_edges(e.template_id).enumerate() {
                    watch = true;
                    if has_tag(e.handle, tag) {
                        let bit = 1u8 << n;
                        state.phases |= bit;
                        if was.is_some_and(|p| p.phases & bit == 0) {
                            emit(event)
                        }
                    }
                }
            }
            // A detection is itself a new observation, unlike a tag change.
            if detect && owner != observer && frame.radar_enabled && detected(e) {
                state.detected = true;
                watch = true;
                if !baseline && was.is_none_or(|p| !p.detected) {
                    emit(AudioEvent::Detected)
                }
            }
            if watch {
                self.next.insert(e.handle, state);
            }
        }
        std::mem::swap(&mut self.previous, &mut self.next);
        self.next.clear();
        edges
    }
}

/// Map edges through the same configured sound scheduler as other local audio.
pub fn audio_triggers(
    frame: u64,
    edges: &[TagEdge],
    config: &AudioConfig,
    side: Option<u32>,
) -> Vec<AudioTrigger> {
    edges
        .iter()
        .enumerate()
        .filter_map(|(index, edge)| {
            let sequence = (u32::MAX / 2).saturating_add(index as u32);
            config.trigger_for_side(
                edge.event,
                Some(edge.template),
                side,
                frame,
                sequence,
                edge.position,
            )
        })
        .collect()
}
