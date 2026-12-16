// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn check(state: &mut CanvasState, mut ctx: FrameContext<'_>) {
    let id = |state: &CanvasState, name: &str| {
        state
            .config
            .nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap()
            .id
    };
    let menu = id(state, "SettingsOverlay");
    state.toggle(menu);
    state.invalidate_presented();
    for (button, page, child, label) in [
        ("PlayPage", "PlayPane", "Orders", "Unit Orders"),
        ("AudioPage", "AudioPane", "ScoreVolume", "Music"),
        ("DeveloperPage", "DeveloperPane", "Inspector", "Inspector"),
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
                    volumes: ctx.volumes,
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
        render(state, &mut ctx);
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
    state.toggle(menu);
}
