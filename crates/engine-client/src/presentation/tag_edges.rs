// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local presentation edges derived from authored logical tags.
use super::audio::{AudioConfig, AudioEvent};
use engine_render_proto::{
    Handle, RenderFramePacket,
    fx::{AudioTrigger, Point},
};
use std::collections::BTreeMap;

/// A visible entity entered an authored phase. This is presentation state only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TagEdge {
    pub entity: Handle,
    pub template: u32,
    pub event: AudioEvent,
    pub position: Point,
}

#[derive(Default)]
pub struct TagEdges {
    observer: Option<u32>,
    previous: BTreeMap<(Handle, AudioEvent), bool>,
}

impl TagEdges {
    /// Only pass an observer-filtered packet. New and re-observed entities seed
    /// their state without replaying edges that happened out of view.
    pub fn observe(
        &mut self,
        observer: u32,
        frame: &RenderFramePacket,
        config: &AudioConfig,
        mut has_tag: impl FnMut(Handle, u32) -> bool,
    ) -> Vec<TagEdge> {
        if self.observer != Some(observer) {
            self.previous.clear();
            self.observer = Some(observer);
        }
        if !config.has_tag_edges() {
            self.previous.clear();
            return Vec::new();
        }
        let mut next = BTreeMap::new();
        let mut edges = Vec::new();
        for entity in &frame.entities {
            for (event, tag) in config.tag_edges(entity.template_id) {
                let key = (entity.handle, event);
                let active = has_tag(entity.handle, tag);
                if active && self.previous.get(&key) == Some(&false) {
                    edges.push(TagEdge {
                        entity: entity.handle,
                        template: entity.template_id,
                        event,
                        position: Point {
                            x: entity.x,
                            y: entity.y,
                            z: entity.z,
                        },
                    });
                }
                next.insert(key, active);
            }
        }
        self.previous = next;
        edges
    }
}

/// Map edges through the same configured sound scheduler as other local audio.
pub fn audio_triggers(frame: u64, edges: &[TagEdge], config: &AudioConfig) -> Vec<AudioTrigger> {
    edges
        .iter()
        .enumerate()
        .filter_map(|(index, edge)| {
            let sequence = (u32::MAX / 2).saturating_add(index as u32);
            config.trigger_ui(
                edge.event,
                Some(edge.template),
                frame,
                sequence,
                edge.position,
            )
        })
        .collect()
}
