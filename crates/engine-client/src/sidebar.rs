// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-owned sidebar presentation and hit testing over read-only UI packets.

pub(crate) mod bitmap;
mod config;
pub mod hud_layout;
mod layout;
mod panels;
pub(crate) mod power_meter;
mod strings;
mod tool;

#[cfg(feature = "window")]
pub(crate) use config::MAX_SELECTORS;
pub use config::{
    PanelContext, SelectionPredicate, SelectionPreferences, SelectionRules, SidebarConfig,
    SidebarError, TacticalTab,
};
pub use layout::{
    GridView, GridVisual, PresentedGridHits, SidebarAction, SidebarDraw, SidebarHit, SidebarLayout,
};
pub use panels::PanelInfo;
pub use strings::{MAX_STRING_INI_BYTES, StringTable};
pub use tool::{TacticalAbility, ToolName};

use crate::session::ui::UiRequest;
use engine_render_proto::Handle;
use engine_schema::{AbilityId, UiButtonId};
use engine_sim::{EntityId, HouseId};
use std::{collections::BTreeMap, sync::Arc};

/// Paletted cameo decoded into the same sRGB texture format as other HUD art.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct UiPanelId(pub u32);

pub type Cameo = crate::sprite::SpriteFrame;

/// Existing production remains operable when its admission visibility changes.
pub(crate) fn production_visible(rule_visible: bool, existing_production: bool) -> bool {
    rule_visible || existing_production
}

pub struct Sidebar {
    config: SidebarConfig,
    active: usize,
    focus: Option<Handle>,
    scroll_rows: usize,
    observer: Option<u32>,
    order_side: Option<u32>,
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
            order_side: None,
            revision: 0,
            top_inset: 0.0,
            ready: Vec::new(),
            cameos: BTreeMap::new(),
        }
    }

    #[cfg(feature = "window")]
    pub(crate) fn refresh_quotes(
        &mut self,
        host: &crate::session::SessionHost,
        packet: &engine_render_proto::ui::UiBindingPacket,
        budget: &mut usize,
    ) -> Result<(), engine_sim::UiObservationError> {
        use engine_render_proto::ui::ButtonValue;
        use engine_sim::UiObservationError;
        let observer = HouseId(packet.observer);
        self.order_side = Some(
            host.houses()
                .get(packet.observer as usize)
                .ok_or(UiObservationError::InvalidHouse)?
                .side,
        );
        if self.config.variable_prices.is_empty() {
            return Ok(());
        }
        for observed in &packet.buttons {
            if !matches!(observed.value, ButtonValue::Known { visible: true, .. }) {
                continue;
            }
            let Some(item) = self
                .config
                .variable_prices
                .get_mut(&UiButtonId(observed.id))
            else {
                continue;
            };
            let stamp = Some((packet.frame, packet.observer));
            if item.quoted_for == stamp {
                continue;
            }
            let costs = &mut self.config.buttons[item.index].costs;
            let quote = host
                .sim()
                .observe_ability_costs(observer, item.ability, budget)?;
            item.quoted_for = stamp;
            for ((counter, _, amount), line) in costs.iter_mut().zip(quote) {
                debug_assert_eq!(*counter, line.counter);
                *amount = line.amount;
            }
        }
        Ok(())
    }

    fn button_cameo(&self, name: &str) -> Option<&Arc<Cameo>> {
        self.cameos.get(name).or_else(|| {
            self.config
                .cameos
                .missing
                .as_ref()
                .and_then(|key| self.cameos.get(key))
        })
    }

    pub fn selection_rules(&self) -> &SelectionRules {
        &self.config.selection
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

    #[cfg(feature = "window")]
    pub(crate) fn product_labels(&self) -> impl Iterator<Item = (u32, &str)> {
        self.config.buttons.iter().filter_map(|b| {
            matches!(b.action, config::Action::RequestAbility(_)).then_some(())?;
            Some((b.output?, b.label.as_str()))
        })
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
        let panel = &self.config.panels[self.active].name;
        let active = config.panels.iter().position(|item| &item.name == panel);
        Self {
            config,
            active: active.unwrap_or(0),
            focus: self.focus,
            scroll_rows: active.map_or(0, |_| self.scroll_rows),
            observer: self.observer,
            order_side: self.order_side,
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

    /// Names that would use the vector fallback after loading the icon set.
    pub fn missing_cameos(&self) -> impl Iterator<Item = &str> {
        self.config
            .buttons
            .iter()
            .filter_map(|b| b.cameo.as_deref())
            .filter(|name| !self.cameos.contains_key(*name))
    }

    pub fn load_cameos(&mut self, source: &impl engine_assets::ArchiveSource) {
        use engine_assets::{pal_file::Palette, shp_file::ShpFile};
        self.cameos.clear();
        let palette = source
            .read("cameo.pal", 768)
            .ok()
            .flatten()
            .and_then(|bytes| Palette::from_bytes(&bytes).ok());
        let mut pixels_left = 1024 * 1024usize;
        for name in self
            .config
            .buttons
            .iter()
            .flat_map(|button| {
                button
                    .cameo
                    .iter()
                    .chain(button.alt_cameo.iter().map(|(f, _)| f))
            })
            .chain(self.config.cameos.missing.iter())
        {
            if self.cameos.contains_key(name) {
                continue;
            }
            let Some(bytes) = source.read(name, 4 * 1024 * 1024).ok().flatten() else {
                continue;
            };
            if name.to_ascii_lowercase().ends_with(".pcx") {
                if let Some(image) = engine_assets::hud::pcx(&bytes, pixels_left)
                    .filter(|i| i.width <= 256 && i.height <= 256)
                {
                    let size = image.rgba.len() / 4;
                    pixels_left -= size;
                    self.cameos.insert(
                        name.clone(),
                        Arc::new(Cameo::new(
                            image.width,
                            image.height,
                            0,
                            0,
                            image.rgba,
                            vec![0.; size],
                        )),
                    );
                }
                continue;
            }
            let Some(palette) = &palette else { continue };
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
            let size = usize::from(width) * usize::from(height);
            let Some(left) = pixels_left.checked_sub(size) else {
                break;
            };
            let Ok(rgba) = shp.frame_to_rgba(0, palette) else {
                continue;
            };
            let mut canvas = vec![0; size * 4];
            for y in 0..usize::from(frame.frame_height) {
                let source = y * row_width * 4;
                let target = ((usize::from(frame.frame_y) + y) * usize::from(width)
                    + usize::from(frame.frame_x))
                    * 4;
                canvas[target..target + row_width * 4]
                    .copy_from_slice(&rgba[source..source + row_width * 4]);
            }
            pixels_left = left;
            self.cameos.insert(
                name.clone(),
                Arc::new(Cameo::new(
                    width.into(),
                    height.into(),
                    0,
                    0,
                    canvas,
                    vec![0.0; size],
                )),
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
        let request = self.ui_request_for(self.active_panel(), observer, selection, focus)?;
        self.focus = focus.map(|id| Handle(id.to_wire()));
        self.observer = Some(observer.0);
        self.revision = self.revision.wrapping_add(1);
        Ok(request)
    }

    /// Abilities for which a House page needs a currently eligible caster.
    pub fn house_abilities(&self) -> Vec<AbilityId> {
        self.house_abilities_for(self.active_panel())
    }

    /// Production abilities on the active entity page, used to choose one
    /// actual factory when the player has not selected a suitable one.
    pub fn entity_production_abilities(&self) -> Vec<AbilityId> {
        self.entity_production_abilities_for(self.active_panel())
    }

    /// Only a page dedicated entirely to blueprint preview may select a default blueprint.
    pub fn uses_blueprint_as_default_focus(&self) -> bool {
        self.uses_blueprint_focus_for(self.active_panel())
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
            .filter(|b| b.tactical_action == Some(role))
            .filter_map(|b| Some((b.rule_button, b.ability()?)))
            .collect()
    }

    #[cfg(feature = "window")]
    pub(crate) fn mounted_tactical_bindings(
        &self,
        template: usize,
        role: TacticalAbility,
    ) -> impl Iterator<Item = (UiButtonId, AbilityId)> {
        self.config
            .tactical_buttons
            .get(template)
            .into_iter()
            .flatten()
            .filter_map(move |i| {
                let b = &self.config.buttons[*i];
                (b.tactical_action == Some(role)).then_some((b.rule_button, b.ability()?))
            })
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
