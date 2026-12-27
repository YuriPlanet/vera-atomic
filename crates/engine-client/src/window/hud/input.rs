// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Match canvas input uses the same resolved nodes as rendering.
use super::state::{ButtonIntent, ability_button};
use super::{Capture, LocalAction};
use crate::ui_canvas::{Action, SliderTarget, Widget, layout::contains};
use crate::window::{
    App,
    input::{PendingInput, queue_cancel},
    overlay::Action as OverlayAction,
};
use winit::{
    event::{ElementState, MouseButton},
    event_loop::ActiveEventLoop,
};

fn blocked_world(tactical: [f32; 4], point: [f32; 2], control: bool) -> bool {
    control || !contains(tactical, point)
}

fn captured_release(
    owner: Option<MouseButton>,
    button: MouseButton,
    state: ElementState,
) -> Option<bool> {
    owner.map(|owner| owner == button && state == ElementState::Released)
}

fn click_distance(start: [f32; 2], end: [f32; 2]) -> bool {
    !crate::window::controls::is_drag(start, end)
}

fn slider_value(min: u8, max: u8, step: u8, ratio: f32) -> u8 {
    let span = u16::from(max - min);
    let value = f32::from(span) * ratio.clamp(0.0, 1.0);
    let lower = ((value / f32::from(step)).floor() as u16 * u16::from(step)).min(span);
    let upper = (lower + u16::from(step)).min(span);
    let offset = if value - f32::from(lower) < f32::from(upper) - value {
        lower
    } else {
        upper
    };
    min + offset as u8
}

pub(super) fn help_overlay_to_open(
    canvas: &super::CanvasState,
) -> Option<crate::ui_canvas::NodeId> {
    let id = canvas.default_overlay()?;
    (!canvas.modal() && !canvas.open.contains(&id)).then_some(id)
}

fn same_grid_press(
    capture: &Capture,
    current: Option<crate::sidebar::SidebarHit>,
    slot: Option<u16>,
) -> bool {
    capture.hit.is_some() && capture.hit == current && capture.slot == slot
}

fn switched_modal_to_close(
    canvas: &super::CanvasState,
    node: crate::ui_canvas::NodeId,
    switched: bool,
) -> Option<crate::ui_canvas::NodeId> {
    if !switched {
        return None;
    }
    let overlay = canvas.containing_overlay(node)?;
    matches!(canvas.config.node(overlay)?.widget, Widget::Overlay(ref value) if value.modal)
        .then_some(overlay)
}

fn conflicts_with_cast(
    active: bool,
    hit: crate::sidebar::SidebarHit,
    rules: &engine_schema::Rules,
) -> bool {
    use crate::sidebar::{SidebarAction, SidebarHit};
    active
        && match hit {
            SidebarHit::Button(SidebarAction::RequestAbility { ability, .. }) => {
                crate::window::sidebar::has_target_input(rules, ability)
            }
            SidebarHit::Button(SidebarAction::PreviewBlueprint { .. }) => true,
            _ => false,
        }
}

impl App {
    pub(crate) fn queue_interactive_command(&mut self, command: engine_sim::Command) -> bool {
        use engine_sim::Command;
        let command = match command {
            Command::RequestAbility {
                house,
                caster,
                ability,
            } if house == crate::window::sidebar::LOCAL_HOUSE => {
                let Some(command) = self
                    .canvas_cast
                    .request(&self.session.host, caster, ability)
                else {
                    return false;
                };
                command
            }
            Command::CancelOperation { house, operation }
                if house == crate::window::sidebar::LOCAL_HOUSE =>
            {
                if !self
                    .canvas_cast
                    .cancel_operation(operation, &mut self.orders)
                {
                    queue_cancel(
                        &mut self.orders,
                        Command::CancelOperation { house, operation },
                    );
                }
                return true;
            }
            command => command,
        };
        self.orders.push_back(PendingInput::Ability(command));
        true
    }

    pub(crate) fn canvas_pointer(
        &mut self,
        button: MouseButton,
        state: ElementState,
        event_loop: &ActiveEventLoop,
    ) -> bool {
        if self.canvas.presented_budget_exceeded() {
            if state == ElementState::Released {
                self.clear_pointer_capture();
                self.world_pressed = None;
                self.right_pressed = None;
                self.pan = None;
                self.dragging_minimap = false;
            }
            return true;
        }
        let hit = self.canvas.presented_hit(self.cursor);
        let blocked = self
            .canvas
            .presented_layout()
            .is_none_or(|layout| blocked_world(layout.tactical, self.cursor, hit.is_some()));
        if let Some(capture) = self.canvas.capture.as_ref() {
            if captured_release(Some(capture.button), button, state) == Some(true) {
                let capture = self.canvas.capture.take().unwrap();
                if self.dragging_minimap {
                    self.dragging_minimap = false;
                    return true;
                }
                let slider = self
                    .canvas
                    .config
                    .node(capture.node)
                    .is_some_and(|node| matches!(node.widget, Widget::Slider(_)));
                if hit == Some(capture.node)
                    && !self.canvas.presented_disabled(capture.node)
                    && self.canvas.eligible_now_with_frame(
                        &self.session.host,
                        &self.frame,
                        &self.selected,
                        capture.node,
                        self.sidebar.as_ref(),
                    )
                    && (slider || click_distance(capture.start, self.cursor))
                {
                    self.canvas_activate(capture, event_loop);
                }
            }
            return true;
        }
        if state == ElementState::Released {
            if blocked {
                if button == MouseButton::Left && self.world_pressed.is_some() {
                    if matches!(
                        self.world_pressed.as_ref(),
                        Some(crate::window::WorldPress::Formation { .. })
                    ) {
                        self.world_pressed = None;
                        return true;
                    }
                    let dragged = self
                        .world_pressed
                        .as_ref()
                        .and_then(crate::window::WorldPress::selection_origin)
                        .is_some_and(|start| {
                            (start[0] - self.cursor[0]).hypot(start[1] - self.cursor[1]) >= 5.0
                        });
                    if dragged {
                        return false;
                    }
                    self.world_pressed = None;
                }
                if button == MouseButton::Right && self.right_pressed.is_some() {
                    if self.right_dragged {
                        return false;
                    }
                    self.right_pressed = None;
                    self.pan = None;
                    self.right_dragged = false;
                }
                return true;
            }
            return self.canvas.presented_modal();
        }
        if self.world_pressed.is_some() || self.right_pressed.is_some() || self.pan.is_some() {
            return blocked || self.canvas.presented_modal();
        }
        let Some(id) = hit else {
            return blocked || self.canvas.presented_modal();
        };
        if !matches!(button, MouseButton::Left | MouseButton::Right) {
            return true;
        }
        let Some(node) = self.canvas.config.node(id) else {
            return true;
        };
        if self.canvas.presented_disabled(id) {
            return true;
        }
        if matches!(node.widget, Widget::Minimap(_))
            && self.minimap_point(id, self.cursor, false).is_none()
        {
            return true;
        }
        let right = button == MouseButton::Right;
        let identity = self
            .sidebar
            .as_ref()
            .and_then(|sidebar| sidebar.presented_grid_hit(id, self.cursor, right, &self.selected));
        let panel = if let (Widget::PanelTabs(tabs), Some(sidebar), Some(placed)) = (
            &node.widget,
            &self.sidebar,
            self.canvas
                .presented_layout()
                .and_then(|layout| layout.node(id)),
        ) {
            let panels = sidebar.panel_info();
            super::frame::tab_rects(
                placed.rect,
                tabs.orientation,
                tabs.gap as f32 * self.canvas.presented_layout().unwrap().scale,
                &panels,
            )
            .into_iter()
            .find(|(panel, rect)| {
                contains(*rect, self.cursor)
                    && sidebar.panel_presented_selectable(panel, &self.selected)
                    && sidebar.panel_selectable_now(
                        panel,
                        &self.session.host,
                        &self.frame,
                        &self.selected,
                    )
            })
            .map(|(panel, _)| panel.id)
        } else {
            None
        };
        let mut work = engine_sim::MAX_UI_BUTTON_CONDITION_WORK;
        let caster = match &node.widget {
            Widget::Button(button) => match &button.action {
                Action::RequestAbility(ability) => ability.id.and_then(|id| {
                    ability_button(&self.session.host, &self.selected, id, &mut work).intent
                }),
                _ => None,
            },
            _ => None,
        };
        let slot = self
            .canvas
            .presented_layout()
            .and_then(|layout| layout.hit_slot(id, self.cursor));
        self.canvas.capture = Some(Capture {
            node: id,
            slot,
            button,
            caster,
            hit: identity,
            panel,
            start: self.cursor,
        });
        let minimap = matches!(node.widget, Widget::Minimap(_));
        let slider = matches!(node.widget, Widget::Slider(_));
        if minimap && self.radar_pan_on_press(right) {
            self.dragging_minimap = true;
            self.pan_minimap(self.cursor);
        }
        if button == MouseButton::Left && slider {
            self.canvas_slider(id, event_loop);
        }
        true
    }

    pub(crate) fn canvas_rail_key(&mut self, index: Option<u8>) {
        if self.canvas.presented_modal()
            || self.canvas.presented_budget_exceeded()
            || self.canvas.capture.is_some()
        {
            return;
        }
        let Some((node, slot, point)) = self.canvas.rail_position(index) else {
            return;
        };
        let hit = self
            .sidebar
            .as_ref()
            .and_then(|sidebar| sidebar.presented_grid_hit(node, point, false, &self.selected));
        self.activate_grid(
            &Capture {
                node,
                slot: Some(slot),
                button: MouseButton::Left,
                caster: None,
                hit,
                panel: None,
                start: point,
            },
            point,
        );
    }

    fn activate_grid(&mut self, capture: &Capture, point: [f32; 2]) {
        let previous_preview = self.sidebar.as_ref().and_then(|sidebar| sidebar.preview);
        let commands = if let Some(sidebar) = &mut self.sidebar {
            let right = capture.button == MouseButton::Right;
            let current = sidebar.presented_grid_hit(capture.node, point, right, &self.selected);
            let slot = self
                .canvas
                .presented_layout()
                .and_then(|layout| layout.hit_slot(capture.node, point));
            if !right && slot == Some(crate::window::sidebar::rail::TOGGLE) && slot == capture.slot
            {
                sidebar.toggle_rail();
                return;
            }
            if same_grid_press(capture, current, slot)
                && let Some(expected) = capture.hit
                && !conflicts_with_cast(
                    self.canvas_cast.active(),
                    expected,
                    self.session.host.rules(),
                )
            {
                sidebar.fresh_grid_click(
                    capture.node,
                    point,
                    right,
                    &self.session.host,
                    &self.selected,
                    expected,
                    self.shift,
                )
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        if self.sidebar.as_ref().and_then(|sidebar| sidebar.preview) != previous_preview {
            self.target_mode = None;
            self.tactical_mode = None;
        }
        for command in commands {
            if self.queue_interactive_command(command) {
                self.target_mode = None;
                self.tactical_mode = None;
            }
        }
    }

    fn canvas_activate(&mut self, capture: Capture, event_loop: &ActiveEventLoop) {
        let Some(node) = self.canvas.config.node(capture.node).cloned() else {
            return;
        };
        match node.widget {
            Widget::Minimap(_) => {
                self.release_radar(capture.node, capture.button == MouseButton::Right)
            }
            Widget::Button(button) if capture.button == MouseButton::Left => match button.action {
                Action::Unavailable => {}
                Action::ToggleOverlay(id) => self.canvas_toggle(id),
                Action::SwitchPanel(panel) => {
                    let switched = self.sidebar.as_mut().is_some_and(|sidebar| {
                        sidebar
                            .panel_id(&panel)
                            .is_some_and(|id| sidebar.set_active_panel(id))
                    });
                    if let Some(overlay) =
                        switched_modal_to_close(&self.canvas, capture.node, switched)
                    {
                        self.canvas_toggle(overlay);
                    }
                }
                Action::ScrollSlotGrid { grid, delta } => {
                    if let Some(sidebar) = &mut self.sidebar {
                        sidebar.canvas_grid_scroll(grid, delta);
                    }
                }
                Action::CommandAction(name)
                    if LocalAction::parse(&name) == Some(LocalAction::Continue) =>
                {
                    if let Some(id) = self.canvas.containing_overlay(capture.node) {
                        self.canvas_toggle(id);
                    }
                }
                Action::CommandAction(name) => self.canvas_command(&name, event_loop),
                Action::RequestAbility(ability) => {
                    let mut work = engine_sim::MAX_UI_BUTTON_CONDITION_WORK;
                    if let (Some(caster), Some(id)) = (capture.caster, ability.id)
                        && ability_button(&self.session.host, &self.selected, id, &mut work)
                            .intent
                            .as_ref()
                            == Some(&caster)
                        && match caster {
                            ButtonIntent::Single(caster) => self.queue_interactive_command(
                                engine_sim::Command::RequestAbility {
                                    house: crate::window::sidebar::LOCAL_HOUSE,
                                    caster,
                                    ability: id,
                                },
                            ),
                            ButtonIntent::Group(entities) => self.canvas_cast.dispatch(
                                &self.session.host,
                                id,
                                entities,
                                &mut self.orders,
                            ),
                        }
                    {
                        self.target_mode = None;
                        self.tactical_mode = None;
                    }
                }
            },
            Widget::Button(button) if capture.button == MouseButton::Right => {
                if let Action::CommandAction(name) = button.action
                    && let Some(crate::window::controls::WindowKey::Group(group)) =
                        crate::window::controls::command_named(&name)
                {
                    self.group_button(group, true);
                }
            }
            Widget::SlotGrid(_) => self.activate_grid(&capture, self.cursor),
            Widget::PanelTabs(tabs) if capture.button == MouseButton::Left => {
                if let (Some(sidebar), Some(placed), Some(panel)) = (
                    &mut self.sidebar,
                    self.canvas
                        .presented_layout()
                        .and_then(|layout| layout.node(capture.node)),
                    capture.panel,
                ) {
                    let panels = sidebar.panel_info();
                    if super::frame::tab_rects(
                        placed.rect,
                        tabs.orientation,
                        tabs.gap as f32 * self.canvas.presented_layout().unwrap().scale,
                        &panels,
                    )
                    .iter()
                    .any(|(info, rect)| {
                        info.id == panel
                            && contains(*rect, self.cursor)
                            && sidebar.panel_presented_selectable(info, &self.selected)
                            && sidebar.panel_selectable_now(
                                info,
                                &self.session.host,
                                &self.frame,
                                &self.selected,
                            )
                    }) {
                        sidebar.set_active_panel(panel);
                    }
                }
            }
            Widget::Slider(_) if capture.button == MouseButton::Left => {
                self.canvas_slider(capture.node, event_loop)
            }
            _ => {}
        }
    }

    pub(crate) fn canvas_toggle(&mut self, id: crate::ui_canvas::NodeId) {
        let closing = self.canvas.open.contains(&id);
        self.canvas.toggle(id);
        if closing && !self.canvas.modal() {
            self.overlay.paused = false;
            self.apply_audio_levels();
            self.overlay.help = false;
        }
        self.clear_pointer_capture();
        self.next_tick = std::time::Instant::now() + self.tick_period;
        let _ = self.refresh_canvas();
    }

    pub(crate) fn canvas_command(&mut self, name: &str, event_loop: &ActiveEventLoop) {
        if let Some(action) = LocalAction::parse(name) {
            match action {
                LocalAction::PreviousPanel | LocalAction::NextPanel => {
                    if let Some(sidebar) = &mut self.sidebar {
                        let panels = sidebar.panel_info();
                        let selectable = sidebar.panel_selectables_now(
                            &panels,
                            &self.session.host,
                            &self.frame,
                            &self.selected,
                        );
                        if let Some(index) =
                            panels.iter().position(|p| p.id == sidebar.active_panel())
                        {
                            let next = (1..=panels.len())
                                .map(|step| {
                                    if action == LocalAction::PreviousPanel {
                                        (index + panels.len() - step) % panels.len()
                                    } else {
                                        (index + step) % panels.len()
                                    }
                                })
                                .find(|&next| {
                                    selectable.get(&panels[next].id).copied().unwrap_or(false)
                                });
                            if let Some(next) = next {
                                sidebar.set_active_panel(panels[next].id);
                            }
                        }
                    }
                }
                LocalAction::EditKeys => self.hotkeys.edit(),
                LocalAction::Diplomacy => self.controls.diplomacy = !self.controls.diplomacy,
                LocalAction::Exit => self.controls.confirm_exit = true,
                LocalAction::Continue => {
                    if let Some(id) = self.canvas.escape_overlay() {
                        self.overlay.paused = false;
                        self.canvas_toggle(id);
                    }
                }
                LocalAction::Help => {
                    if let Some(id) = help_overlay_to_open(&self.canvas) {
                        self.canvas_toggle(id);
                        self.overlay.help = true;
                    } else {
                        self.overlay_action(OverlayAction::Help, event_loop);
                    }
                }
                other => {
                    if matches!(other, LocalAction::Inspector | LocalAction::Reload)
                        && self.reload.is_some()
                        && let Some(id) = self.canvas.escape_overlay()
                    {
                        self.canvas_toggle(id);
                    }
                    let action = match other {
                        LocalAction::TogglePause => OverlayAction::Pause,
                        LocalAction::ToggleFxMute => OverlayAction::FxMute,
                        LocalAction::ToggleEvaMute => OverlayAction::EvaMute,
                        LocalAction::Slower => OverlayAction::Slower,
                        LocalAction::Faster => OverlayAction::Faster,
                        LocalAction::Inspector => OverlayAction::Inspector,
                        LocalAction::Reload => OverlayAction::Reload,
                        LocalAction::Help => OverlayAction::Help,

                        _ => return,
                    };
                    self.overlay_action(action, event_loop);
                }
            }
        } else if let Some(command) = crate::window::controls::command_named(name) {
            if let crate::window::controls::WindowKey::Group(group) = command {
                self.group_button(group, false);
            } else {
                self.key(command);
            }
        }
    }

    pub(crate) fn canvas_slider(
        &mut self,
        id: crate::ui_canvas::NodeId,
        _event_loop: &ActiveEventLoop,
    ) {
        if self.canvas.presented_disabled(id)
            || !self.canvas.eligible_now_with_frame(
                &self.session.host,
                &self.frame,
                &self.selected,
                id,
                self.sidebar.as_ref(),
            )
        {
            return;
        }
        let Some(Widget::Slider(slider)) = self.canvas.config.node(id).map(|node| &node.widget)
        else {
            return;
        };
        let Some(placed) = self
            .canvas
            .presented_layout()
            .and_then(|layout| layout.node(id))
        else {
            return;
        };
        let ratio = ((self.cursor[0] - placed.rect[0])
            / (placed.rect[2] - placed.rect[0]).max(1.0))
        .clamp(0.0, 1.0);
        let value = slider_value(slider.min, slider.max, slider.step, ratio);
        match slider.target {
            SliderTarget::Fx => self.overlay.fx = value,
            SliderTarget::Eva => self.overlay.eva = value,
            SliderTarget::Score => {
                self.overlay.music = value;
                self.overlay.music_muted = false;
            }
        }
        self.apply_audio_levels();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        blocked_world, captured_release, click_distance, conflicts_with_cast, slider_value,
        switched_modal_to_close,
    };
    use winit::event::{
        ElementState::{Pressed, Released},
        MouseButton::{Left, Right},
    };

    #[test]
    fn panel_switch_closes_only_its_modal_after_success() {
        use crate::ui_canvas::{CanvasConfig, assets::CanvasAssets};
        use crate::window::hud::CanvasState;
        let rules = engine_schema::compile_ini("empty.ini", "").unwrap();
        let source = "[UiLayouts]\nDefault=Main\n[UiLayout:Main]\nRoots=Modal,NonModal,Direct\n\
[UiWidget:Modal]\nType=Overlay\nModal=yes\nChildren=ModalButton\nW=100\nH=100\n\
[UiWidget:NonModal]\nType=Overlay\nModal=no\nChildren=NonModalButton\nW=100\nH=100\n\
[UiWidget:ModalButton]\nType=Button\nAction=SwitchPanel(Orders)\nW=30\nH=30\n\
[UiWidget:NonModalButton]\nType=Button\nAction=SwitchPanel(Orders)\nW=30\nH=30\n\
[UiWidget:Direct]\nType=Button\nAction=SwitchPanel(Orders)\nW=30\nH=30\n";
        let config = CanvasConfig::compile("ui.ini", source, &rules.symbols).unwrap();
        let id = |name: &str| {
            config
                .nodes
                .iter()
                .find(|node| node.name == name)
                .unwrap()
                .id
        };
        let modal = id("Modal");
        let modal_button = id("ModalButton");
        let nonmodal_button = id("NonModalButton");
        let direct = id("Direct");
        let nonmodal = id("NonModal");
        let layout =
            crate::ui_canvas::layout::CanvasLayout::resolve(&config, [800, 600], 0).unwrap();
        let mut state = CanvasState::new(config, CanvasAssets::default()).unwrap();
        state.layout = Some(std::sync::Arc::new(layout));
        state.open.extend([modal, nonmodal]);
        assert_eq!(
            switched_modal_to_close(&state, modal_button, true),
            Some(modal)
        );
        assert_eq!(switched_modal_to_close(&state, modal_button, false), None);
        assert_eq!(switched_modal_to_close(&state, nonmodal_button, true), None);
        assert_eq!(switched_modal_to_close(&state, direct, true), None);
    }
    #[test]
    fn tactical_bounds_and_controls_block_world_presses() {
        let tactical = [10.0, 20.0, 500.0, 400.0];
        assert!(!blocked_world(tactical, [20.0, 30.0], false));
        assert!(blocked_world(tactical, [20.0, 30.0], true));
        assert!(blocked_world(tactical, [500.0, 30.0], false));
        assert!(blocked_world(tactical, [20.0, 400.0], false));
        assert!(blocked_world(tactical, [5.0, 30.0], false));
    }

    #[test]
    fn capture_owns_pointer_until_its_button_releases() {
        assert_eq!(captured_release(None, Left, Pressed), None);
        assert_eq!(captured_release(Some(Left), Right, Pressed), Some(false));
        assert_eq!(captured_release(Some(Left), Right, Released), Some(false));
        assert_eq!(captured_release(Some(Left), Left, Released), Some(true));
        assert_eq!(captured_release(Some(Right), Left, Pressed), Some(false));
        assert_eq!(captured_release(Some(Right), Left, Released), Some(false));
        assert_eq!(captured_release(Some(Right), Right, Released), Some(true));
    }

    #[test]
    fn buttons_and_grid_require_a_short_click() {
        assert!(click_distance([2.0, 3.0], [5.0, 6.0]));
        assert!(!click_distance([2.0, 3.0], [5.0, 7.0]));
        assert!(!click_distance([2.0, 3.0], [22.0, 3.0]));
    }

    #[test]
    fn slider_snaps_to_nearest_step_or_endpoint_with_upward_ties() {
        assert_eq!(slider_value(0, 100, 70, 0.0), 0);
        assert_eq!(slider_value(0, 100, 70, 0.35), 70);
        assert_eq!(slider_value(0, 100, 70, 0.84), 70);
        assert_eq!(slider_value(0, 100, 70, 0.85), 100);
        assert_eq!(slider_value(0, 100, 70, 1.0), 100);
        assert_eq!(slider_value(10, 20, 4, 1.0), 20);
    }

    #[test]
    fn pending_targeted_cast_does_not_block_ordinary_production() {
        use crate::sidebar::{SidebarAction, SidebarHit};
        use engine_render_proto::Handle;
        let rules = engine_schema::compile_ini(
            "cast-controls.ini",
            "\
[Entity:Factory]\nAbilities=Target,Normal\n[Entity:Product]\n\
[QueueManager:Q]\nCapacity=2\nExitOffsets=Offset(1,0)\n\
[Ability:Target]\nTriggerMode=Active\nQueueManager=Q\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_SetTag(Self,Factory,true)\n\
[Ability:Normal]\nTriggerMode=Active\nQueueManager=Q\nProduceEntity=Product\n",
        )
        .unwrap();
        let hit = |name| {
            SidebarHit::Button(SidebarAction::RequestAbility {
                caster: Handle(1),
                ability: rules.symbols.ability(name).unwrap(),
            })
        };
        assert!(conflicts_with_cast(true, hit("Target"), &rules.rules));
        assert!(!conflicts_with_cast(true, hit("Normal"), &rules.rules));
        assert!(!conflicts_with_cast(false, hit("Target"), &rules.rules));
    }
}
