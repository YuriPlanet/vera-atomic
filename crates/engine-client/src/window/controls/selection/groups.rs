// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Click, drag and type-key use the same visible actor set. A keyboard
//! extension keeps the union of all source classes, including offscreen picks.
use super::*;
use crate::window::controls::Trigger;
use crate::{
    sidebar::{SelectionPredicate, SelectionPreferences, SelectionRules, ToolName},
    window::sidebar::LOCAL_HOUSE,
};
use engine_schema::{ConditionId, TemplateId};
use engine_sim::{EntityId, Sim};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(in crate::window) struct TypeKey(Option<(Trigger, Option<Instant>)>);

impl TypeKey {
    pub(in crate::window) fn press(&mut self, key: Trigger, now: Instant) {
        self.0 = Some((key, Some(now)));
    }
    pub(in crate::window) fn release(&mut self, key: Trigger, now: Instant) -> bool {
        if self.0.is_none_or(|(code, _)| code != key) {
            return false;
        }
        self.0
            .take()
            .and_then(|(_, at)| at)
            .is_some_and(|at| now.saturating_duration_since(at) <= Duration::from_millis(500))
    }
    pub(in crate::window::controls) fn begin_pick(&mut self) -> bool {
        if let Some((_, at)) = &mut self.0 {
            *at = None;
            return true;
        }
        false
    }
    pub(in crate::window::controls) fn active(&self) -> bool {
        self.0.is_some()
    }
}

type Class = (TemplateId, Option<ConditionId>);

pub(in crate::window) struct Selection<'a> {
    pub sim: &'a Sim,
    pub rules: Option<&'a SelectionRules>,
    pub prefs: SelectionPreferences,
}

impl Selection<'_> {
    fn template(&self, id: EntityId) -> Option<TemplateId> {
        if self.sim.owner(id) != Some(LOCAL_HOUSE) || self.sim.position(id).is_none() {
            return None;
        }
        self.sim.template(id)
    }

    fn class(&self, entity: &Entity) -> Option<Class> {
        let id = EntityId::from_wire(entity.handle.0)?;
        let template = self.template(id)?;
        if !entity.identity.controlled_by(LOCAL_HOUSE.0)
            || template.0 != entity.template_id
            || entity.blueprint_pending
        {
            return None;
        }
        let Some(rules) = self.rules else {
            return Some((template, None));
        };
        let key = rules.group(template);
        if !self.prefs.ignore_modes {
            let mut budget = crate::window::sidebar::MAX_TACTICAL_CONDITION_WORK;
            for &condition in rules.modes(template) {
                if self
                    .sim
                    .observe_entity_condition(LOCAL_HOUSE, id, condition, &mut budget)
                    .ok()?
                {
                    return Some((key, Some(condition)));
                }
            }
        }
        Some((key, None))
    }

    /// Input-only observation. The optional binding category never publishes the
    /// linked entity or any of its private state to the HUD.
    pub(in crate::window) fn matching(
        &self,
        frame: &engine_render_proto::RenderFramePacket,
        hidden: &BTreeSet<Handle>,
        predicate: SelectionPredicate,
        in_view: impl Fn(&Entity) -> bool,
    ) -> Option<BTreeSet<Handle>> {
        if frame.observer != Some(LOCAL_HOUSE.0) {
            return None;
        }
        let mut selected = BTreeSet::new();
        let mut budget = crate::window::sidebar::MAX_TACTICAL_CONDITION_WORK;
        for entity in &frame.entities {
            if !entity.identity.controlled_by(LOCAL_HOUSE.0)
                || entity.blueprint_pending
                || hidden.contains(&entity.handle)
                || !in_view(entity)
            {
                continue;
            }
            let Some(id) = EntityId::from_wire(entity.handle.0) else {
                continue;
            };
            if self.template(id).is_none_or(|t| t.0 != entity.template_id) {
                continue;
            }
            let accepted = match predicate {
                SelectionPredicate::Temporary => matches!(
                    self.sim.owner_binding(id),
                    Some(engine_sim::OwnerBinding::Temporary { .. })
                ),
                SelectionPredicate::Permanent => {
                    self.sim.owner_binding(id) == Some(engine_sim::OwnerBinding::Permanent)
                }
                SelectionPredicate::Condition(c) => self
                    .sim
                    .observe_entity_condition(LOCAL_HOUSE, id, c, &mut budget)
                    .ok()?,
            };
            if accepted {
                selected.insert(entity.handle);
            }
        }
        Some(selected)
    }

    pub(in crate::window) fn expand(
        &self,
        entities: &[Entity],
        hidden: &BTreeSet<Handle>,
        seeds: &BTreeSet<Handle>,
        allow_map: bool,
        in_view: impl Fn(&Entity) -> bool,
    ) -> BTreeSet<Handle> {
        if seeds.is_empty() {
            return BTreeSet::new();
        }
        let classes: BTreeSet<_> = entities
            .iter()
            .filter(|e| seeds.contains(&e.handle) && !hidden.contains(&e.handle))
            .filter_map(|e| self.class(e))
            .collect();
        if classes.is_empty() {
            return BTreeSet::new();
        }
        let mut screen = BTreeSet::new();
        let mut extra = BTreeSet::new();
        let mut extended = false;
        for entity in entities {
            let handle = entity.handle;
            if hidden.contains(&handle) || !self.class(entity).is_some_and(|c| classes.contains(&c))
            {
                continue;
            }
            if seeds.contains(&handle) || in_view(entity) {
                extended |= !seeds.contains(&handle);
                screen.insert(handle);
            } else if allow_map {
                extra.insert(handle);
            }
        }
        if allow_map && !extended {
            screen.append(&mut extra);
        }
        screen
    }

    pub(in crate::window) fn filter_box(&self, found: &mut BTreeSet<Handle>) {
        let mut regular = false;
        found.retain(|h| {
            let Some(id) = EntityId::from_wire(h.0).and_then(|id| self.template(id)) else {
                return false;
            };
            regular |= self.rules.is_none_or(|r| !r.low_box(id));
            true
        });
        if let Some(rules) = self.rules
            && !self.prefs.ignore_box_priority
            && regular
        {
            found.retain(|h| {
                EntityId::from_wire(h.0)
                    .and_then(|id| self.template(id))
                    .is_some_and(|id| !rules.low_box(id))
            });
        }
    }

    pub(in crate::window) fn filter_deploy(&self, ids: &mut Vec<EntityId>) {
        let Some(rules) = self.rules else { return };
        let mut mobile = false;
        let mixed = ids.len() > 1;
        ids.retain(|id| {
            let Some(t) = self.template(*id) else {
                return false;
            };
            if mixed && rules.low_deploy(t) {
                return false;
            }
            mobile |= rules.deployed(t) == Some(false);
            true
        });
        if mobile {
            ids.retain(|id| {
                self.template(*id)
                    .is_some_and(|t| rules.deployed(t) != Some(true))
            });
        }
    }
}

impl crate::window::App {
    pub(in crate::window::controls) fn selection_view(&self) -> Selection<'_> {
        Selection {
            sim: self.session.host.sim(),
            rules: self.sidebar.as_ref().map(|s| s.model().selection_rules()),
            prefs: self.selection_preferences,
        }
    }

    pub(in crate::window::controls) fn expand_types(
        &self,
        camera: &Camera,
        seeds: &BTreeSet<Handle>,
        allow_map: bool,
    ) -> BTreeSet<Handle> {
        let Some(layout) = self.hud_layout() else {
            return BTreeSet::new();
        };
        self.selection_view().expand(
            &self.display_frame.entities,
            self.visuals.hidden_entities(),
            seeds,
            allow_map,
            |e| contains(layout.tactical, camera.screen(project_entity(e))),
        )
    }

    pub(in crate::window::controls) fn select_in_view(&mut self, name: ToolName) {
        if self.frame.observer != Some(LOCAL_HOUSE.0) {
            return;
        }
        let (Some(camera), Some(layout)) = (self.display_camera, self.hud_layout()) else {
            return;
        };
        let view = self.selection_view();
        let Some(selector) = view.rules.and_then(|r| r.selector(name)) else {
            return;
        };
        let Some(found) = view.matching(
            &self.display_frame,
            self.visuals.hidden_entities(),
            selector.predicate,
            |e| contains(layout.tactical, camera.screen(project_entity(e))),
        ) else {
            return;
        };
        if let Some(messages) = &selector.messages
            && let Some(style) = self.visuals.config().and_then(|c| c.tactical.as_ref())
        {
            let message = messages[usize::from(found.is_empty())].clone();
            self.controls.tactical.push(style, Instant::now(), message);
        }
        if !found.is_empty() && found != self.selected {
            self.selected = found;
            self.queue_selection_voice();
        }
    }

    pub(in crate::window::controls) fn key_select_type(&mut self) {
        let Some(camera) = self.display_camera else {
            return;
        };
        let selected = self.expand_types(&camera, &self.selected, true);
        if !selected.is_empty() && selected != self.selected {
            self.selected = selected;
            self.queue_selection_voice();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn type_hold_and_drag_never_repeat_on_release() {
        let mut state = TypeKey::default();
        let now = Instant::now();
        state.press(Trigger::Code(winit::keyboard::KeyCode::KeyT), now);
        assert!(!state.release(Trigger::Code(winit::keyboard::KeyCode::KeyV), now));
        assert!(state.release(
            Trigger::Code(winit::keyboard::KeyCode::KeyT),
            now + Duration::from_millis(500)
        ));
        state.press(Trigger::Code(winit::keyboard::KeyCode::KeyT), now);
        assert!(!state.release(
            Trigger::Code(winit::keyboard::KeyCode::KeyT),
            now + Duration::from_millis(501)
        ));
        state.press(Trigger::Code(winit::keyboard::KeyCode::KeyT), now);
        assert!(state.begin_pick());
        assert!(!state.release(Trigger::Code(winit::keyboard::KeyCode::KeyT), now));
        assert!(!state.active());
    }
}
