// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ground-only SHP shadow masks, kept separate from picking and game state.
use engine_client::{
    sprite::{SpriteInstance, SpriteScene},
    visuals::ResolvedVisual,
};
use engine_render_proto::{Entity, Layer};
use std::sync::Arc;

pub(super) fn append(
    scene: &mut SpriteScene,
    entity: &Entity,
    position: [f32; 3],
    visual: &ResolvedVisual,
) -> Option<usize> {
    if entity.layer != Layer::Ground {
        return None;
    }
    let frame = visual.shadow.as_ref()?;
    let index = scene.instances.len();
    scene.instances.push(SpriteInstance {
        entity: entity.handle,
        frame: Arc::clone(frame),
        position,
        opacity: visual.opacity,
        tint: [1.0; 3],
        primary: false,
        pickable: false,
        pick_through: true,
    });
    Some(index)
}
