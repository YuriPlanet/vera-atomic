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
    pub(super) fn finish_pick(&mut self, camera: Camera, start: [f32; 2], by_type: bool) {
        use super::{LOCAL_HOUSE, ordinary_click, select_visible_excluding};
        let click = (start[0] - self.cursor[0]).hypot(start[1] - self.cursor[1]) < 5.0;
        let mut select_type = by_type;
        if click && !by_type {
            let picked = self.pick_entity(&camera);
            if self.right_click_orders
                && !self.shift
                && !self.control
                && !self.alt
                && self.patrol.is_none()
                && let Some(entity) =
                    picked.filter(|&id| self.session.host.sim().owner(id) == Some(LOCAL_HOUSE))
            {
                let handle = Handle(entity.to_wire());
                select_type = self
                    .controls
                    .double_click(handle, std::time::Instant::now());
            } else {
                self.controls.last_click = None;
            }
            let route = ordinary_click(
                self.right_click_orders,
                false,
                self.shift,
                picked.is_some(),
                self.patrol.is_some(),
            );
            if !select_type && self.apply_ordinary_order(&camera, route, picked) {
                return;
            }
        }
        let mut found = if click {
            select_visible_excluding(
                &camera,
                &self.terrain_index,
                &self.display_frame.entities,
                &self.display_sprites,
                self.visuals.hidden_entities(),
                start,
                self.cursor,
            )
        } else if let Some(layout) = self.hud_layout() {
            select_drag(
                &camera,
                &self.display_frame.entities,
                &self.display_sprites,
                self.visuals.hidden_entities(),
                layout.tactical,
                start,
                self.cursor,
            )
        } else {
            BTreeSet::new()
        };
        if !click {
            self.selection_view().filter_box(&mut found);
        }
        if select_type {
            found = self.expand_types(&camera, &found, false);
            if !click {
                self.selection_view().filter_box(&mut found);
            }
        }
        // Foreign inspections are presentation-only. Never put the handle
        // in the command selection, type expansion, groups or voice routing.
        self.controls.tactical.examined = self
            .visuals
            .config()
            .and_then(|c| c.tactical.as_ref())
            .filter(|s| s.inspect_ranges && click && !select_type && !self.shift)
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
            if self.shift && click && !select_type && self.selected.remove(&handle) {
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
