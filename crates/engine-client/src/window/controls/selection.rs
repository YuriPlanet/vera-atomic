// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Tactical viewport clipping shared by the selection preview and commit.
use crate::{Camera, project_entity, ui_canvas::layout::contains};
use engine_render_proto::{Entity, Handle};
use std::collections::BTreeSet;

pub(crate) fn is_drag(start: [f32; 2], end: [f32; 2]) -> bool {
    (start[0] - end[0]).hypot(start[1] - end[1]) >= 5.0
}

pub(crate) fn clipped_drag(
    viewport: [f32; 4],
    start: [f32; 2],
    end: [f32; 2],
) -> Option<([f32; 2], [f32; 2])> {
    if viewport[0] >= viewport[2] || viewport[1] >= viewport[3] {
        return None;
    }
    let clamp = |point: [f32; 2]| {
        [
            point[0].clamp(viewport[0], viewport[2]),
            point[1].clamp(viewport[1], viewport[3]),
        ]
    };
    Some((clamp(start), clamp(end)))
}

pub(super) fn select_drag(
    camera: &Camera,
    entities: &[Entity],
    sprites: &crate::sprite::SpriteScene,
    hidden: &BTreeSet<Handle>,
    viewport: [f32; 4],
    start: [f32; 2],
    end: [f32; 2],
) -> BTreeSet<Handle> {
    let Some((start, end)) = clipped_drag(viewport, start, end) else {
        return BTreeSet::new();
    };
    let selectable = (!sprites.instances.is_empty())
        .then(|| crate::window::visuals::selectable_sprites(sprites));
    entities
        .iter()
        .filter_map(|entity| {
            let point = camera.screen(project_entity(entity));
            (!hidden.contains(&entity.handle)
                && selectable
                    .as_ref()
                    .is_none_or(|allowed| allowed.contains(&entity.handle))
                && contains(viewport, point)
                && point[0] >= start[0].min(end[0])
                && point[0] <= start[0].max(end[0])
                && point[1] >= start[1].min(end[1])
                && point[1] <= start[1].max(end[1]))
            .then_some(entity.handle)
        })
        .collect()
}

pub(in crate::window) mod groups;

impl crate::window::App {
    pub(super) fn finish_pick(
        &mut self,
        camera: Camera,
        drag: Option<[f32; 2]>,
        by_type: bool,
        chord: Option<super::Chord>,
    ) {
        use super::{LOCAL_HOUSE, ordinary_click, select_visible_excluding};
        let Some(layout) = self.hud_layout() else {
            return;
        };
        let mut found = drag.map(|start| {
            select_drag(
                &camera,
                &self.display_frame.entities,
                &self.display_sprites,
                self.visuals.hidden_entities(),
                layout.tactical,
                start,
                self.cursor,
            )
        });
        // A box containing an observed actor is a selection gesture even if
        // ownership/priority filtering below discards every candidate.
        if found.as_ref().is_some_and(BTreeSet::is_empty) {
            if self.shift
                || !contains(layout.tactical, self.cursor)
                || self.canvas.presented_hit(self.cursor).is_some()
            {
                return;
            }
            found = None;
        }
        let click = found.is_none();
        if click && !by_type {
            // The active target can change while the button is down (e.g. A).
            if let Some(mode) = self.target_mode {
                if self.issue_target(&camera, mode, self.shift) {
                    self.target_mode = None;
                }
                return;
            }
            match chord {
                Some(super::Chord::Order(mode)) => {
                    self.issue_target(&camera, mode, false);
                    return;
                }
                Some(super::Chord::ForceMove) => {
                    self.issue_move(&camera);
                    return;
                }
                None => {}
            }
            let picked = self.pick_entity(&camera);
            let route = ordinary_click(self.shift, picked.is_some(), self.patrol.is_some());
            if self.apply_ordinary_order(&camera, route, picked) {
                return;
            }
        }
        let mut found = found.unwrap_or_else(|| {
            select_visible_excluding(
                &camera,
                &self.terrain_index,
                &self.display_frame.entities,
                &self.display_sprites,
                self.visuals.hidden_entities(),
                self.cursor,
                self.cursor,
            )
        });
        if click && found.is_empty() {
            return;
        }
        if !click {
            self.selection_view().filter_box(&mut found);
        }
        if by_type {
            found = self.expand_types(&camera, &found, false);
            if !click {
                self.selection_view().filter_box(&mut found);
            }
        }
        if click
            && !by_type
            && self.audio.is_some()
            && let Some(actor) = self.frame.entities.iter().find(|entity| {
                found.contains(&entity.handle)
                    && entity.identity.known_house() == Some(LOCAL_HOUSE.0)
                    && !entity.identity.controlled_by(LOCAL_HOUSE.0)
            })
        {
            self.audio_feedback.selected(Some(actor.handle));
        }
        // Foreign inspections are presentation-only. Never put the handle
        // in the command selection, type expansion, groups or voice routing.
        self.controls.tactical.examined = self
            .visuals
            .config()
            .and_then(|c| c.tactical.as_ref())
            .filter(|s| s.inspect_ranges && click && !by_type && !self.shift)
            .and_then(|style| {
                self.frame.entities.iter().find(|e| {
                    found.contains(&e.handle)
                        && !e.identity.controlled_by(LOCAL_HOUSE.0)
                        && e.identity.identified()
                        && super::tactical::disclosed(&self.frame, e)
                        && style.rings.contains_key(&e.template_id)
                })
            })
            .map(Entity::observed_key);
        let previous_selection = self.selected.clone();
        self.controls.navigation = Default::default();
        if !self.shift {
            self.selected.clear();
        }
        let local: BTreeSet<_> = self
            .frame
            .entities
            .iter()
            .filter(|entity| entity.identity.controlled_by(LOCAL_HOUSE.0))
            .map(|entity| entity.handle)
            .collect();
        for handle in found.into_iter().filter(|handle| local.contains(handle)) {
            if self.shift && click && !by_type && self.selected.remove(&handle) {
                continue;
            }
            self.selected.insert(handle);
        }
        if !self.selected.is_empty() {
            if self.selected != previous_selection {
                self.queue_selection_voice();
            } else {
                self.controls.tactical.confirm(self.frame.frame);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::Layer;

    fn entity(handle: u64, x: i64, y: i64) -> Entity {
        Entity {
            handle: Handle(handle),
            x: x << 32,
            y: y << 32,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        }
    }

    #[test]
    fn selection_excludes_hud_and_keeps_real_drag_release() {
        let tactical = [0.0, 0.0, 560.0, 552.0];
        let camera = Camera {
            center: [0.0, 0.0],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        let mut boundary = entity(4, 8, 8);
        boundary.y += (4 * (1_i64 << 32)) / 5;
        assert_eq!(camera.screen(project_entity(&boundary))[1], tactical[3]);
        let entities = [entity(1, 6, 6), entity(2, 9, 9), entity(3, 6, 0), boundary];
        let start = [350.0, 400.0];
        let end = [700.0, 590.0];
        assert!(is_drag(start, end));
        let clipped = clipped_drag(tactical, start, end).unwrap();
        assert_eq!(clipped.1, [tactical[2], tactical[3]]);
        assert_eq!(
            select_drag(
                &camera,
                &entities,
                &crate::sprite::SpriteScene::default(),
                &BTreeSet::new(),
                tactical,
                start,
                end
            ),
            BTreeSet::from([Handle(1)])
        );
        assert!(!contains(tactical, [tactical[2], tactical[3]]));
        assert!(!is_drag([100.0, 100.0], [103.0, 103.0]));
        assert!(is_drag([100.0, 100.0], [105.0, 100.0]));
    }
}
