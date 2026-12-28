// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Verify visible funds and the two top-bar buttons against their resolved art.
use super::*;
use crate::ui_canvas::Widget;
use crate::window::hud::CanvasState;
use crate::window::pack_hud::hud_id;

#[allow(clippy::too_many_arguments)]
pub(super) fn assert_counter_ink(
    camera: &Camera,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    frame: &RenderFramePacket,
    sprites: &sprite::SpriteScene,
    selected: &BTreeSet<Handle>,
    fog: &geometry::FogRender,
    draws: &[SidebarDraw],
    sidebar: &WindowSidebar,
    state: &mut CanvasState,
    side: u32,
    rendered: &[u8],
) {
    let layout = state.layout.as_ref().unwrap();
    let mut rectangles = Vec::new();
    {
        let name = "Widget_Funds";
        let node = state
            .config
            .nodes
            .iter()
            .find(|node| node.name == name)
            .unwrap();
        let rect = layout.node(node.id).unwrap().rect;
        let Widget::CounterText(spec) = &node.widget else {
            panic!("{name} must be a counter");
        };
        assert_eq!(spec.format, "{value}");
        let (index, _) = draws
            .iter()
            .enumerate()
            .find(|(_, draw)| {
                matches!(draw,
                    SidebarDraw::ClippedText { text, origin, .. }
                    if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) && crate::ui_canvas::layout::contains(rect, *origin)
                )
            })
            .unwrap_or_else(|| panic!("{name} text missing"));
        rectangles.push((name, rect, index));
    }
    for role in ["diplomacy", "options"] {
        let name = hud_id(side, role);
        let node = state
            .config
            .nodes
            .iter()
            .find(|node| node.name == name)
            .unwrap();
        let placed = layout.node(node.id).unwrap();
        let Widget::Button(button) = &node.widget else {
            panic!("{name} must be a button");
        };
        let spec = button
            .image
            .as_ref()
            .unwrap_or_else(|| panic!("{name} has no image"));
        let expected = state
            .assets
            .draw(spec, None, placed.rect, placed.clip, layout.scale);
        let Some(SidebarDraw::Texture { image, .. }) = expected.first() else {
            panic!("{name} art missing")
        };
        assert!(
            image
                .rgba()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] > 0)
        );
        let index = draws.iter().position(|draw| matches!(draw, SidebarDraw::Texture { image: actual, .. } if std::sync::Arc::ptr_eq(actual, image))).unwrap_or_else(|| panic!("{name} art not drawn"));
        rectangles.push((name, placed.rect, index));
    }
    let without_counters: Vec<_> = draws
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            !rectangles
                .iter()
                .any(|(_, _, text_index)| index == text_index)
        })
        .map(|(_, draw)| draw.clone())
        .collect();
    let mut geometry = geometry::build_with_sprites(
        camera,
        index,
        terrain,
        (frame, &[], sprites),
        selected,
        None,
        &[],
    );
    geometry.set_fog(Some(fog.clone()));
    geometry.set_world_clip(layout.tactical);
    crate::sidebar_render::append_sidebar_with_font(
        &mut geometry,
        camera,
        &without_counters,
        sidebar.font_path(),
    );
    let baseline = pollster::block_on(profile_offscreen(camera, terrain, &geometry, 1)).unwrap();
    for (name, [left, top, right, bottom], _) in rectangles {
        let mut changed = 0;
        for y in (top.max(0.0) as usize)..(bottom.min(SCREEN[1] as f32) as usize) {
            for x in (left.max(0.0) as usize)..(right.min(SCREEN[0] as f32) as usize) {
                let offset = (y * SCREEN[0] as usize + x) * 4;
                changed +=
                    usize::from(rendered[offset..offset + 3] != baseline.rgba[offset..offset + 3]);
            }
        }
        assert!(changed > 3, "{name} glyphs have no visible ink");
        println!("{name} glyphs: {changed} changed pixels");
    }
}
