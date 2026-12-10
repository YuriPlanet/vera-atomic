// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Verify that the production render produces visible funds and power glyphs.
use super::*;
use crate::window::hud::CanvasState;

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
    state: &CanvasState,
    rendered: &[u8],
) {
    let layout = state.layout.as_ref().unwrap();
    let targets = ["Funds", "PowerSummary"];
    let mut rectangles = Vec::new();
    for name in targets {
        let node = state
            .config
            .nodes
            .iter()
            .find(|node| node.name == name)
            .unwrap();
        let rect = layout.node(node.id).unwrap().rect;
        let crate::ui_canvas::Widget::CounterText(spec) = &node.widget else {
            panic!("{name} must be a counter");
        };
        let prefix = spec.format.split("{value}").next().unwrap();
        let (index, _) = draws
            .iter()
            .enumerate()
            .find(|(_, draw)| {
                matches!(draw,
                    SidebarDraw::ClippedText { text, origin, .. }
                    if text.starts_with(prefix) && crate::ui_canvas::layout::contains(rect, *origin)
                )
            })
            .unwrap_or_else(|| panic!("{name} text missing"));
        rectangles.push((name, rect, index));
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
