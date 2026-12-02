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
    sidebar::{Sidebar, SidebarAction, SidebarConfig, SidebarLayout},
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
    UiObservationError,
};

pub const LOCAL_HOUSE: HouseId = HouseId(0);
const MAX_LAYOUT_BYTES: usize = 1024 * 1024;
const MAX_OBSERVED_SELECTION: usize = 256;
const MAX_PRODUCTION_ADMISSION_WORK: usize = 16_384;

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
        })
    }

    pub fn refresh(
        &mut self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
    ) -> Result<(), Box<dyn Error>> {
        let focus = selection
            .iter()
            .filter_map(|entity| EntityId::from_wire(entity.0))
            .find(|&id| host.sim().owner(id) == Some(LOCAL_HOUSE));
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
        self.layout = Some(
            self.sidebar
                .layout(&packet, viewport, &candidates, pending.as_slice()),
        );
        Ok(())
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
    pub fn command_submitted(&mut self, command: &Command) {
        if let Command::RequestAbility {
            house,
            caster,
            ability,
        } = *command
            && house == LOCAL_HOUSE
            && self.tracked == Some((caster, ability))
        {
            self.request_pending = false;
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

    pub fn click(&mut self, point: [f32; 2], host: &SessionHost) -> Option<Command> {
        let command = self.sidebar.click(self.layout.as_ref()?, point);
        match command {
            SidebarAction::RequestAbility { caster, ability } => {
                let caster = EntityId::from_wire(caster.0)?;
                if host.sim().owner(caster) != Some(LOCAL_HOUSE) {
                    return None;
                }
                let template = host.sim().template(caster)?;
                let def = host.rules().templates().get(template.0 as usize)?;
                if !def.abilities.contains(&ability) {
                    return None;
                }
                let interactive = has_target_input(host.rules(), ability);
                if interactive && self.tracked.is_some() {
                    return None;
                }
                self.preview = None;
                if interactive {
                    self.tracked = Some((caster, ability));
                    self.request_pending = true;
                }
                Some(Command::RequestAbility {
                    house: LOCAL_HOUSE,
                    caster,
                    ability,
                })
            }
            SidebarAction::PreviewBlueprint { entity } => {
                if self.target.is_some() || self.cast_active() {
                    return None;
                }
                let entity = EntityId::from_wire(entity.0)?;
                if host.sim().is_blueprint_pending(entity) == Some(true)
                    && host.sim().owner(entity) == Some(LOCAL_HOUSE)
                {
                    self.preview = (self.preview != Some(entity)).then_some(entity);
                }
                None
            }
            SidebarAction::PanelChanged => {
                self.layout = None;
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
mod tests {
    use super::*;
    use crate::support::demo::{DemoSession, RuleLayerFile};
    use engine_client::sidebar::SidebarDraw;
    use engine_map::{StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_schema::{IniLayer, compile_layers};
    use engine_sim::{HouseSetup, Position};

    fn button(sidebar: &WindowSidebar, label: &str) -> [f32; 2] {
        sidebar
            .layout
            .as_ref()
            .unwrap()
            .draws
            .iter()
            .rev()
            .find_map(|draw| match draw {
                SidebarDraw::Text { origin, text, .. } if text.eq_ignore_ascii_case(label) => {
                    Some([origin[0] + 1.0, origin[1] + 1.0])
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing sidebar button label {label}"))
    }

    #[test]
    fn house_chooses_ready_caster_and_tracks_only_one_interactive_cast() {
        let overlay = include_str!("../../../tests/fixtures/sidebar-house.ini")
            .replace(
                "[Ability:MarkEntity]\nTriggerMode=Active",
                "[Ability:MarkEntity]\nTriggerMode=Active\nCooldown=100",
            )
            .replace(
                "CastSteps=PickEntity\n",
                "CastSteps=PickEntity,PickEntityAgain\n",
            )
            .replace("[Ability:BuildPlan]\nTriggerMode=Active", "[Ability:BuildPlan]\nTriggerMode=Active\nStartCondition=Cond_HasTag(Self,FactoryEligible)")
            + "\n[CastStep:PickEntityAgain]\nInput=Entity\nEffects=Eff_SetTag(Target,Marked,true)\n\
               [Tag:FactoryEligible]\n[Entity:ScoutReady]\nComponents=Transform,CommandQueue,Abilities,Counters,UiBindings\n\
               Abilities=BuildPlan,MarkEntity,MarkArea\nCounters=Stock\nUiBindings=StockBar\nTags=FactoryEligible\n";
        let compiled = compile_layers(&[
            IniLayer {
                name: "demo.ini",
                text: include_str!("demo.ini"),
            },
            IniLayer {
                name: "sidebar-house.ini",
                text: &overlay,
            },
        ])
        .unwrap();
        let scout = compiled.symbols.template("Scout").unwrap();
        let ready_scout = compiled.symbols.template("ScoutReady").unwrap();
        let mark = compiled.symbols.ability("MarkEntity").unwrap();
        let build = compiled.symbols.ability("BuildPlan").unwrap();
        let map = StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let spawn = |template, x| Command::Spawn {
            template,
            house: LOCAL_HOUSE,
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
            },
        };
        let mut host = SessionHost::new(
            map,
            compiled,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            vec![spawn(scout, 2), spawn(ready_scout, 4)],
        )
        .unwrap();
        let config = SidebarConfig::compile(
            "sidebar.ui.ini",
            include_str!("../../../tests/fixtures/sidebar-house.ui.ini"),
            host.rules(),
            host.symbols(),
        )
        .unwrap();
        let mut sidebar = WindowSidebar {
            sidebar: Sidebar::new(config),
            layout: None,
            preview: None,
            target: None,
            tracked: None,
            request_pending: false,
            tracked_cast: None,
        };
        let frame = host.snapshot();
        let mut handles: Vec<_> = frame.entities.iter().map(|e| e.handle).collect();
        handles.sort_unstable();
        assert_eq!(handles.len(), 2);
        let candidates = house_casters(&host, &frame, &[mark, build]);
        assert!(candidates.contains(&(handles[0], mark.0)));
        assert!(candidates.contains(&(handles[1], build.0)));
        let empty = BTreeSet::new();
        sidebar.refresh(&host, &frame, &empty, [800, 600]).unwrap();
        assert!(matches!(
            sidebar.click(button(&sidebar, "Build"), &host),
            Some(Command::RequestAbility { caster, ability, .. })
                if caster.to_wire() == handles[1].0 && ability == build
        ));
        let first = sidebar
            .click(button(&sidebar, "Mark Entity"), &host)
            .unwrap();
        assert!(sidebar.cast_active());
        assert_eq!(sidebar.cancel_pending_cast(), Some(first.clone()));
        assert!(!sidebar.cast_active());
        let first = sidebar
            .click(button(&sidebar, "Mark Entity"), &host)
            .unwrap();
        assert!(
            sidebar
                .click(button(&sidebar, "Mark Area"), &host)
                .is_none()
        );
        host.step(std::slice::from_ref(&first)).unwrap();
        sidebar.command_submitted(&first);
        sidebar
            .refresh(&host, &host.snapshot(), &empty, [800, 600])
            .unwrap();
        let target = sidebar.target.unwrap();
        assert!(target.is_current(&host));
        assert!(sidebar.cancel_cast().is_some());
        sidebar.target = None;
        sidebar.set_unavailable(&host, [800, 600]);
        assert_eq!(sidebar.target, Some(target));
        assert!(sidebar.contains([800, 600], [799.0, 95.0]));
        assert!(sidebar.click([799.0, 95.0], &host).is_none());
        sidebar
            .refresh(&host, &host.snapshot(), &empty, [800, 600])
            .unwrap();
        let selected = AbilityTarget::Entity(EntityId::from_wire(handles[0].0).unwrap());
        let mut queue = std::collections::VecDeque::new();
        crate::window_input::queue_target(&mut queue, target, selected);
        crate::window_input::queue_target(&mut queue, target, selected);
        assert_eq!(queue.len(), 1);
        let command = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
        host.step(&[command]).unwrap();
        assert!(!target.is_current(&host));
        sidebar
            .refresh(&host, &host.snapshot(), &empty, [800, 600])
            .unwrap();
        let next = sidebar.target.unwrap();
        assert_eq!(target.cast, next.cast);
        assert_ne!(target.stage, next.stage);
        assert!(next.is_current(&host));
        crate::window_input::queue_target(&mut queue, target, selected);
        assert!(queue.pop_front().unwrap().resolve(&host).unwrap().is_none());
        crate::window_input::queue_target(&mut queue, next, selected);
        crate::window_input::queue_cancel(&mut queue, next.cancel());
        crate::window_input::queue_cancel(&mut queue, next.cancel());
        assert_eq!(queue.len(), 1);
        queue.clear();
        crate::window_input::queue_target(&mut queue, next, selected);
        let command = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
        host.step(&[command]).unwrap();
        sidebar
            .refresh(&host, &host.snapshot(), &empty, [800, 600])
            .unwrap();
        assert!(!sidebar.cast_active());
        let candidates = house_casters(&host, &host.snapshot(), &[mark, build]);
        assert!(candidates.contains(&(handles[1], mark.0)));
        assert!(candidates.contains(&(handles[1], build.0)));
        let second = sidebar
            .click(button(&sidebar, "Mark Entity"), &host)
            .unwrap();
        assert!(
            matches!(second, Command::RequestAbility { caster, .. } if caster.to_wire() == handles[1].0)
        );
    }

    #[test]
    fn configured_hits_submit_trusted_production_and_targeting_then_preview_read_only() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let rules = RuleLayerFile::read(&fixtures.join("sidebar-house.ini")).unwrap();
        let cells = (0..24)
            .flat_map(|y| {
                (0..24).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect();
        let map = StaticMap::from_cells(cells).unwrap();
        let mut session = DemoSession::from_map_with_layer(map, 1, Some(&rules)).unwrap();
        let host = &mut session.host;
        let mut sidebar =
            WindowSidebar::load(&fixtures.join("sidebar-house.ui.ini"), host).unwrap();
        let viewport = [800, 600];
        let no_selection = BTreeSet::new();
        sidebar
            .refresh(host, &host.snapshot(), &no_selection, viewport)
            .unwrap();
        let build = sidebar.click(button(&sidebar, "Build"), host).unwrap();
        assert!(matches!(
            build,
            Command::RequestAbility {
                house: LOCAL_HOUSE,
                ..
            }
        ));
        host.step(&[build]).unwrap();
        let funds = host.symbols().counter("Funds").unwrap();
        assert_eq!(
            host.sim()
                .counter(engine_sim::ScopeTarget::House(LOCAL_HOUSE), funds),
            Some(90)
        );
        for _ in 0..32 {
            host.step(&[]).unwrap();
        }

        let show = host.snapshot();
        let unit = EntityId::from_wire(
            show.entities
                .iter()
                .find(|entity| !entity.blueprint_pending)
                .unwrap()
                .handle
                .0,
        )
        .unwrap();
        let plan = show
            .entities
            .iter()
            .find(|entity| entity.blueprint_pending)
            .unwrap()
            .handle;
        sidebar
            .refresh(host, &show, &no_selection, viewport)
            .unwrap();
        let cast = sidebar
            .click(button(&sidebar, "Mark Entity"), host)
            .unwrap();
        host.step(std::slice::from_ref(&cast)).unwrap();
        sidebar.command_submitted(&cast);
        sidebar
            .refresh(host, &host.snapshot(), &no_selection, viewport)
            .unwrap();
        let next = sidebar.target.unwrap();
        assert_eq!(next.input, CastInput::Entity);
        host.step(&[next.choose(AbilityTarget::Entity(unit))])
            .unwrap();
        let tag = host.symbols().tag("Marked").unwrap();
        assert!(
            host.sim()
                .has_tag(engine_sim::ScopeTarget::Entity(unit), tag)
        );

        let selection = BTreeSet::from([plan]);
        sidebar
            .refresh(host, &host.snapshot(), &selection, viewport)
            .unwrap();
        let hash = host.sim().state_hash();
        assert!(sidebar.click(button(&sidebar, "Preview"), host).is_none());
        sidebar
            .refresh(host, &host.snapshot(), &selection, viewport)
            .unwrap();
        assert!(sidebar.click(button(&sidebar, "Preview"), host).is_none());
        assert_eq!(sidebar.preview, EntityId::from_wire(plan.0));
        let terrain = TerrainIndex::new(host.terrain());
        let occupied = host.sim().position(unit).unwrap().cell_floor();
        let red = sidebar.footprint(host, &terrain, Some((occupied.x, occupied.y)));
        assert_eq!(red.len(), 2);
        assert!(red.iter().any(|cell| !cell.valid));
        let green = sidebar.footprint(host, &terrain, Some((2, 2)));
        assert_eq!(green.len(), 2);
        assert!(green.iter().all(|cell| cell.valid));
        assert_eq!(host.sim().state_hash(), hash);
    }
}
