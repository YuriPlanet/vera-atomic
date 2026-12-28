// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::window::sidebar::{LOCAL_HOUSE, WindowSidebar};
use crate::{
    session::SessionHost,
    ui_canvas::{
        Action, CanvasConfig, NodeId, NodeKind, RegionRole, Widget, assets::CanvasAssets,
        layout::CanvasLayout,
    },
};
use engine_render_proto::Handle;
use engine_sim::EntityId;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LocalAction {
    Setting(crate::window::settings::Setting),
    Diplomacy,
    EditKeys,
    Continue,
    TogglePause,
    ToggleFxMute,
    ToggleEvaMute,
    Slower,
    Faster,
    Inspector,
    Reload,
    Help,
    Exit,
    PreviousPanel,
    NextPanel,
}

impl LocalAction {
    pub fn parse(name: &str) -> Option<Self> {
        if let Some(value) = crate::window::settings::Setting::parse(name) {
            return Some(Self::Setting(value));
        }
        [
            ("Diplomacy", Self::Diplomacy),
            ("EditKeys", Self::EditKeys),
            ("Continue", Self::Continue),
            ("TogglePause", Self::TogglePause),
            ("ToggleFxMute", Self::ToggleFxMute),
            ("ToggleEvaMute", Self::ToggleEvaMute),
            ("Slower", Self::Slower),
            ("Faster", Self::Faster),
            ("Inspector", Self::Inspector),
            ("Reload", Self::Reload),
            ("Help", Self::Help),
            ("Exit", Self::Exit),
            ("PreviousPanel", Self::PreviousPanel),
            ("NextPanel", Self::NextPanel),
        ]
        .into_iter()
        .find_map(|(key, value)| key.eq_ignore_ascii_case(name).then_some(value))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Capture {
    pub node: NodeId,
    pub slot: Option<u16>,
    pub button: winit::event::MouseButton,
    pub caster: Option<ButtonIntent>,
    pub hit: Option<crate::sidebar::SidebarHit>,
    pub panel: Option<crate::sidebar::UiPanelId>,
    pub start: [f32; 2],
}

pub(crate) struct CanvasState {
    pub config: CanvasConfig,
    readouts: crate::ui_canvas::ReadoutPreferences,
    pub assets: CanvasAssets,
    pub layout: Option<Arc<CanvasLayout>>,
    presented: Option<PresentedCanvas>,
    pub open: BTreeSet<NodeId>,
    pub capture: Option<Capture>,
    pub disabled: BTreeSet<NodeId>,
    pub budget_exceeded: Option<NodeId>,
    pub(super) motion: super::motion::Motion,
    pub counts: BTreeMap<NodeId, engine_sim::DispatchSummary>,
    pub timers: BTreeMap<NodeId, (u64, u64)>,
    visible_nodes: BTreeSet<NodeId>,
    queries: Queries,
    session: Option<Arc<()>>,
    key: Option<(u64, [u32; 2], u32, u64)>,
    selection: BTreeSet<Handle>,
    generation: u64,
}

fn panel_available(name: &str, sidebar: Option<&WindowSidebar>) -> bool {
    sidebar.is_some_and(|sidebar| sidebar.panel_id(name).is_some())
}

struct PresentedCanvas {
    layout: Arc<CanvasLayout>,
    open: BTreeSet<NodeId>,
    disabled: BTreeSet<NodeId>,
    budget_exceeded: Option<NodeId>,
    degraded: bool,
}

impl CanvasState {
    pub fn prepared(
        config: CanvasConfig,
        assets: CanvasAssets,
        host: &SessionHost,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
        sidebar: Option<&WindowSidebar>,
    ) -> Result<Self, String> {
        let mut candidate = Self::new(config, assets)?;
        let side = host
            .houses()
            .get(LOCAL_HOUSE.0 as usize)
            .ok_or("missing observer house")?
            .side;
        candidate
            .resolve_for_side(host, selection, viewport, side, sidebar)
            .ok_or("canvas has no usable layout for observer side")?;
        Ok(candidate)
    }

    pub fn new(config: CanvasConfig, assets: CanvasAssets) -> Result<Self, String> {
        for node in &config.nodes {
            if let Widget::Button(button) = &node.widget
                && let Action::CommandAction(name) = &button.action
                && crate::window::controls::command_named(name).is_none()
                && LocalAction::parse(name).is_none()
            {
                return Err(format!("unknown canvas command {name} at {}", node.name));
            }
        }
        let open = config
            .nodes
            .iter()
            .filter_map(|node| match &node.widget {
                Widget::Overlay(overlay) if overlay.initially_open => Some(node.id),
                _ => None,
            })
            .collect();
        Ok(Self {
            config,
            assets,
            layout: None,
            presented: None,
            open,
            capture: None,
            disabled: BTreeSet::new(),
            budget_exceeded: None,
            counts: BTreeMap::new(),
            timers: BTreeMap::new(),
            motion: Default::default(),
            readouts: Default::default(),
            visible_nodes: BTreeSet::new(),
            queries: Queries::default(),
            session: None,
            key: None,
            selection: BTreeSet::new(),
            generation: 0,
        })
    }

    pub(in crate::window) fn take_credit_step(&mut self) -> Option<bool> {
        self.motion.step.take()
    }
    pub fn modal(&self) -> bool {
        self.layout.as_ref().is_some_and(|layout| {
            layout.nodes.iter().any(|placed| {
                visible_area(placed)
                    && self.open.contains(&placed.id)
                    && self.config.node(placed.id).is_some_and(
                        |node| matches!(&node.widget, Widget::Overlay(overlay) if overlay.modal),
                    )
            })
        })
    }

    pub fn escape_overlay(&self) -> Option<NodeId> {
        if let Some(id) = self.modal_node() {
            return self.config.node(id).and_then(|node| {
                matches!(&node.widget, Widget::Overlay(overlay) if overlay.close_on_escape)
                    .then_some(id)
            });
        }
        self.layout.as_ref()?.nodes.iter().rev().find_map(|placed| {
            (visible_area(placed) && self.open.contains(&placed.id)).then_some(placed.id).filter(|id| self.config.node(*id).is_some_and(|node| matches!(&node.widget, Widget::Overlay(overlay) if overlay.close_on_escape)))
        })
    }

    pub fn containing_overlay(&self, id: NodeId) -> Option<NodeId> {
        self.layout.as_ref()?.nodes.iter().rev().find_map(|placed| {
            (visible_area(placed)
                && self.open.contains(&placed.id)
                && self
                    .config
                    .node(placed.id)
                    .is_some_and(|node| matches!(&node.widget, Widget::Overlay(_)))
                && self.descendants(placed.id).contains(&id))
            .then_some(placed.id)
        })
    }

    pub(in crate::window) fn close_modals(&mut self) {
        let ids: Vec<_> = self
            .open
            .iter()
            .copied()
            .filter(|id| {
                self.config.node(*id).is_some_and(
                    |node| matches!(&node.widget,Widget::Overlay(overlay) if overlay.modal),
                )
            })
            .collect();
        for id in ids {
            if self.open.contains(&id) {
                self.toggle(id);
            }
        }
    }

    pub fn toggle(&mut self, id: NodeId) {
        if !self.open.remove(&id) {
            self.open.insert(id);
        } else {
            for child in self.descendants(id) {
                self.open.remove(&child);
            }
        }
        self.capture = None;
        self.generation = self.generation.wrapping_add(1);
    }

    pub(in crate::window) fn invalidate_layout(&mut self) {
        self.layout = None;
        self.key = None;
        self.invalidate_presented();
    }

    pub fn clear_capture(&mut self) {
        self.capture = None;
    }

    pub fn hit(&self, point: [f32; 2]) -> Option<NodeId> {
        let layout = self.layout.as_ref()?;
        self.hit_layout(layout, &self.open, point)
    }

    pub fn commit_presented(&mut self, degraded: bool) {
        self.presented = self.layout.as_ref().map(|layout| PresentedCanvas {
            layout: Arc::clone(layout),
            open: self.open.clone(),
            disabled: self.disabled.clone(),
            budget_exceeded: self.budget_exceeded,
            degraded,
        });
    }

    pub fn readouts(&self) -> crate::ui_canvas::ReadoutPreferences {
        self.readouts
    }
    pub fn set_readouts(&mut self, value: crate::ui_canvas::ReadoutPreferences) {
        if self.readouts != value {
            self.readouts = value;
            self.key = None;
            self.invalidate_presented();
        }
    }

    pub fn invalidate_presented(&mut self) {
        self.presented = None;
    }

    pub fn presented_layout(&self) -> Option<&CanvasLayout> {
        self.presented
            .as_ref()
            .map(|snapshot| snapshot.layout.as_ref())
    }

    pub fn presented_disabled(&self, id: NodeId) -> bool {
        self.presented
            .as_ref()
            .is_none_or(|snapshot| snapshot.disabled.contains(&id))
    }

    pub fn presented_budget_exceeded(&self) -> bool {
        self.presented
            .as_ref()
            .is_some_and(|snapshot| snapshot.budget_exceeded.is_some() || snapshot.degraded)
    }

    pub fn presented_hit(&self, point: [f32; 2]) -> Option<NodeId> {
        let snapshot = self.presented.as_ref()?;
        self.hit_layout(&snapshot.layout, &snapshot.open, point)
    }

    pub fn presented_modal(&self) -> bool {
        self.presented.as_ref().is_some_and(|snapshot| {
            self.modal_node_for(&snapshot.layout, &snapshot.open)
                .is_some()
        })
    }

    /// Recheck only the requested node and its authored ancestors against the current world.
    #[cfg(test)]
    pub fn eligible_now(
        &self,
        host: &SessionHost,
        selection: &BTreeSet<Handle>,
        target: NodeId,
        sidebar: Option<&WindowSidebar>,
    ) -> bool {
        self.eligible_now_with_frame(
            host,
            &host.snapshot_for(LOCAL_HOUSE, None),
            selection,
            target,
            sidebar,
        )
    }

    pub fn eligible_now_with_frame(
        &self,
        host: &SessionHost,
        frame: &engine_render_proto::RenderFramePacket,
        selection: &BTreeSet<Handle>,
        target: NodeId,
        sidebar: Option<&WindowSidebar>,
    ) -> bool {
        let Some(side) = host
            .houses()
            .get(LOCAL_HOUSE.0 as usize)
            .map(|house| house.side)
        else {
            return false;
        };
        let Some(layout) = self.config.layout_for_side(side) else {
            return false;
        };
        let mut pending: Vec<(NodeId, Vec<NodeId>)> =
            layout.roots.iter().map(|&id| (id, Vec::new())).collect();
        let mut path = None;
        while let Some((id, mut parents)) = pending.pop() {
            parents.push(id);
            if id == target {
                path = Some(parents);
                break;
            }
            let Some(node) = self.config.node(id) else {
                continue;
            };
            pending.extend(node.children.iter().map(|&child| (child, parents.clone())));
        }
        let Some(path) = path else { return false };
        let mut budget = 16_384usize;
        for id in path {
            let Some(node) = self.config.node(id) else {
                return false;
            };
            if !self.readouts.allows(&node.widget)
                || matches!(&node.widget, Widget::Overlay(_)) && !self.open.contains(&id)
            {
                return false;
            }
            if node.visible_when.as_ref().is_some_and(|entry| {
                entry.id.is_some_and(|condition| {
                    !host
                        .sim()
                        .observe_house_condition(LOCAL_HOUSE, condition, &mut budget)
                        .unwrap_or(false)
                })
            }) {
                return false;
            }
        }
        let Some(node) = self.config.node(target) else {
            return false;
        };
        if let Widget::Button(button) = &node.widget {
            if sidebar.is_some_and(|sidebar| {
                sidebar.panel_info().iter().any(|panel| {
                    panel.require_items
                        && super::frame::panel_action_active(&button.action, panel)
                        && !sidebar.panel_selectable_now(panel, host, frame, selection)
                })
            }) {
                return false;
            }
            match &button.action {
                Action::RequestAbility(ability) => {
                    let Some(ability) = ability.id else {
                        return false;
                    };
                    return ability_button(host, selection, ability, &mut budget)
                        .intent
                        .is_some();
                }
                Action::Unavailable => return false,
                Action::CommandAction(name)
                    if self.config.display.borderless
                        && name.eq_ignore_ascii_case("WindowSize") =>
                {
                    return false;
                }
                Action::SwitchPanel(panel) => return panel_available(panel, sidebar),
                Action::ScrollSlotGrid { grid, delta } => {
                    return sidebar
                        .is_some_and(|sidebar| sidebar.canvas_grid_can_scroll(*grid, *delta));
                }
                _ => {}
            }
        }
        true
    }

    fn hit_layout(
        &self,
        layout: &CanvasLayout,
        open: &BTreeSet<NodeId>,
        point: [f32; 2],
    ) -> Option<NodeId> {
        let modal = self.modal_node_for(layout, open);
        let allowed = modal.map(|root| self.descendants(root));
        layout
            .hit(point, |id| {
                if allowed.as_ref().is_some_and(|set| !set.contains(&id)) {
                    return false;
                }
                self.config.node(id).is_some_and(|node| {
                    if matches!(&node.widget, Widget::SlotGrid(grid) if grid.rail.is_some()) {
                        return layout.hit_slot(id, point).is_some();
                    }
                    matches!(node.kind, NodeKind::Region(RegionRole::Generic))
                        || matches!(
                            &node.widget,
                            Widget::Button(_)
                                | Widget::Slider(_)
                                | Widget::SlotGrid(_)
                                | Widget::Minimap(_)
                                | Widget::Overlay(_)
                                | Widget::PanelTabs(_)
                        )
                })
            })
            .or(modal)
    }

    fn modal_node(&self) -> Option<NodeId> {
        self.modal_node_for(self.layout.as_ref()?, &self.open)
    }

    fn modal_node_for(&self, layout: &CanvasLayout, open: &BTreeSet<NodeId>) -> Option<NodeId> {
        layout.nodes.iter().rev().find_map(|placed| {
            (visible_area(placed)
                && open.contains(&placed.id)
                && self.config.node(placed.id).is_some_and(
                    |node| matches!(&node.widget, Widget::Overlay(overlay) if overlay.modal),
                ))
            .then_some(placed.id)
        })
    }

    fn descendants(&self, root: NodeId) -> BTreeSet<NodeId> {
        let mut result = BTreeSet::new();
        let mut pending = vec![root];
        while let Some(id) = pending.pop() {
            if result.insert(id)
                && let Some(node) = self.config.node(id)
            {
                pending.extend(node.children.iter().copied());
            }
        }
        result
    }

    pub fn default_overlay(&self) -> Option<NodeId> {
        let side = self.key?.2;
        let mut pending = self
            .config
            .layout_for_side(side)?
            .roots
            .iter()
            .rev()
            .copied()
            .collect::<Vec<_>>();
        while let Some(id) = pending.pop() {
            let node = self.config.node(id)?;
            if matches!(&node.widget, Widget::Overlay(overlay) if overlay.close_on_escape) {
                return Some(id);
            }
            pending.extend(node.children.iter().rev().copied());
        }
        None
    }

    #[cfg(test)]
    pub fn resolve(
        &mut self,
        host: &SessionHost,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
    ) -> Option<&CanvasLayout> {
        let side = host.houses().get(LOCAL_HOUSE.0 as usize)?.side;
        self.resolve_for_side(host, selection, viewport, side, None)
    }

    #[cfg(test)]
    pub(super) fn query_counts(&self) -> (usize, usize) {
        self.queries.counts()
    }
    #[cfg(test)]
    pub(super) fn evaluations(&self) -> (usize, usize) {
        self.queries.evaluations
    }

    pub fn resolve_for_side(
        &mut self,
        host: &SessionHost,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
        side: u32,
        sidebar: Option<&WindowSidebar>,
    ) -> Option<&CanvasLayout> {
        let key = (host.sim().frame(), viewport, side, self.generation);
        if self
            .session
            .as_ref()
            .is_none_or(|session| !Arc::ptr_eq(session, &host.presentation_identity))
            || self.key.is_some_and(|(_, _, who, _)| who != side)
        {
            self.session = Some(host.presentation_identity.clone());
            self.motion = Default::default();
            self.capture = None;
            self.presented = None;
            self.key = None;
        }
        if self.key != Some(key) || self.selection != *selection {
            if self
                .key
                .is_none_or(|(_, _, _, generation)| generation != self.generation)
                || self.selection != *selection
            {
                self.queries = Queries::default();
            }
            self.queries.begin();
            let mut budget = engine_sim::MAX_UI_BUTTON_CONDITION_WORK;
            let mut visible = BTreeSet::new();
            let mut disabled = BTreeSet::new();
            let mut timers = BTreeMap::new();
            let mut counts = BTreeMap::new();
            let Some(active) = self.config.layout_for_side(side) else {
                self.layout = None;
                self.presented = None;
                self.capture = None;
                self.disabled.clear();
                self.counts.clear();
                self.timers.clear();
                self.visible_nodes.clear();
                self.key = Some(key);
                return None;
            };
            let mut pending = active.roots.iter().rev().copied().collect::<Vec<_>>();
            while let Some(id) = pending.pop() {
                if visible.contains(&id) {
                    continue;
                }
                let Some(node) = self.config.node(id) else {
                    continue;
                };
                let shown =
                    !matches!(&node.widget, Widget::Overlay(_)) || self.open.contains(&node.id);
                if !shown || !self.readouts.allows(&node.widget) {
                    continue;
                }
                let condition = node.visible_when.as_ref().is_none_or(|entry| {
                    entry.id.is_none_or(|id| {
                        self.queries
                            .condition(host, id, &mut budget)
                            .unwrap_or(false)
                    })
                });
                if !condition {
                    continue;
                }
                let ability = match &node.widget {
                    Widget::Button(button) => match &button.action {
                        Action::RequestAbility(reference) => Some(
                            reference
                                .id
                                .map(|id| self.queries.project(host, selection, id, &mut budget))
                                .unwrap_or_default(),
                        ),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(status) = node.timer_status.as_ref().and_then(|entry| entry.id) {
                    let caster = match &ability {
                        Some(view) => view.focus,
                        None => owned_selection(host, selection).next(),
                    };
                    if let Some(value) = caster
                        .filter(|&entity| {
                            host.sim()
                                .status_visible_to(Some(LOCAL_HOUSE), entity, status)
                        })
                        .and_then(|entity| host.sim().observe_status_remaining(entity, status))
                    {
                        timers.insert(id, value);
                    }
                }
                visible.insert(node.id);
                if let Widget::Minimap(map) = &node.widget
                    && map.disabled_when.as_ref().is_some_and(|entry| {
                        entry.id.is_some_and(|id| {
                            self.queries
                                .condition(host, id, &mut budget)
                                .unwrap_or(true)
                        })
                    })
                {
                    disabled.insert(node.id);
                }
                if let Widget::Button(button) = &node.widget {
                    let unavailable = match &button.action {
                        Action::RequestAbility(_) => ability.is_none_or(|view| {
                            if let Some(summary) = view.counts
                                && button.dispatch_count.is_some()
                            {
                                counts.insert(id, summary);
                            }
                            !view.enabled
                        }),
                        Action::Unavailable => true,
                        Action::CommandAction(name)
                            if self.config.display.borderless
                                && name.eq_ignore_ascii_case("WindowSize") =>
                        {
                            true
                        }
                        Action::SwitchPanel(panel) => !panel_available(panel, sidebar),
                        Action::ScrollSlotGrid { grid, delta } => sidebar
                            .is_none_or(|sidebar| !sidebar.canvas_grid_can_scroll(*grid, *delta)),
                        _ => false,
                    };
                    if unavailable {
                        disabled.insert(node.id);
                    }
                }
                pending.extend(node.children.iter().rev().copied());
            }
            if self.layout.is_none()
                || self
                    .key
                    .is_none_or(|(_, size, who, _)| size != viewport || who != side)
                || visible != self.visible_nodes
            {
                self.layout = CanvasLayout::resolve_filtered(&self.config, viewport, side, |id| {
                    visible.contains(&id)
                })
                .map(Arc::new);
                self.visible_nodes = visible;
            }
            self.disabled = disabled;
            self.timers = timers;
            self.counts = counts;
            self.key = Some(key);
            self.selection.clone_from(selection);
        }
        self.layout.as_deref()
    }
}

mod queries;
use queries::Queries;

fn visible_area(placed: &crate::ui_canvas::layout::PlacedNode) -> bool {
    let area = crate::ui_canvas::layout::intersect(placed.rect, placed.clip);
    area[0] < area[2] && area[1] < area[3]
}

fn owned_selection<'a>(
    host: &'a SessionHost,
    selection: &'a BTreeSet<Handle>,
) -> impl Iterator<Item = EntityId> + 'a {
    selection
        .iter()
        .filter_map(|h| EntityId::from_wire(h.0))
        .filter(|&id| {
            host.sim().owner(id) == Some(LOCAL_HOUSE) && host.sim().position(id).is_some()
        })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ButtonIntent {
    Single(engine_sim::AbilityCaster),
    Group(Vec<EntityId>),
}

#[derive(Default)]
pub(super) struct AbilityButton {
    pub(super) intent: Option<ButtonIntent>,
    counts: Option<engine_sim::DispatchSummary>,
    pub(super) focus: Option<EntityId>,
}

/// Project the same native command for draw, press and release. Only the
/// press retains the identities, never the balances or authority.
pub(super) fn ability_button(
    host: &SessionHost,
    selection: &BTreeSet<Handle>,
    ability: engine_schema::AbilityId,
    budget: &mut usize,
) -> AbilityButton {
    use engine_sim::AbilityCaster;
    let Some(def) = host.rules().abilities.get(ability.0 as usize) else {
        return AbilityButton::default();
    };
    let sim = host.sim();
    let single = |who, budget: &mut usize| {
        sim.observe_ability_admission(LOCAL_HOUSE, who, ability, budget)
            .ok()?
            .then_some(ButtonIntent::Single(who))
    };
    if def.activation.subject == engine_schema::AbilitySubject::House {
        return AbilityButton {
            intent: single(AbilityCaster::House(LOCAL_HOUSE), budget),
            focus: None,
            counts: None,
        };
    }
    let mut focus = None;
    let mut entities = Vec::new();
    for entity in owned_selection(host, selection) {
        if *budget == 0 {
            return AbilityButton::default();
        }
        *budget -= 1;
        if !sim.template(entity).is_some_and(|t| {
            host.rules().templates()[t.0 as usize]
                .abilities
                .contains(&ability)
        }) {
            continue;
        }
        focus.get_or_insert(entity);
        if def.activation.dispatch.is_some() {
            entities.push(entity);
        } else if let Some(intent) = single(entity.into(), budget) {
            return AbilityButton {
                intent: Some(intent),
                focus: Some(entity),
                counts: None,
            };
        }
    }
    if entities.is_empty() {
        return AbilityButton {
            focus,
            ..Default::default()
        };
    }
    let Ok(counts) = sim.observe_dispatch(LOCAL_HOUSE, &entities, ability, None, budget) else {
        return AbilityButton::default();
    };
    AbilityButton {
        intent: (counts.estimated.unwrap_or(counts.ready) > 0)
            .then_some(ButtonIntent::Group(entities)),
        counts: Some(counts),
        focus,
    }
}

impl crate::ui_canvas::Button {
    pub(super) fn badge(&self, counts: engine_sim::DispatchSummary) -> Option<usize> {
        match self.dispatch_count? {
            crate::ui_canvas::DispatchCount::Ready => Some(counts.ready),
            crate::ui_canvas::DispatchCount::Estimated => counts.estimated,
        }
    }
}
