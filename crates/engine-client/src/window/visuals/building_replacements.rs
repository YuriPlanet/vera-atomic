// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pair consecutive observer snapshots without consulting hidden simulation state.
use crate::visuals::VisualConfig;
use engine_render_proto::{Entity, Handle, Layer, RenderFramePacket};
use std::collections::{BTreeMap, HashSet};

type CellKey = (u32, u32, i64, i64, u16, u8);

fn key(source: u32, entity: &Entity) -> CellKey {
    let layer = match entity.layer {
        Layer::Ground => 0,
        Layer::Air => 1,
        Layer::Subterranean => 2,
    };
    (
        source,
        entity.house,
        entity.x >> 32,
        entity.y >> 32,
        entity.surface_id,
        layer,
    )
}

#[derive(Clone, Default)]
pub(super) struct Observations {
    frame: Option<u64>,
    observer: Option<u32>,
    sources: Option<Vec<bool>>,
    previous_handles: HashSet<Handle>,
    current_handles: HashSet<Handle>,
    missing_sources: HashSet<Handle>,
    previous_sources: Vec<Entity>,
    current_sources: Vec<Entity>,
    starts: BTreeMap<CellKey, Handle>,
}

impl Observations {
    pub(super) fn bind(&mut self, config: Option<&VisualConfig>) {
        self.sources = config.map(|config| {
            let mut sources = vec![false; config.layers.len()];
            for source in config
                .layers
                .iter()
                .flatten()
                .filter_map(|layer| layer.state.replaces)
            {
                if let Some(entry) = sources.get_mut(source.0 as usize) {
                    *entry = true;
                }
            }
            if !sources.iter().any(|&source| source) {
                sources.clear();
            }
            sources
        });
    }

    pub(super) fn starts(&self, source: u32, entity: &Entity) -> bool {
        self.starts.get(&key(source, entity)) == Some(&entity.handle)
    }

    pub(super) fn observe(
        &mut self,
        config: Option<&VisualConfig>,
        frame: &RenderFramePacket,
    ) -> bool {
        self.starts.clear();
        let Some(config) = config else {
            *self = Self::default();
            return false;
        };
        if self.sources.is_none() {
            self.bind(Some(config));
        }
        let sources = self.sources.as_ref().expect("bound above");
        if sources.is_empty() {
            self.frame = None;
            self.observer = None;
            self.previous_handles.clear();
            self.previous_sources.clear();
            return false;
        }
        let valid_view = frame
            .fog
            .as_ref()
            .is_none_or(|fog| frame.observer == Some(fog.observer));
        let reset = !valid_view || (self.frame.is_some() && self.observer != frame.observer);
        let consecutive = valid_view
            && self.observer == frame.observer
            && self.frame.and_then(|previous| previous.checked_add(1)) == Some(frame.frame);
        self.current_handles.clear();
        self.current_sources.clear();
        self.missing_sources.clear();
        if consecutive {
            self.missing_sources
                .extend(self.previous_sources.iter().map(|entity| entity.handle));
        }
        if valid_view {
            for entity in &frame.entities {
                self.current_handles.insert(entity.handle);
                self.missing_sources.remove(&entity.handle);
                if sources
                    .get(entity.template_id as usize)
                    .copied()
                    .unwrap_or(false)
                {
                    self.current_sources.push(*entity);
                }
            }
        }
        if !self.missing_sources.is_empty() {
            let mut prior: BTreeMap<CellKey, Option<Handle>> = BTreeMap::new();
            for entity in &self.previous_sources {
                if !self.missing_sources.contains(&entity.handle) {
                    continue;
                }
                prior
                    .entry(key(entity.template_id, entity))
                    .and_modify(|value| *value = None)
                    .or_insert(Some(entity.handle));
            }
            let mut targets: BTreeMap<CellKey, Option<Handle>> = BTreeMap::new();
            for entity in &frame.entities {
                if self.previous_handles.contains(&entity.handle) || entity.blueprint_pending {
                    continue;
                }
                for layer in config.layers(entity.template_id) {
                    let Some(source) = layer.state.replaces else {
                        continue;
                    };
                    let key = key(source.0, entity);
                    if prior.get(&key).and_then(|value| *value).is_none() {
                        continue;
                    }
                    targets
                        .entry(key)
                        .and_modify(|value| {
                            if *value != Some(entity.handle) {
                                *value = None;
                            }
                        })
                        .or_insert(Some(entity.handle));
                }
            }
            self.starts.extend(
                targets
                    .into_iter()
                    .filter_map(|(key, value)| value.map(|handle| (key, handle))),
            );
        }
        self.frame = valid_view.then_some(frame.frame);
        self.observer = frame.observer;
        std::mem::swap(&mut self.previous_handles, &mut self.current_handles);
        std::mem::swap(&mut self.previous_sources, &mut self.current_sources);
        reset
    }
}
