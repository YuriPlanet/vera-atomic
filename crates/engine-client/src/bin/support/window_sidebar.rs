// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(test)]
use std::path::Path;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io,
};

use engine_client::{
    session::SessionHost,
    sidebar::{
        Sidebar, SidebarAction, SidebarConfig, SidebarError, SidebarLayout, TacticalAbility,
        TacticalTab,
    },
    sidebar_render::PreviewCell,
    terrain::TerrainIndex,
};
use engine_map::CellCoord;
use engine_render_proto::{Handle, RenderFramePacket, ui::QueueKey};
#[cfg(test)]
use engine_schema::CastInput;
use engine_schema::{AbilityId, Rules, Symbols};
use engine_sim::{
    AbilityTarget, CastId, Command, EntityId, HouseId, OperationId, ProductionOrderId,
    UiAbilityPhase, UiButtonContext, UiObservationError,
};

fn production_operation(key: QueueKey, order: u64) -> Option<OperationId> {
    let order = ProductionOrderId(order);
    Some(match key {
        QueueKey::Entity { entity, .. } => OperationId::EntityProduction {
            entity: EntityId::from_wire(entity.0)?,
            order,
        },
        QueueKey::House { manager } => OperationId::HouseProduction {
            manager: engine_schema::QueueManagerId(manager),
            order,
        },
    })
}

pub const LOCAL_HOUSE: HouseId = HouseId(0);
pub(super) const MAX_LAYOUT_BYTES: usize = 1024 * 1024;
const MAX_OBSERVED_SELECTION: usize = 256;
const MAX_PRODUCTION_ADMISSION_WORK: usize = 16_384;
const MAX_TACTICAL_CONDITION_WORK: usize = 16_384;

#[path = "window_sidebar/canvas.rs"]
mod canvas;
#[path = "window_sidebar/casters.rs"]
mod casters;
#[path = "window_sidebar/target.rs"]
mod target;
use casters::{entity_factory_focus, house_casters};
pub use target::WaitingTarget;
#[cfg(test)]
use target::target_outcome;
use target::{Feedback, waiting_target};
pub(super) use target::{has_target_input, waiting_target_live};

pub struct WindowSidebar {
    sidebar: Sidebar,
    minimap_enabled: bool,
    pub layout: Option<SidebarLayout>,
    pub preview: Option<EntityId>,
    pub target: Option<WaitingTarget>,
    tracked: Option<(EntityId, AbilityId)>,
    request_pending: bool,
    tracked_cast: Option<CastId>,
    feedback: Option<(u64, Feedback)>,
    pending_target: Option<(WaitingTarget, AbilityTarget)>,
    cache: Option<SidebarCache>,
    active_observation: Option<canvas::GridObservation>,
    canvas_grids: BTreeMap<engine_client::ui_canvas::NodeId, canvas::GridState>,
    canvas_snapshot: Option<(u64, BTreeSet<Handle>)>,
}

struct SidebarCache {
    frame: u64,
    viewport: [u32; 2],
    selection: BTreeSet<Handle>,
    preview: Option<EntityId>,
    target: Option<WaitingTarget>,
    tracked: Option<(EntityId, AbilityId)>,
    request_pending: bool,
    tracked_cast: Option<CastId>,
    feedback: Option<(u64, Feedback)>,
    pending_target: Option<(WaitingTarget, AbilityTarget)>,
}

impl WindowSidebar {
    pub fn hud_layout(&self, screen: [u32; 2]) -> engine_client::sidebar::hud_layout::HudLayout {
        engine_client::sidebar::hud_layout::HudLayout::new(
            screen,
            self.sidebar.width(screen) as u32,
            self.minimap_enabled,
            true,
        )
    }
    pub fn font_path(&self) -> Option<&std::path::Path> {
        self.sidebar.font_path()
    }
    pub fn has_cameos(&self) -> bool {
        self.sidebar.has_cameos()
    }

    pub fn load_cameos(&mut self, source: &impl engine_assets::ArchiveSource) {
        self.sidebar.load_cameos(source);
        self.layout = None;
        self.cache = None;
    }
    #[cfg(test)]
    pub fn load(path: &Path, host: &SessionHost) -> Result<Self, Box<dyn Error>> {
        let text = engine_client::ini::read(path, MAX_LAYOUT_BYTES)?;
        Ok(Self::compile(
            &path.to_string_lossy(),
            &text,
            host.rules(),
            host.symbols(),
            None,
        )?)
    }

    #[cfg(test)]
    pub fn compile(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
        previous: Option<&Self>,
    ) -> Result<Self, SidebarError> {
        Self::compile_with_strings(
            source,
            text,
            rules,
            symbols,
            previous,
            &engine_client::sidebar::StringTable::default(),
        )
    }

    pub fn compile_with_strings(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
        previous: Option<&Self>,
        strings: &engine_client::sidebar::StringTable,
    ) -> Result<Self, SidebarError> {
        let config = SidebarConfig::compile_with_strings(source, text, rules, symbols, strings)?;
        let sidebar = match previous {
            Some(previous) => previous.sidebar.reconfigured(config),
            None => Sidebar::new(config),
        };
        Ok(Self {
            sidebar,
            minimap_enabled: previous.is_some_and(|state| state.minimap_enabled),
            layout: None,
            preview: previous.and_then(|state| state.preview),
            target: previous.and_then(|state| state.target),
            tracked: previous.and_then(|state| state.tracked),
            request_pending: previous.is_some_and(|state| state.request_pending),
            tracked_cast: previous.and_then(|state| state.tracked_cast),
            feedback: previous.and_then(|state| state.feedback),
            pending_target: previous.and_then(|state| state.pending_target),
            cache: None,
            active_observation: None,
            canvas_grids: BTreeMap::new(),
            canvas_snapshot: None,
        })
    }

    pub(super) fn text<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.sidebar.text(key, fallback)
    }

    #[cfg(test)]
    pub fn refresh(
        &mut self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
    ) -> Result<(), Box<dyn Error>> {
        self.refresh_inner(host, frame, selection, viewport, true)
    }

    pub fn refresh_canvas(
        &mut self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
    ) -> Result<(), Box<dyn Error>> {
        self.refresh_inner(host, frame, selection, viewport, false)
    }

    fn refresh_inner(
        &mut self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
        legacy_layout: bool,
    ) -> Result<(), Box<dyn Error>> {
        if legacy_layout && self.minimap_enabled {
            let top = self
                .hud_layout(viewport)
                .radar_outer
                .map_or(0.0, |area| area[3] + 4.0);
            self.sidebar.set_top_inset(top);
        }
        if (if legacy_layout {
            self.layout.is_some()
        } else {
            self.active_observation.is_some()
        }) && self.cache.as_ref().is_some_and(|cache| {
            cache.frame == frame.frame
                && cache.viewport == viewport
                && cache.selection == *selection
                && cache.preview == self.preview
                && cache.target == self.target
                && cache.tracked == self.tracked
                && cache.request_pending == self.request_pending
                && cache.tracked_cast == self.tracked_cast
                && cache.feedback == self.feedback
                && cache.pending_target == self.pending_target
        }) {
            return Ok(());
        }
        let mut owned_selection = selection
            .iter()
            .filter_map(|entity| EntityId::from_wire(entity.0))
            .filter(|&id| host.sim().owner(id) == Some(LOCAL_HOUSE));
        let ready_blueprint = frame
            .entities
            .iter()
            .filter(|entity| entity.house == LOCAL_HOUSE.0 && entity.blueprint_pending)
            .map(|entity| entity.handle)
            .min()
            .and_then(|handle| EntityId::from_wire(handle.0));
        let blueprint_page = self.sidebar.uses_blueprint_as_default_focus();
        let production_abilities = self.sidebar.entity_production_abilities();
        let focus = if blueprint_page {
            owned_selection
                .find(|&entity| host.sim().is_blueprint_pending(entity) == Some(true))
                .or(ready_blueprint)
        } else {
            let suitable = owned_selection.find(|&entity| {
                production_abilities.is_empty()
                    || host
                        .sim()
                        .template(entity)
                        .and_then(|template| host.rules().templates().get(template.0 as usize))
                        .is_some_and(|template| {
                            template
                                .abilities
                                .iter()
                                .any(|id| production_abilities.contains(id))
                        })
            });
            suitable.or_else(|| entity_factory_focus(host, frame, &production_abilities))
        };
        self.tracked = self.tracked.filter(|&(caster, ability)| {
            host.sim().owner(caster) == Some(LOCAL_HOUSE)
                && (self.request_pending
                    || host
                        .sim()
                        .observe_ability(LOCAL_HOUSE, caster, ability)
                        .is_ok_and(|view| view.busy && view.cast.is_some()))
        });
        if self.tracked.is_none() {
            self.request_pending = false;
        }
        self.tracked_cast = self.tracked.and_then(|(caster, ability)| {
            host.sim()
                .observe_ability(LOCAL_HOUSE, caster, ability)
                .ok()
                .and_then(|view| view.cast)
        });
        self.preview = self.preview.filter(|&id| {
            host.sim().is_blueprint_pending(id) == Some(true)
                && host.sim().owner(id) == Some(LOCAL_HOUSE)
        });
        let mut pending_by_template = BTreeMap::<u32, Vec<Handle>>::new();
        for entity in &frame.entities {
            if entity.house == LOCAL_HOUSE.0 && entity.blueprint_pending {
                pending_by_template
                    .entry(entity.template_id)
                    .or_default()
                    .push(entity.handle);
            }
        }
        for entities in pending_by_template.values_mut() {
            entities.sort_unstable();
        }
        let mut ready = Vec::new();
        let mut placement_budget = MAX_TACTICAL_CONDITION_WORK;
        for (ability, template) in self.sidebar.production_outputs() {
            let Some((button, placement)) = self.sidebar.placement_for(template as usize) else {
                continue;
            };
            for &entity in pending_by_template.get(&template).into_iter().flatten() {
                let Some(id) = EntityId::from_wire(entity.0) else {
                    continue;
                };
                let allowed = host
                    .sim()
                    .observe_ui_button(
                        LOCAL_HOUSE,
                        UiButtonContext::Entity(id),
                        button,
                        &mut placement_budget,
                    )
                    .is_ok_and(|view| view.visible && view.enabled);
                let idle = placement.is_none_or(|placement| {
                    host.sim()
                        .observe_ability(LOCAL_HOUSE, id, placement)
                        .is_ok_and(|view| {
                            view.phase == UiAbilityPhase::Idle && !view.busy && !view.suspended
                        })
                });
                if allowed && idle {
                    ready.push((ability, entity, placement));
                    break;
                }
            }
        }
        self.sidebar.set_ready_blueprints(ready);
        let mut candidates = house_casters(host, frame, &self.sidebar.house_abilities());
        if let Some((caster, ability)) = self.tracked
            && candidates.iter().any(|(_, id)| *id == ability.0)
            && host.sim().position(caster).is_some()
        {
            candidates.retain(|(_, id)| *id != ability.0);
            candidates.push((Handle(caster.to_wire()), ability.0));
        }
        let mut selected = Vec::new();
        for id in focus.into_iter().chain(self.tracked.map(|(id, _)| id)) {
            if !selected.contains(&id) {
                selected.push(id);
            }
        }
        for &(handle, _) in &candidates {
            if let Some(id) = EntityId::from_wire(handle.0)
                && !selected.contains(&id)
                && selected.len() < MAX_OBSERVED_SELECTION
            {
                selected.push(id);
            }
        }
        let request = self.sidebar.ui_request(LOCAL_HOUSE, &selected, focus)?;
        let packet = match host.ui_snapshot(&request) {
            Ok(packet) => packet,
            Err(UiObservationError::BudgetExceeded) => {
                if legacy_layout {
                    self.set_unavailable(host, viewport);
                } else {
                    self.active_observation = None;
                    self.target = self
                        .target
                        .filter(|target| target.is_current(host))
                        .or_else(|| {
                            let (caster, ability) = self.tracked?;
                            waiting_target_live(host, caster, ability)
                        });
                }
                self.cache_refresh(frame.frame, viewport, selection);
                return Ok(());
            }
            Err(error) => {
                return Err(io::Error::other(format!("sidebar observation: {error:?}")).into());
            }
        };
        self.target = waiting_target(
            host.rules(),
            &packet,
            self.tracked.map(|(id, _)| id).or(focus),
        );
        let pending = focus
            .filter(|&entity| host.sim().is_blueprint_pending(entity) == Some(true))
            .map(|entity| Handle(entity.to_wire()));
        if legacy_layout {
            let status = self.status(frame.frame, blueprint_page, ready_blueprint.is_some());
            self.layout = Some(self.sidebar.layout_with_hints(
                &packet,
                viewport,
                &candidates,
                pending.as_slice(),
                status,
            ));
        }
        self.active_observation = Some(canvas::GridObservation {
            panel: self.sidebar.active_panel(),
            request,
            packet,
            focus,
            candidates,
            pending: pending.as_slice().to_vec(),
        });
        self.cache_refresh(frame.frame, viewport, selection);
        Ok(())
    }

    fn cache_refresh(&mut self, frame: u64, viewport: [u32; 2], selection: &BTreeSet<Handle>) {
        self.cache = Some(SidebarCache {
            frame,
            viewport,
            selection: selection.clone(),
            preview: self.preview,
            target: self.target,
            tracked: self.tracked,
            request_pending: self.request_pending,
            tracked_cast: self.tracked_cast,
            feedback: self.feedback,
            pending_target: self.pending_target,
        });
    }

    #[cfg(test)]
    pub fn contains(&self, viewport: [u32; 2], point: [f32; 2]) -> bool {
        self.sidebar.contains(viewport, point)
    }

    pub fn enable_minimap(&mut self) {
        self.minimap_enabled = true;
        self.layout = None;
    }

    fn set_unavailable(&mut self, host: &SessionHost, viewport: [u32; 2]) {
        self.active_observation = None;
        self.layout = Some(
            self.sidebar
                .unavailable_layout(viewport, host.sim().frame()),
        );
        self.target = self
            .target
            .filter(|target| target.is_current(host))
            .or_else(|| {
                let (caster, ability) = self.tracked?;
                waiting_target_live(host, caster, ability)
            });
    }

    /// Whether any button declares this tactical action.
    pub fn has_tactical_ability(&self, role: TacticalAbility) -> bool {
        !self.sidebar.tactical_bindings(role).is_empty()
    }

    /// Select a configured tactical page. Unknown roles leave the page unchanged.
    pub fn select_tactical_tab(&mut self, tab: TacticalTab) -> bool {
        let previous = self.sidebar.active_panel();
        if !self.sidebar.select_tactical_tab(tab) {
            return false;
        }
        self.layout = None;
        self.preview = None;
        if self.sidebar.active_panel() != previous {
            self.cache = None;
            self.invalidate_canvas();
        }
        true
    }

    /// Resolve an entity-specific action using the same rule observations as the sidebar.
    /// Ambiguous simultaneously available mappings fail closed.
    pub fn tactical_ability(
        &mut self,
        host: &SessionHost,
        entity: EntityId,
        role: TacticalAbility,
    ) -> Option<Command> {
        let ability = self.available_tactical_ability(host, entity, role)?;
        self.ability_request(host, entity, ability)
    }

    pub fn can_tactical_ability(
        &self,
        host: &SessionHost,
        entity: EntityId,
        role: TacticalAbility,
    ) -> bool {
        self.available_tactical_ability(host, entity, role)
            .is_some_and(|ability| {
                !has_target_input(host.rules(), ability) || self.tracked.is_none()
            })
    }

    fn available_tactical_ability(
        &self,
        host: &SessionHost,
        entity: EntityId,
        role: TacticalAbility,
    ) -> Option<AbilityId> {
        if host.sim().owner(entity) != Some(LOCAL_HOUSE) || host.sim().position(entity).is_none() {
            return None;
        }
        let template = host.sim().template(entity)?;
        let mounted = &host.rules().templates().get(template.0 as usize)?.abilities;
        let mut condition_budget = MAX_TACTICAL_CONDITION_WORK;
        let mut production_budget = MAX_PRODUCTION_ADMISSION_WORK;
        let mut found = None;
        for (button, ability) in self.sidebar.tactical_bindings(role) {
            if !mounted.contains(&ability) {
                continue;
            }
            let view = host
                .sim()
                .observe_ui_button(
                    LOCAL_HOUSE,
                    UiButtonContext::Entity(entity),
                    button,
                    &mut condition_budget,
                )
                .ok()?;
            if !view.visible || !view.enabled {
                continue;
            }
            let def = host.rules().abilities.get(ability.0 as usize)?;
            let ready = if def.queue_manager.is_some() {
                host.sim()
                    .observe_production_admission(
                        LOCAL_HOUSE,
                        entity,
                        ability,
                        &mut production_budget,
                    )
                    .ok()?
            } else {
                let state = host
                    .sim()
                    .observe_ability(LOCAL_HOUSE, entity, ability)
                    .ok()?;
                state.phase == UiAbilityPhase::Idle && !state.busy && !state.suspended
            };
            if ready {
                if found.is_some_and(|existing| existing != ability) {
                    return None;
                }
                found = Some(ability);
            }
        }
        found
    }

    fn ability_request(
        &mut self,
        host: &SessionHost,
        caster: EntityId,
        ability: AbilityId,
    ) -> Option<Command> {
        if host.sim().owner(caster) != Some(LOCAL_HOUSE) {
            return None;
        }
        let template = host.sim().template(caster)?;
        if !host
            .rules()
            .templates()
            .get(template.0 as usize)?
            .abilities
            .contains(&ability)
        {
            return None;
        }
        let interactive = has_target_input(host.rules(), ability);
        if interactive && self.tracked.is_some() {
            return None;
        }
        self.preview = None;
        if interactive {
            self.clear_feedback();
            self.tracked = Some((caster, ability));
            self.request_pending = true;
        }
        Some(Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster,
            ability,
        })
    }

    #[cfg(test)]
    pub fn click(&mut self, point: [f32; 2], host: &SessionHost) -> Option<Command> {
        let command = self.sidebar.click(self.layout.as_ref()?, point);
        self.execute_action(command, host)
    }

    fn execute_action(&mut self, command: SidebarAction, host: &SessionHost) -> Option<Command> {
        match command {
            SidebarAction::ProductionHold { key, order, held } => {
                Some(Command::SetProductionHold {
                    house: LOCAL_HOUSE,
                    operation: production_operation(key, order)?,
                    held,
                })
            }
            SidebarAction::ProductionCancel { key, order } => Some(Command::CancelOperation {
                house: LOCAL_HOUSE,
                operation: production_operation(key, order)?,
            }),
            SidebarAction::CastHold { caster, cast, held } => Some(Command::SetProductionHold {
                house: LOCAL_HOUSE,
                operation: OperationId::EntityCast {
                    entity: EntityId::from_wire(caster.0)?,
                    cast: CastId(cast),
                },
                held,
            }),
            SidebarAction::CastCancel { caster, cast } => Some(Command::CancelOperation {
                house: LOCAL_HOUSE,
                operation: OperationId::EntityCast {
                    entity: EntityId::from_wire(caster.0)?,
                    cast: CastId(cast),
                },
            }),
            SidebarAction::RequestAbility { caster, ability } => {
                let caster = EntityId::from_wire(caster.0)?;
                self.ability_request(host, caster, ability)
            }
            SidebarAction::PreviewBlueprint { entity, ability } => {
                if self.target.is_some() || self.cast_active() {
                    return None;
                }
                let entity = EntityId::from_wire(entity.0)?;
                if host.sim().is_blueprint_pending(entity) == Some(true)
                    && host.sim().owner(entity) == Some(LOCAL_HOUSE)
                {
                    if let Some(ability) = ability {
                        let template = host.sim().template(entity)?;
                        if !host.rules().templates()[template.0 as usize]
                            .abilities
                            .contains(&ability)
                        {
                            return None;
                        }
                        self.preview = Some(entity);
                        self.tracked = Some((entity, ability));
                        self.request_pending = true;
                        return Some(Command::RequestAbility {
                            house: LOCAL_HOUSE,
                            caster: entity,
                            ability,
                        });
                    } else {
                        self.preview = (self.preview != Some(entity)).then_some(entity);
                    }
                }
                None
            }
            SidebarAction::PanelChanged => {
                self.layout = None;
                self.preview = None;
                self.cache = None;
                self.invalidate_canvas();
                None
            }
            SidebarAction::Consumed | SidebarAction::Ignored => None,
        }
    }

    #[cfg(test)]
    pub fn right_click(&self, point: [f32; 2]) -> Option<Command> {
        match self.sidebar.right_click(self.layout.as_ref()?, point) {
            SidebarAction::ProductionHold { key, order, held } => {
                Some(Command::SetProductionHold {
                    house: LOCAL_HOUSE,
                    operation: production_operation(key, order)?,
                    held,
                })
            }
            SidebarAction::ProductionCancel { key, order } => Some(Command::CancelOperation {
                house: LOCAL_HOUSE,
                operation: production_operation(key, order)?,
            }),
            SidebarAction::CastHold { caster, cast, held } => Some(Command::SetProductionHold {
                house: LOCAL_HOUSE,
                operation: OperationId::EntityCast {
                    entity: EntityId::from_wire(caster.0)?,
                    cast: CastId(cast),
                },
                held,
            }),
            SidebarAction::CastCancel { caster, cast } => Some(Command::CancelOperation {
                house: LOCAL_HOUSE,
                operation: OperationId::EntityCast {
                    entity: EntityId::from_wire(caster.0)?,
                    cast: CastId(cast),
                },
            }),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn click_batch(
        &mut self,
        point: [f32; 2],
        host: &SessionHost,
        shift: bool,
    ) -> Vec<Command> {
        let limit = self
            .layout
            .as_ref()
            .map_or(1, |layout| layout.batch_limit_at(point))
            .min(5);
        let Some(command) = self.click(point, host) else {
            return Vec::new();
        };
        Self::batch_command(host, command, shift, limit)
    }

    fn batch_command(
        host: &SessionHost,
        command: Command,
        shift: bool,
        limit: usize,
    ) -> Vec<Command> {
        let mut count = 1;
        if shift && let Command::RequestAbility { ability, .. } = command {
            let def = &host.rules().abilities[ability.0 as usize];
            if def.queue_manager.is_some() {
                count = limit;
                if let Some(cost) = def.cost {
                    let current = host
                        .sim()
                        .counter(engine_sim::ScopeTarget::House(LOCAL_HOUSE), cost.counter)
                        .unwrap_or(0);
                    let min = host.rules().counters()[cost.counter.0 as usize].min;
                    if cost.amount > 0 {
                        count = count.min(
                            (i128::from(current).saturating_sub(i128::from(min)).max(0)
                                / i128::from(cost.amount))
                            .min(5) as usize,
                        );
                    }
                }
            }
        }
        vec![command; count]
    }

    pub fn footprint(
        &self,
        host: &SessionHost,
        terrain: &TerrainIndex,
        anchor: Option<(i32, i32)>,
    ) -> Vec<PreviewCell> {
        let preview = self.preview.zip(anchor).and_then(|(entity, (x, y))| {
            host.sim()
                .preview_blueprint_at(LOCAL_HOUSE, entity, CellCoord { x, y })
                .ok()
        });
        let Some(preview) = preview else {
            return Vec::new();
        };
        preview
            .cells
            .into_iter()
            .map(|cell| PreviewCell {
                x: cell.cell.x,
                y: cell.cell.y,
                height: terrain.height(cell.cell.x, cell.cell.y),
                valid: cell.available,
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "window_sidebar/tests.rs"]
mod tests;
