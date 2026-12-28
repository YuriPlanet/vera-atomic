// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

use crate::{gpu::TestRenderer, window::visuals::capture};
fn capture_page(
    gpu: &TestRenderer,
    ctx: &FrameContext<'_>,
    draws: &[SidebarDraw],
    name: &str,
    button: Option<[f32; 4]>,
) {
    if button.is_none() && std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_none() {
        return;
    }
    let terrain = StaticGeometry::new(&Default::default(), &Default::default());
    let sprites = crate::sprite::SpriteScene::default();
    let mut scene = geometry::Geometry::empty(&sprites);
    crate::sidebar_render::append_sidebar_with_font(
        &mut scene,
        ctx.camera,
        draws,
        ctx.sidebar.as_ref().unwrap().font_path(),
    );
    let pixels = gpu.render(ctx.camera, &terrain, &scene);
    if let Some([left, top, right, bottom]) = button {
        let stride = ctx.camera.size[0] as usize;
        let mut colored = 0;
        let mut area = 0;
        for y in top as usize..bottom as usize {
            for x in left as usize..right as usize {
                let offset = (y * stride + x) * 4;
                let [r, g, b] =
                    [pixels[offset], pixels[offset + 1], pixels[offset + 2]].map(i32::from);
                let face = match ctx.side {
                    0..=4 => b > g + 36 && b > r + 36,
                    5..=8 => r > g + 36 && r > b + 36,
                    9 => b > r + 12 && r > g + 24,
                    _ => panic!("unexpected test side"),
                };
                colored += usize::from(face);
                area += 1;
            }
        }
        eprintln!("dialog face side {}: {colored}/{area}", ctx.side);
        assert!(
            colored * 3 > area,
            "wrong faction on button for side {}",
            ctx.side
        );
    }
    capture::png(
        &format!("menu-{}", ctx.side),
        name,
        ctx.camera.size.map(|f| f as u32),
        &pixels,
    );
}

pub(super) fn check(gpu: &TestRenderer, state: &mut CanvasState, mut ctx: FrameContext<'_>) {
    let id = |state: &CanvasState, name: &str| {
        state
            .config
            .nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap()
            .id
    };
    let theme = &state.config.layout_for_side(ctx.side).unwrap().dialog;
    assert!(
        state
            .assets
            .image_size(theme.panel.as_ref().unwrap())
            .is_some(),
        "missing panel for side {}",
        ctx.side
    );
    assert_eq!(state.assets.frame_count(theme.button.as_ref().unwrap()), 3);
    for (side, flag) in &state.config.flags {
        assert!(
            state.assets.image_size(flag).is_some(),
            "missing flag for side {side}"
        );
    }
    let result = state.config.match_end.as_ref().unwrap();
    for (spec, index) in [(&result.victory, 2), (&result.defeat, 3)] {
        assert_eq!(spec.frame, index);
        assert_eq!(state.assets.image_size(spec), Some([436, 112]));
    }
    let menu = id(state, "Widget_SettingsOverlay");
    state.toggle(menu);
    state.invalidate_presented();
    for (button, page, child, label) in [
        (
            "Widget_PlayPage",
            "Widget_PlayPane",
            "Widget_Orders",
            "单位指令",
        ),
        (
            "Widget_AudioPage",
            "Widget_AudioPane",
            "Widget_ScoreVolume",
            "音乐",
        ),
        (
            "Widget_DisplayPage",
            "Widget_DisplayPane",
            "Widget_UiScale",
            "界面大小",
        ),
    ] {
        let render = |state: &mut CanvasState, ctx: &mut FrameContext<'_>| {
            draw_for_frame(
                state,
                FrameContext {
                    host: ctx.host,
                    frame: ctx.frame,
                    selection: ctx.selection,
                    camera: ctx.camera,
                    sidebar: ctx.sidebar.as_deref_mut(),
                    minimap: ctx.minimap.as_deref_mut(),
                    visuals: ctx.visuals,
                    cursor: ctx.cursor,
                    settings: ctx.settings,
                    side: ctx.side,
                    target: None,
                    tactical: None,
                },
            )
            .unwrap()
        };
        let hit = |state: &CanvasState, name: &str| {
            let node = id(state, name);
            let [x, y, r, b] = state.layout.as_ref().unwrap().node(node).unwrap().rect;
            assert_eq!(
                state.hit([(x + r) / 2., (y + b) / 2.]),
                Some(node),
                "{name}"
            );
        };
        if page != "Widget_PlayPane" && !state.open.contains(&id(state, "Widget_PlayPane")) {
            state.toggle(id(state, "Widget_PlayPane"))
        }
        let previous = render(state, &mut ctx);
        if page == "Widget_PlayPane" {
            let face = state
                .layout
                .as_ref()
                .unwrap()
                .node(id(state, button))
                .unwrap()
                .rect;
            capture_page(gpu, &ctx, &previous, "options", Some(face));
            for disabled in ["Widget_SaveGame", "Widget_LoadGame", "Widget_DeleteGame"] {
                let node = id(state, disabled);
                assert!(state.disabled.contains(&node));
                assert!(!state.eligible_now(ctx.host, ctx.selection, node, ctx.sidebar.as_deref()));
            }
        }
        hit(state, button);
        let pane = id(state, page);
        let crate::ui_canvas::Widget::Button(b) =
            &state.config.node(id(state, button)).unwrap().widget
        else {
            panic!()
        };
        assert_eq!(b.action, crate::ui_canvas::Action::ToggleOverlay(pane));
        state.toggle(pane);
        let draws = render(state, &mut ctx);
        capture_page(gpu, &ctx, &draws, page, None);
        hit(state, child);
        assert_eq!(state.escape_overlay(), Some(pane));
        assert!(state.eligible_now(
            ctx.host,
            ctx.selection,
            id(state, child),
            ctx.sidebar.as_deref()
        ));
        assert!(draws.iter().any(|draw| matches!(draw, SidebarDraw::ClippedText { text, .. } | SidebarDraw::Text { text, .. } if text.contains(label))),"{label}");
        state.toggle(pane);
    }
    state.toggle(id(state, "Widget_PlayPane"));
    state.toggle(menu);
}
