// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io,
    io::Read,
    path::Path,
};

use engine_client::{
    session::SessionHost,
    sidebar::{Sidebar, SidebarAction, SidebarConfig, SidebarLayout, TacticalAbility, TacticalTab},
    sidebar_render::PreviewCell,
    terrain::TerrainIndex,
};
use engine_map::CellCoord;
use engine_render_proto::{
    Handle, RenderFramePacket,
    ui::{AbilityPhase, UiBindingPacket},
};
use engine_schema::{AbilityId, CastInput, Rules};
use engine_sim::{
    AbilityTarget, CastId, Command, EntityId, HouseId, OperationId, UiAbilityPhase,
    UiButtonContext, UiObservationError,
};

pub const LOCAL_HOUSE: HouseId = HouseId(0);
const MAX_LAYOUT_BYTES: usize = 1024 * 1024;
const MAX_OBSERVED_SELECTION: usize = 256;
const MAX_PRODUCTION_ADMISSION_WORK: usize = 16_384;
const MAX_TACTICAL_CONDITION_WORK: usize = 16_384;
const FEEDBACK_FRAMES: u64 = 50;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Feedback {
    TargetAccepted(AbilityTarget),
    TargetSubmitted(AbilityTarget),
    TargetProcessing(AbilityTarget),
    TargetRejected,
    TargetMissed,
    OrderRejected,
}

fn target_outcome(
    step: WaitingTarget,
    target: AbilityTarget,
    view: Option<engine_sim::UiAbility>,
) -> (Feedback, bool) {
    match view {
        Some(view) if view.cast == Some(step.cast) && view.stage == Some(step.stage) => {
            if view.phase == UiAbilityPhase::WaitingTarget {
                (Feedback::TargetRejected, false)
            } else {
                (Feedback::TargetProcessing(target), true)
            }
        }
        Some(view)
            if view.cast == Some(step.cast)
                && view.stage.is_some_and(|stage| stage > step.stage) =>
        {
            (Feedback::TargetAccepted(target), false)
        }
        _ => (Feedback::TargetSubmitted(target), false),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WaitingTarget {
    caster: EntityId,
    cast: CastId,
    ability: AbilityId,
    pub input: CastInput,
    pub stage: u16,
}

impl WaitingTarget {
    pub fn is_current(self, host: &SessionHost) -> bool {
        host.sim()
            .observe_ability(LOCAL_HOUSE, self.caster, self.ability)
            .is_ok_and(|view| {
                view.cast == Some(self.cast)
                    && view.stage == Some(self.stage)
                    && view.phase == UiAbilityPhase::WaitingTarget
                    && !view.suspended
            })
    }

    pub fn choose(self, target: AbilityTarget) -> Command {
        Command::SelectAbilityTarget {
            house: LOCAL_HOUSE,
            caster: self.caster,
            cast: self.cast,
            target,
        }
    }

    pub fn cancel(self) -> Command {
        Command::CancelOperation {
            house: LOCAL_HOUSE,
            operation: OperationId::EntityCast {
                entity: self.caster,
                cast: self.cast,
            },
        }
    }
}

pub struct WindowSidebar {
    sidebar: Sidebar,
    pub layout: Option<SidebarLayout>,
    pub preview: Option<EntityId>,
    pub target: Option<WaitingTarget>,
    tracked: Option<(EntityId, AbilityId)>,
    request_pending: bool,
    tracked_cast: Option<CastId>,
    feedback: Option<(u64, Feedback)>,
    pending_target: Option<(WaitingTarget, AbilityTarget)>,
}

impl WindowSidebar {
    pub fn load(path: &Path, host: &SessionHost) -> Result<Self, Box<dyn Error>> {
        let mut text = String::new();
        std::fs::File::open(path)?
            .take(MAX_LAYOUT_BYTES as u64 + 1)
            .read_to_string(&mut text)?;
        if text.len() > MAX_LAYOUT_BYTES {
            return Err(io::Error::other(format!(
                "sidebar configuration exceeds the size limit: {}",
                path.display()
            ))
            .into());
        }
        let config =
            SidebarConfig::compile(&path.to_string_lossy(), &text, host.rules(), host.symbols())?;
        Ok(Self {
            sidebar: Sidebar::new(config),
            layout: None,
            preview: None,
            target: None,
            tracked: None,
            request_pending: false,
            tracked_cast: None,
            feedback: None,
            pending_target: None,
        })
    }

    pub fn refresh(
        &mut self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
    ) -> Result<(), Box<dyn Error>> {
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
        let focus = if blueprint_page {
            owned_selection
                .find(|&entity| host.sim().is_blueprint_pending(entity) == Some(true))
                .or(ready_blueprint)
        } else {
            owned_selection.next()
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
        let candidates = house_casters(host, frame, &self.sidebar.house_abilities());
        let mut selected = Vec::new();
        for id in focus.into_iter().chain(self.tracked.map(|(id, _)| id)) {
            if !selected.contains(&id) {
                selected.push(id);
            }
        }
        for &(handle, ability) in &candidates {
            let production = host
                .rules()
                .abilities
                .get(ability as usize)
                .is_some_and(|def| def.queue_manager.is_some());
            if !production
                && let Some(id) = EntityId::from_wire(handle.0)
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
                self.set_unavailable(host, viewport);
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
        let status = self.status(frame.frame, blueprint_page, ready_blueprint.is_some());
        self.layout =
            Some(
                self.sidebar
                    .layout(&packet, viewport, &candidates, pending.as_slice(), status),
            );
        Ok(())
    }

    fn status(
        &self,
        frame: u64,
        blueprint_page: bool,
        blueprint_ready: bool,
    ) -> &'static [&'static str] {
        let feedback = self.feedback_at(frame);
        if self.preview.is_some() {
            return match feedback {
                Some(Feedback::TargetRejected) => {
                    &["TARGET REJECTED", "TRY ANOTHER CELL", "ESC TO CANCEL"]
                }
                Some(Feedback::TargetMissed) => {
                    &["NO CELL AT CURSOR", "CLICK A MAP CELL", "ESC TO CANCEL"]
                }
                _ => &["GREEN = AVAILABLE", "RED = BLOCKED", "ESC CLOSES PREVIEW"],
            };
        }
        if let Some(target) = self.target {
            return match (target.input, feedback) {
                (CastInput::Cell, Some(Feedback::TargetRejected)) => {
                    &["TARGET REJECTED", "TRY ANOTHER CELL", "ESC TO CANCEL"]
                }
                (CastInput::Entity, Some(Feedback::TargetRejected)) => {
                    &["TARGET REJECTED", "TRY ANOTHER ENTITY", "ESC TO CANCEL"]
                }
                (CastInput::Cell, Some(Feedback::TargetMissed)) => {
                    &["NO CELL AT CURSOR", "CLICK A MAP CELL", "ESC TO CANCEL"]
                }
                (CastInput::Entity, Some(Feedback::TargetMissed)) => {
                    &["NO TARGET AT CURSOR", "CLICK AN ENTITY", "ESC TO CANCEL"]
                }
                (CastInput::Cell, Some(Feedback::TargetAccepted(_))) => {
                    &["TARGET ACCEPTED", "CLICK NEXT MAP CELL", "ESC TO CANCEL"]
                }
                (CastInput::Entity, Some(Feedback::TargetAccepted(_))) => {
                    &["TARGET ACCEPTED", "CLICK NEXT ENTITY", "ESC TO CANCEL"]
                }
                (CastInput::Cell, _) => &["SELECT TARGET", "CLICK A MAP CELL", "ESC TO CANCEL"],
                (CastInput::Entity, _) => &["SELECT TARGET", "CLICK AN ENTITY", "ESC TO CANCEL"],
            };
        }
        match feedback {
            Some(Feedback::TargetAccepted(_)) => &["TARGET ACCEPTED"],
            Some(Feedback::TargetSubmitted(_)) => &["TARGET SUBMITTED"],
            Some(Feedback::TargetProcessing(_)) => &["TARGET PROCESSING"],
            Some(Feedback::TargetRejected) => &["TARGET REJECTED"],
            Some(Feedback::OrderRejected) => &["ORDER REJECTED"],
            _ if blueprint_ready && blueprint_page => &["BLUEPRINT READY", "CHOOSE PREVIEW"],
            _ if blueprint_ready && self.sidebar.has_blueprint_preview_page() => {
                &["BLUEPRINT READY", "OPEN PREVIEW TAB"]
            }
            _ if blueprint_ready => &["BLUEPRINT READY"],
            _ if blueprint_page => &["BUILD A BLUEPRINT FIRST"],
            _ => &[],
        }
    }

    fn feedback_at(&self, frame: u64) -> Option<Feedback> {
        self.feedback
            .filter(|&(until, _)| frame < until)
            .map(|(_, feedback)| feedback)
    }

    pub fn target_marker(&self, frame: u64) -> Option<Handle> {
        if self.preview.is_none()
            && let Some(
                Feedback::TargetAccepted(AbilityTarget::Entity(entity))
                | Feedback::TargetSubmitted(AbilityTarget::Entity(entity))
                | Feedback::TargetProcessing(AbilityTarget::Entity(entity)),
            ) = self.feedback_at(frame)
        {
            return Some(Handle(entity.to_wire()));
        }
        None
    }

    pub fn note_target_miss(&mut self, frame: u64) {
        self.feedback = Some((
            frame.saturating_add(FEEDBACK_FRAMES),
            Feedback::TargetMissed,
        ));
    }

    pub fn clear_feedback(&mut self) {
        self.feedback = None;
        self.pending_target = None;
    }

    pub fn contains(&self, viewport: [u32; 2], point: [f32; 2]) -> bool {
        self.sidebar.contains(viewport, point)
    }

    fn set_unavailable(&mut self, host: &SessionHost, viewport: [u32; 2]) {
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

    /// Release the pending submission guard only after the host has stepped it.
    pub fn command_submitted(
        &mut self,
        command: &Command,
        host: &SessionHost,
        mut rejected: bool,
    ) -> bool {
        if let Command::RequestAbility {
            house,
            caster,
            ability,
        } = *command
            && house == LOCAL_HOUSE
            && self.tracked == Some((caster, ability))
        {
            self.request_pending = false;
            self.tracked_cast = host
                .sim()
                .observe_ability(LOCAL_HOUSE, caster, ability)
                .ok()
                .and_then(|view| view.cast);
            rejected = self.tracked_cast.is_none();
            if rejected {
                self.tracked = None;
                self.target = None;
                if self.preview == Some(caster) {
                    self.preview = None;
                }
            }
        }
        let feedback = match command {
            _ if rejected => Feedback::OrderRejected,
            _ => return rejected,
        };
        self.feedback = Some((host.sim().frame().saturating_add(FEEDBACK_FRAMES), feedback));
        rejected
    }

    /// Track exactly the target command that actually passed the queue's current-step check.
    pub fn target_submitted(&mut self, step: WaitingTarget, target: AbilityTarget) {
        self.pending_target = Some((step, target));
    }

    /// Recheck after every simulation step until the same stage rejects, advances or ends.
    pub fn observe_target_submission(&mut self, host: &SessionHost) {
        let Some((step, target)) = self.pending_target else {
            return;
        };
        let view = host
            .sim()
            .observe_ability(LOCAL_HOUSE, step.caster, step.ability)
            .ok();
        let (feedback, pending) = target_outcome(step, target, view);
        self.feedback = Some((host.sim().frame().saturating_add(FEEDBACK_FRAMES), feedback));
        if !pending {
            self.pending_target = None;
        }
    }

    pub fn cast_active(&self) -> bool {
        self.tracked.is_some()
    }

    /// Release an unsubmitted interactive request so the host can remove it from its FIFO.
    pub fn cancel_pending_cast(&mut self) -> Option<Command> {
        if !self.request_pending {
            return None;
        }
        let (caster, ability) = self.tracked.take()?;
        self.request_pending = false;
        self.tracked_cast = None;
        self.target = None;
        Some(Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster,
            ability,
        })
    }

    /// Cancel the tracked cast even while charging or suspended.
    pub fn cancel_cast(&self) -> Option<Command> {
        let (caster, _) = self.tracked?;
        Some(Command::CancelOperation {
            house: LOCAL_HOUSE,
            operation: OperationId::EntityCast {
                entity: caster,
                cast: self.tracked_cast?,
            },
        })
    }

    pub fn scroll(&mut self, rows: i32) {
        if rows != 0 {
            self.sidebar.scroll(rows);
            self.layout = None;
        }
    }

    /// Whether any button declares this tactical action.
    pub fn has_tactical_ability(&self, role: TacticalAbility) -> bool {
        !self.sidebar.tactical_bindings(role).is_empty()
    }

    /// Select a configured tactical page. Unknown roles leave the page unchanged.
    pub fn select_tactical_tab(&mut self, tab: TacticalTab) -> bool {
        if !self.sidebar.select_tactical_tab(tab) {
            return false;
        }
        self.layout = None;
        self.preview = None;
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
        self.ability_request(host, entity, found?)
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

    pub fn click(&mut self, point: [f32; 2], host: &SessionHost) -> Option<Command> {
        let command = self.sidebar.click(self.layout.as_ref()?, point);
        match command {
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
                None
            }
            SidebarAction::Consumed | SidebarAction::Ignored => None,
        }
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

fn house_casters(
    host: &SessionHost,
    frame: &RenderFramePacket,
    abilities: &[AbilityId],
) -> Vec<(Handle, u32)> {
    if abilities.is_empty() {
        return Vec::new();
    }
    let rules = host.rules();
    let mut production_budget = MAX_PRODUCTION_ADMISSION_WORK;
    let mut casters: BTreeMap<_, Option<(bool, Handle)>> =
        abilities.iter().map(|id| (*id, None)).collect();
    for entity in &frame.entities {
        let Some(id) = EntityId::from_wire(entity.handle.0) else {
            continue;
        };
        if host.sim().owner(id) != Some(LOCAL_HOUSE) || host.sim().position(id).is_none() {
            continue;
        }
        if let Some(template) = host
            .sim()
            .template(id)
            .and_then(|id| rules.templates().get(id.0 as usize))
        {
            for ability in &template.abilities {
                let Some(caster) = casters.get_mut(ability) else {
                    continue;
                };
                if caster
                    .is_some_and(|(unavailable, current)| !unavailable && current <= entity.handle)
                {
                    continue;
                }
                let Some(def) = rules.abilities.get(ability.0 as usize) else {
                    continue;
                };
                let ready = if def.queue_manager.is_some() {
                    match host.sim().observe_production_admission(
                        LOCAL_HOUSE,
                        id,
                        *ability,
                        &mut production_budget,
                    ) {
                        Ok(true) => true,
                        Ok(false) | Err(_) => continue,
                    }
                } else {
                    let Ok(view) = host.sim().observe_ability(LOCAL_HOUSE, id, *ability) else {
                        continue;
                    };
                    view.phase == UiAbilityPhase::Idle && !view.busy && !view.suspended
                };
                let candidate = (!ready, entity.handle);
                if caster.is_none_or(|current| candidate < current) {
                    *caster = Some(candidate);
                }
            }
        }
    }
    casters
        .into_iter()
        .filter_map(|(ability, caster)| Some((caster?.1, ability.0)))
        .collect()
}

fn has_target_input(rules: &Rules, ability: AbilityId) -> bool {
    rules.abilities.get(ability.0 as usize).is_some_and(|def| {
        def.cast_steps.iter().any(|id| {
            rules
                .cast_steps
                .get(id.0 as usize)
                .is_some_and(|step| step.input.is_some())
        })
    })
}

fn waiting_target_live(
    host: &SessionHost,
    caster: EntityId,
    ability: AbilityId,
) -> Option<WaitingTarget> {
    let view = host
        .sim()
        .observe_ability(LOCAL_HOUSE, caster, ability)
        .ok()?;
    if view.phase != UiAbilityPhase::WaitingTarget || view.suspended {
        return None;
    }
    let stage = view.stage?;
    let def = host.rules().abilities.get(ability.0 as usize)?;
    let step = host
        .rules()
        .cast_steps
        .get(def.cast_steps.get(usize::from(stage))?.0 as usize)?;
    Some(WaitingTarget {
        caster,
        cast: view.cast?,
        ability,
        input: step.input?,
        stage,
    })
}

fn waiting_target(
    rules: &Rules,
    packet: &UiBindingPacket,
    selected: Option<EntityId>,
) -> Option<WaitingTarget> {
    let selected = selected?;
    packet
        .selected
        .iter()
        .filter(|entity| entity.entity.0 == selected.to_wire())
        .find_map(|entity| {
            let caster = EntityId::from_wire(entity.entity.0)?;
            entity.abilities.iter().find_map(|ability| {
                if ability.phase != AbilityPhase::WaitingTarget || ability.suspended {
                    return None;
                }
                let cast = CastId(ability.cast?);
                let definition = rules.abilities.get(ability.ability as usize)?;
                let stage = ability.stage?;
                let step_id = definition.cast_steps.get(usize::from(stage))?;
                let input = rules.cast_steps.get(step_id.0 as usize)?.input?;
                Some(WaitingTarget {
                    caster,
                    cast,
                    ability: AbilityId(ability.ability),
                    input,
                    stage,
                })
            })
        })
}

#[cfg(test)]
#[path = "window_sidebar/tests.rs"]
mod tests;
