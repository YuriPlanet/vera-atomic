// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compact in-match commands sharing the keyboard's existing actions.
use super::{
    window_controls::{Action, WindowKey},
    window_sidebar::{LOCAL_HOUSE, WindowSidebar},
};
use engine_client::{
    session::SessionHost,
    sidebar::{SidebarDraw, TacticalAbility, hud_layout::HudLayout},
};
use engine_render_proto::{Handle, RenderFramePacket};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    SelectType,
    Deploy,
    Guard,
    Stop,
}

const COMMANDS: [Command; 4] = [
    Command::SelectType,
    Command::Deploy,
    Command::Guard,
    Command::Stop,
];

impl Command {
    fn index(self) -> usize {
        COMMANDS.iter().position(|item| *item == self).unwrap()
    }
    pub fn key(self) -> WindowKey {
        WindowKey::Action(match self {
            Self::SelectType => Action::SelectType,
            Self::Deploy => Action::Deploy,
            Self::Guard => Action::Guard,
            Self::Stop => Action::Stop,
        })
    }
    fn label(self) -> &'static str {
        match self {
            Self::SelectType => "TYPE",
            Self::Deploy => "DEPLOY",
            Self::Guard => "GUARD",
            Self::Stop => "STOP",
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Available([bool; 4]);

impl Available {
    pub fn enabled(self, command: Command) -> bool {
        self.0[command.index()]
    }
}

pub(super) fn released(
    pressed: Command,
    at: Option<Command>,
    availability: Available,
) -> Option<WindowKey> {
    (at == Some(pressed) && availability.enabled(pressed)).then(|| pressed.key())
}

pub(super) fn available(
    host: &SessionHost,
    frame: &RenderFramePacket,
    selected: &BTreeSet<Handle>,
    sidebar: Option<&WindowSidebar>,
) -> Available {
    if selected.is_empty() {
        return Available::default();
    }
    let Some(input) = host.input_frame(frame, LOCAL_HOUSE) else {
        return Available::default();
    };
    let summary = input.selection_summary(selected, None);
    let deploy = summary.selected
        && sidebar.is_some_and(|sidebar| {
            selected
                .iter()
                .filter_map(|handle| engine_sim::EntityId::from_wire(handle.0))
                .any(|entity| sidebar.can_tactical_ability(host, entity, TacticalAbility::Deploy))
        });
    Available([
        summary.selected,
        deploy,
        summary.ground_movable,
        summary.selected,
    ])
}

pub(super) fn contains(layout: &HudLayout, point: [f32; 2]) -> bool {
    layout
        .command_rail
        .is_some_and(|rect| HudLayout::contains(rect, point))
}

pub(super) fn cancel_world_release(inside: bool, captured: bool, dragged: bool) -> bool {
    inside && captured && !dragged
}

pub(super) fn blocks_new_press(
    inside: bool,
    button: winit::event::MouseButton,
    state: winit::event::ElementState,
) -> bool {
    inside
        && state == winit::event::ElementState::Pressed
        && matches!(
            button,
            winit::event::MouseButton::Right | winit::event::MouseButton::Middle
        )
}

pub(super) fn hit(layout: &HudLayout, point: [f32; 2]) -> Option<Command> {
    COMMANDS.into_iter().find(|command| {
        layout.command_buttons[command.index()].is_some_and(|rect| HudLayout::contains(rect, point))
    })
}

pub(super) fn draws(
    layout: &HudLayout,
    availability: Available,
    pressed: Option<Command>,
) -> Vec<SidebarDraw> {
    let Some(strip) = layout.command_rail else {
        return Vec::new();
    };
    let mut out = vec![
        SidebarDraw::Rect {
            rect: strip,
            color: [0.38, 0.40, 0.39, 1.0],
        },
        SidebarDraw::Rect {
            rect: [strip[0], strip[1], strip[2], strip[1] + 2.0],
            color: [0.65, 0.67, 0.64, 1.0],
        },
    ];
    for command in COMMANDS {
        let Some(rect) = layout.command_buttons[command.index()] else {
            continue;
        };
        let enabled = availability.enabled(command);
        out.push(SidebarDraw::Rect {
            rect,
            color: if !enabled {
                [0.12, 0.12, 0.12, 1.0]
            } else if pressed == Some(command) {
                [0.45, 0.46, 0.25, 1.0]
            } else {
                [0.22, 0.29, 0.26, 1.0]
            },
        });
        out.push(SidebarDraw::Text {
            origin: [rect[0] + 4.0, rect[1] + 12.0],
            text: command.label().into(),
            color: if enabled {
                [1.0, 1.0, 0.85, 1.0]
            } else {
                [0.5, 0.5, 0.48, 1.0]
            },
            scale: 1,
        });
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn geometry_stays_in_tactical_area_and_maps_only_own_button() {
        let layout = HudLayout::new([800, 600], 240, true, true);
        let strip = layout.command_rail.unwrap();
        assert_eq!(strip, [0.0, 552.0, 560.0, 600.0]);
        for command in COMMANDS {
            let rect = layout.command_buttons[command.index()].unwrap();
            let center = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
            assert_eq!(hit(&layout, center), Some(command));
        }
        assert_eq!(hit(&layout, [790.0, 590.0]), None);
        let narrow = HudLayout::new([300, 600], 240, true, true);
        assert!(!contains(&narrow, [30.0, 599.0]));
        assert_eq!(hit(&narrow, [30.0, 599.0]), None);
        assert!(draws(&narrow, Available::default(), None).is_empty());
    }

    #[test]
    fn each_action_uses_the_existing_keyboard_dispatch() {
        assert_eq!(
            Command::SelectType.key(),
            WindowKey::Action(Action::SelectType)
        );
        assert_eq!(Command::Deploy.key(), WindowKey::Action(Action::Deploy));
        assert_eq!(Command::Guard.key(), WindowKey::Action(Action::Guard));
        assert_eq!(Command::Stop.key(), WindowKey::Action(Action::Stop));
        assert!(!Available::default().enabled(Command::Stop));
        let enabled = Available([true; 4]);
        assert_eq!(released(Command::Stop, Some(Command::Guard), enabled), None);
        assert_eq!(
            released(Command::Stop, Some(Command::Stop), Available::default()),
            None
        );
        assert_eq!(
            released(Command::Stop, Some(Command::Stop), enabled),
            Some(Command::Stop.key())
        );
    }

    #[test]
    fn strip_capture_obeys_other_pointer_owners() {
        use crate::window_overlay::{PointerRoute, pointer_route};
        use winit::event::{ElementState::*, MouseButton::*};
        assert_eq!(
            pointer_route(Left, Pressed, true, false, false, true),
            PointerRoute::Block
        );
        assert_eq!(
            pointer_route(Left, Pressed, false, true, false, true),
            PointerRoute::Block
        );
        assert_eq!(
            pointer_route(Left, Pressed, false, false, false, true),
            PointerRoute::BeginSettings
        );
        assert_eq!(
            pointer_route(Right, Pressed, false, false, true, false),
            PointerRoute::Block
        );
        assert_eq!(
            pointer_route(Left, Released, false, false, true, true),
            PointerRoute::EndSettings(true)
        );
    }

    #[test]
    fn strip_blocks_new_world_presses_and_edge_hover_but_preserves_releases() {
        use winit::event::{ElementState::*, MouseButton::*};
        let layout = HudLayout::new([800, 600], 240, true, true);
        let point = [280.0, 599.0];
        assert!(contains(&layout, point));
        assert!(blocks_new_press(true, Right, Pressed));
        assert!(blocks_new_press(true, Middle, Pressed));
        assert!(!blocks_new_press(true, Right, Released));
        assert!(!blocks_new_press(true, Middle, Released));
        assert!(!blocks_new_press(false, Right, Pressed));
        assert!(!contains(&layout, [10.0, 550.0]));
        assert!(cancel_world_release(true, true, false));
        assert!(!cancel_world_release(true, true, true));
        assert!(!cancel_world_release(true, false, false));
        assert!(!cancel_world_release(false, true, false));
    }
}
