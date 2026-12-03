// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-owned sidebar presentation and hit testing over read-only UI packets.

mod config;
pub mod hud_layout;
mod layout;
mod power_meter;
mod strings;

pub use config::{PanelContext, SidebarConfig, SidebarError, TacticalAbility, TacticalTab};
pub use layout::{SidebarAction, SidebarDraw, SidebarHit, SidebarLayout};
pub use strings::{MAX_STRING_INI_BYTES, StringTable};

use crate::session::ui::UiRequest;
use engine_render_proto::Handle;
use engine_schema::{AbilityId, UiButtonId};
use engine_sim::{EntityId, HouseId, UiButtonContext};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub struct Cameo {
    pub width: u16,
    pub height: u16,
    pub runs: Vec<(u16, u16, u16, [f32; 4])>,
}

pub struct Sidebar {
    config: SidebarConfig,
    active: usize,
    focus: Option<Handle>,
    scroll_rows: usize,
    observer: Option<u32>,
    revision: u64,
    top_inset: f32,
    ready: Vec<(AbilityId, Handle, Option<AbilityId>)>,
    cameos: BTreeMap<String, Arc<Cameo>>,
}

impl Sidebar {
    pub fn new(config: SidebarConfig) -> Self {
        Self {
            config,
            active: 0,
            focus: None,
            scroll_rows: 0,
            observer: None,
            revision: 0,
            top_inset: 0.0,
            ready: Vec::new(),
            cameos: BTreeMap::new(),
        }
    }

    pub fn set_top_inset(&mut self, inset: f32) {
        self.top_inset = inset.max(0.0);
    }

    pub fn width(&self, viewport: [u32; 2]) -> f32 {
        self.config.width.min(viewport[0]) as f32
    }

    pub fn set_ready_blueprints(&mut self, ready: Vec<(AbilityId, Handle, Option<AbilityId>)>) {
        self.ready = ready;
    }

    pub fn placement_for(&self, template: usize) -> Option<(UiButtonId, Option<AbilityId>)> {
        let mounted = self.config.mounted_abilities.get(template)?;
        let mut explicit = None;
        let mut generic = None;
        for button in &self.config.buttons {
            match button.action {
                config::Action::PreviewBlueprint(Some(ability)) if mounted.contains(&ability) => {
                    if explicit.is_some_and(|(_, previous)| previous != ability) {
                        return None;
                    }
                    explicit = Some((button.rule_button, ability));
                }
                config::Action::PreviewBlueprint(None) => generic = Some(button.rule_button),
                _ => {}
            }
        }
        explicit
            .map(|(button, ability)| (button, Some(ability)))
            .or_else(|| generic.map(|button| (button, None)))
    }

    pub fn production_outputs(&self) -> Vec<(AbilityId, u32)> {
        self.config
            .buttons
            .iter()
            .filter_map(|button| match button.action {
                config::Action::RequestAbility(ability) => {
                    button.output.map(|output| (ability, output))
                }
                _ => None,
            })
            .collect()
    }

    pub fn text<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.config.strings.text(key, fallback)
    }

    pub fn font_path(&self) -> Option<&std::path::Path> {
        self.config.font.as_deref()
    }

    pub fn reconfigured(&self, config: SidebarConfig) -> Self {
        let panel = self.config.panels[self.active].rule;
        let active = config.panels.iter().position(|item| item.rule == panel);
        Self {
            config,
            active: active.unwrap_or(0),
            focus: self.focus,
            scroll_rows: active.map_or(0, |_| self.scroll_rows),
            observer: self.observer,
            revision: self.revision,
            top_inset: self.top_inset,
            ready: Vec::new(),
            cameos: BTreeMap::new(),
        }
    }

    /// Read only configured assets. Missing or invalid art leaves a text tile.
    pub fn has_cameos(&self) -> bool {
        self.config
            .buttons
            .iter()
            .any(|button| button.cameo.is_some())
    }

    pub fn load_cameos(&mut self, source: &impl engine_assets::ArchiveSource) {
        use engine_assets::{pal_file::Palette, shp_file::ShpFile};
        self.cameos.clear();
        let Some(palette) = source
            .read("cameo.pal", 768)
            .ok()
            .flatten()
            .and_then(|bytes| Palette::from_bytes(&bytes).ok())
        else {
            return;
        };
        let mut pixels_left = 1024 * 1024usize;
        for name in self
            .config
            .buttons
            .iter()
            .filter_map(|button| button.cameo.as_ref())
        {
            if self.cameos.contains_key(name) {
                continue;
            }
            let Some(bytes) = source.read(name, 4 * 1024 * 1024).ok().flatten() else {
                continue;
            };
            let Ok(shp) = ShpFile::from_bytes_bounded(&bytes, pixels_left) else {
                continue;
            };
            let Some(frame) = shp.frames.first() else {
                continue;
            };
            let (width, height) = (shp.width, shp.height);
            if width == 0 || height == 0 || width > 256 || height > 256 {
                continue;
            }
            if u32::from(frame.frame_x) + u32::from(frame.frame_width) > u32::from(width)
                || u32::from(frame.frame_y) + u32::from(frame.frame_height) > u32::from(height)
            {
                continue;
            }
            let row_width = usize::from(frame.frame_width);
            let size = row_width * usize::from(frame.frame_height);
            let Some(left) = pixels_left.checked_sub(size) else {
                break;
            };
            let Ok(rgba) = shp.frame_to_rgba(0, &palette) else {
                continue;
            };
            let mut runs = Vec::new();
            for y in 0..usize::from(frame.frame_height) {
                let mut x = 0;
                while x < row_width {
                    let offset = (y * row_width + x) * 4;
                    let pixel = &rgba[offset..offset + 4];
                    let start = x;
                    x += 1;
                    while x < row_width && &rgba[(y * row_width + x) * 4..][..4] == pixel {
                        x += 1;
                    }
                    if pixel[3] != 0 {
                        runs.push((
                            frame.frame_y + y as u16,
                            frame.frame_x + start as u16,
                            frame.frame_x + x as u16,
                            [
                                pixel[0] as f32 / 255.0,
                                pixel[1] as f32 / 255.0,
                                pixel[2] as f32 / 255.0,
                                1.0,
                            ],
                        ));
                    }
                }
            }
            pixels_left = left;
            self.cameos.insert(
                name.clone(),
                Arc::new(Cameo {
                    width,
                    height,
                    runs,
                }),
            );
        }
    }

    /// The host supplies its trusted observer, owned selection and focused entity.
    pub fn ui_request(
        &mut self,
        observer: HouseId,
        selection: &[EntityId],
        focus: Option<EntityId>,
    ) -> Result<UiRequest, SidebarError> {
        if selection.len() > 256 {
            return Err(config::runtime_error(
                "selection exceeds UI observation limit",
            ));
        }
        if focus.is_some_and(|id| !selection.contains(&id)) {
            return Err(config::runtime_error("focused entity is not selected"));
        }
        self.focus = focus.map(|id| Handle(id.to_wire()));
        self.observer = Some(observer.0);
        self.revision = self.revision.wrapping_add(1);
        let panel = &self.config.panels[self.active];
        let button_context = match (panel.context, focus) {
            (PanelContext::Entity, Some(entity)) => UiButtonContext::Entity(entity),
            _ => UiButtonContext::House,
        };
        let buttons = if panel.context == PanelContext::Entity && focus.is_none() {
            Vec::new()
        } else {
            self.config
                .buttons
                .iter()
                .filter(|button| button.panel == self.active)
                .map(|button| button.rule_button)
                .collect()
        };
        let mut managers: Vec<_> = self
            .config
            .buttons
            .iter()
            .filter(|button| button.panel == self.active)
            .filter_map(|button| button.house_manager())
            .collect();
        managers.sort_unstable();
        managers.dedup();
        let mut house_counters: Vec<_> = self
            .config
            .resources
            .iter()
            .map(|resource| resource.counter)
            .collect();
        if let Some(meter) = self.config.power_meter {
            house_counters.extend([meter.supply, meter.demand]);
        }
        house_counters.sort_unstable();
        house_counters.dedup();
        Ok(UiRequest {
            observer,
            selection: selection.to_vec(),
            house_counters,
            house_managers: managers,
            button_context,
            buttons,
            statuses: self
                .config
                .buttons
                .iter()
                .filter(|button| button.panel == self.active)
                .filter_map(|button| button.timer_status)
                .collect(),
            condition_budget: 16_384,
            binding_budget: 65_536,
            operation_budget: 16_384,
        })
    }

    /// Abilities for which a House page needs a currently eligible caster.
    pub fn house_abilities(&self) -> Vec<AbilityId> {
        if self.config.panels[self.active].context != PanelContext::House {
            return Vec::new();
        }
        let mut abilities: Vec<_> = self
            .config
            .buttons
            .iter()
            .filter(|button| button.panel == self.active)
            .filter_map(|button| button.ability())
            .collect();
        abilities.sort_unstable();
        abilities.dedup();
        abilities
    }

    /// Production abilities on the active entity page, used to choose one
    /// actual factory when the player has not selected a suitable one.
    pub fn entity_production_abilities(&self) -> Vec<AbilityId> {
        if self.config.panels[self.active].context != PanelContext::Entity {
            return Vec::new();
        }
        let mut abilities: Vec<_> = self
            .config
            .buttons
            .iter()
            .filter(|button| button.panel == self.active && button.manager.is_some())
            .filter_map(|button| button.ability())
            .collect();
        abilities.sort_unstable();
        abilities.dedup();
        abilities
    }

    /// Only a page dedicated entirely to blueprint preview may select a default blueprint.
    pub fn uses_blueprint_as_default_focus(&self) -> bool {
        let mut buttons = self
            .config
            .buttons
            .iter()
            .filter(|button| button.panel == self.active);
        buttons.next().is_some_and(|first| {
            matches!(first.action, config::Action::PreviewBlueprint(_))
                && buttons
                    .all(|button| matches!(button.action, config::Action::PreviewBlueprint(_)))
        })
    }

    /// Whether the layout provides any blueprint preview action.
    pub fn has_blueprint_preview_page(&self) -> bool {
        self.config
            .buttons
            .iter()
            .any(|button| matches!(button.action, config::Action::PreviewBlueprint(_)))
    }

    /// Configured action candidates across panels; the caller evaluates each rule for its entity.
    pub fn tactical_bindings(&self, role: TacticalAbility) -> Vec<(UiButtonId, AbilityId)> {
        self.config
            .buttons
            .iter()
            .filter_map(|button| {
                if button.tactical_action != Some(role) {
                    return None;
                }
                match button.action {
                    config::Action::RequestAbility(id) => Some((button.rule_button, id)),
                    config::Action::PreviewBlueprint(_) => None,
                }
            })
            .collect()
    }

    /// Returns true if the role is configured, including when its page is already active.
    pub fn select_tactical_tab(&mut self, role: TacticalTab) -> bool {
        let Some(index) = self
            .config
            .panels
            .iter()
            .position(|panel| panel.tactical_tab == Some(role))
        else {
            return false;
        };
        if index != self.active {
            self.active = index;
            self.scroll_rows = 0;
            self.revision = self.revision.wrapping_add(1);
        }
        true
    }

    pub fn scroll(&mut self, rows: i32) {
        self.scroll_rows = if rows < 0 {
            self.scroll_rows
                .saturating_sub(rows.unsigned_abs() as usize)
        } else {
            self.scroll_rows.saturating_add(rows as usize)
        };
        self.revision = self.revision.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests;
