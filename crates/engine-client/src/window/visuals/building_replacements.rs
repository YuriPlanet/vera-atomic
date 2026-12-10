// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Authoritative, observer-filtered transform cues for one-shot building layers.
use crate::visuals::VisualConfig;
use engine_render_proto::{Entity, Handle, RenderFramePacket};
use std::collections::BTreeSet;

#[derive(Clone, Default)]
pub(super) struct Observations {
    frame: Option<u64>,
    observer: Option<u32>,
    starts: BTreeSet<(u32, Handle, u32)>,
}

impl Observations {
    pub(super) fn starts(&self, source: u32, entity: &Entity) -> bool {
        self.starts
            .contains(&(source, entity.handle, entity.template_id))
    }

    pub(super) fn observe(
        &mut self,
        config: Option<&VisualConfig>,
        frame: &RenderFramePacket,
    ) -> bool {
        self.starts.clear();
        if config.is_none() {
            *self = Self::default();
            return false;
        }
        let valid = frame
            .fog
            .as_ref()
            .is_none_or(|fog| frame.observer == Some(fog.observer));
        let reset = !valid
            || self
                .frame
                .is_some_and(|previous| self.observer != frame.observer || frame.frame < previous);
        self.frame = valid.then_some(frame.frame);
        self.observer = frame.observer;
        reset
    }

    pub(super) fn record(&mut self, source: u32, target: Handle, template: u32) {
        self.starts.insert((source, target, template));
    }
}
