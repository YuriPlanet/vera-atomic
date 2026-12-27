// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Panel availability shares the displayed observation, with a bounded live recheck.
use super::*;
use crate::sidebar::{PanelInfo, UiPanelId};
use std::sync::Arc;

pub(super) struct PresentedPanels {
    pub(super) selection: Arc<BTreeSet<Handle>>,
    pub(super) selectable: BTreeMap<UiPanelId, bool>,
}

impl WindowSidebar {
    pub(crate) fn panel_progress(&self, panel: UiPanelId) -> Option<f32> {
        let obs = self
            .canvas_snapshot
            .as_ref()?
            .observations
            .get(&panel)?
            .as_ref()?;
        self.sidebar.panel_progress(panel, &obs.packet)
    }
    pub(crate) fn panel_ready(&self, panel: UiPanelId) -> bool {
        self.sidebar.panel_ready(panel)
    }
    pub(crate) fn panel_selectable(
        &self,
        panel: &PanelInfo,
        frame: u64,
        selection: &BTreeSet<Handle>,
    ) -> bool {
        if !panel.require_items {
            return true;
        }
        self.canvas_snapshot
            .as_ref()
            .filter(|snapshot| {
                snapshot.frame == frame
                    && snapshot.selection == *selection
                    && snapshot.preview == self.preview
            })
            .and_then(|snapshot| snapshot.observations.get(&panel.id))
            .and_then(Option::as_ref)
            .is_some_and(|observation| {
                self.sidebar.panel_has_visible_entries(
                    panel.id,
                    &observation.packet,
                    observation.focus.map(|id| Handle(id.to_wire())),
                )
            })
    }

    /// Recheck a gated target when the last presented packet is from an older tick.
    pub(crate) fn panel_selectable_now(
        &self,
        panel: &PanelInfo,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
    ) -> bool {
        if !panel.require_items {
            return true;
        }
        if self.canvas_snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.frame == host.sim().frame()
                && snapshot.selection == *selection
                && snapshot.preview == self.preview
        }) {
            return self.panel_selectable(panel, host.sim().frame(), selection);
        }
        if !self.sidebar.panel_has_buttons(panel.id) || frame.frame != host.sim().frame() {
            return false;
        }
        let ready = self.ready_blueprints(host, frame);
        self.panel_selectable_fresh(panel, host, frame, selection, &ready)
    }

    fn panel_selectable_fresh(
        &self,
        panel: &PanelInfo,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
        ready: &[(AbilityId, Handle, Option<AbilityId>)],
    ) -> bool {
        if !panel.require_items {
            return true;
        }
        if !self.sidebar.panel_has_buttons(panel.id) || frame.frame != host.sim().frame() {
            return false;
        }
        let Ok(Some(observation)) = self.observe_canvas_panel(panel.id, host, frame, selection)
        else {
            return false;
        };
        self.sidebar.panel_has_visible_entries_with_ready(
            panel.id,
            &observation.packet,
            observation.focus.map(|id| Handle(id.to_wire())),
            ready,
        )
    }

    pub(crate) fn panel_selectables_now(
        &self,
        panels: &[PanelInfo],
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
    ) -> BTreeMap<UiPanelId, bool> {
        let current = self.canvas_snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.frame == host.sim().frame()
                && snapshot.selection == *selection
                && snapshot.preview == self.preview
        });
        let ready = (!current && frame.frame == host.sim().frame())
            .then(|| self.ready_blueprints(host, frame));
        panels
            .iter()
            .map(|panel| {
                let available = if current {
                    self.panel_selectable(panel, frame.frame, selection)
                } else if let Some(ready) = &ready {
                    self.panel_selectable_fresh(panel, host, frame, selection, ready)
                } else {
                    !panel.require_items
                };
                (panel.id, available)
            })
            .collect()
    }

    pub(crate) fn panel_presented_selectable(
        &self,
        panel: &PanelInfo,
        selection: &BTreeSet<Handle>,
    ) -> bool {
        if !panel.require_items {
            return true;
        }
        self.presented_panels
            .as_ref()
            .filter(|presented| presented.selection.as_ref() == selection)
            .and_then(|presented| presented.selectable.get(&panel.id))
            .copied()
            .unwrap_or(false)
    }
}
