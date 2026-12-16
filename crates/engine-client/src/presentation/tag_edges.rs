// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local presentation edges derived from authored logical tags.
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

#[derive(Default, Clone, Copy)]
struct Observed {
    template: u32,
    owner: u32,
    owner_tags: u64,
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
    ) -> Vec<TagEdge> {
        let muted = frame.observer.is_some_and(|id| id != observer)
            || frame.fog.as_ref().is_some_and(|f| f.observer != observer);
        let detect = config
            .events
            .range((AudioEvent::Detected, None)..=(AudioEvent::Detected, Some(u32::MAX)))
            .next()
            .is_some();
        if muted || (!detect && !config.has_tag_edges() && config.watched_tags.is_empty()) {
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
            let was = self
                .previous
                .get(&e.handle)
                .filter(|p| p.template == e.template_id && p.owner == e.house);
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
                owner: e.house,
                ..Default::default()
            };
            let mut watch = false;
            if e.house == observer && !config.watched_tags.is_empty() {
                watch = true;
                for (n, &tag) in config.watched_tags.iter().enumerate() {
                    if has_tag(e.handle, tag) {
                        let bit = 1u64 << n;
                        state.owner_tags |= bit;
                        if was.is_some_and(|p| p.owner_tags & bit == 0) {
                            emit(AudioEvent::TagEntered(tag))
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
            if detect && e.house != observer && frame.radar_enabled && detected(e) {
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
