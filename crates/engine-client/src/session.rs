// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Application host for an assembled scenario, its observations and frame recording.

use std::{error::Error, io, sync::Arc};

use engine_map::StaticMap;
use engine_net::{Recorder, Replay, ReplayError};
use engine_render_proto::{Cell, TerrainPacket};
use engine_schema::{Compilation, RuleKind, Rules, Symbols};
use engine_sim::{
    AbilityReceipts, Command, FrameObserver, HouseSetup, InitError, InitialScene,
    RuntimeUnsupported, SceneInitError, Sim,
};

pub mod ai;
pub mod audio_bank;
#[cfg(feature = "window")]
pub mod audio_output;
mod cues;
pub mod input;
mod inspection;
mod snapshot;
pub mod ui;

pub struct SessionHost {
    #[cfg(feature = "window")]
    pub(crate) presentation_identity: Arc<()>,
    sim: Sim,
    rules: Rules,
    symbols: Symbols,
    map: Arc<StaticMap>,
    houses: Vec<HouseSetup>,
    setup: Vec<Command>,
    initial_scene: InitialScene,
    terrain: TerrainPacket,
    input_templates: Vec<input::TemplateCapabilities>,
    capture: Option<Recorder>,
    persistent_capture: bool,
    capture_truncated: bool,
    controller: Option<ai::Controller>,
}

impl SessionHost {
    pub fn new(
        map: StaticMap,
        compilation: Compilation,
        houses: Vec<HouseSetup>,
        setup: Vec<Command>,
    ) -> io::Result<Self> {
        Self::new_shared(Arc::new(map), compilation, houses, setup)
    }

    pub fn new_shared(
        map: Arc<StaticMap>,
        compilation: Compilation,
        houses: Vec<HouseSetup>,
        setup: Vec<Command>,
    ) -> io::Result<Self> {
        Self::new_shared_with_scene(map, compilation, houses, InitialScene::default(), setup)
    }

    pub fn new_shared_with_scene(
        map: Arc<StaticMap>,
        compilation: Compilation,
        houses: Vec<HouseSetup>,
        initial_scene: InitialScene,
        setup: Vec<Command>,
    ) -> io::Result<Self> {
        let sim = Sim::try_start_on_map(
            compilation.rules.clone(),
            houses.clone(),
            Arc::clone(&map),
            &initial_scene,
            &setup,
        )
        .map_err(|error| match error {
            SceneInitError::Rules(error) => describe_initialization(error, &compilation.symbols),
            SceneInitError::Spawn { index, problem } if index < initial_scene.spawns.len() => {
                let id = initial_scene.spawns[index].template.0;
                let name = compilation
                    .symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::Entity && s.id == id)
                    .map(|s| s.name.as_str())
                    .unwrap_or("unbound");
                io::Error::other(format!(
                    "scene initialization: Spawn {index}, template {name} ({id}): {problem:?}"
                ))
            }
            other => io::Error::other(format!("scene initialization: {other:?}")),
        })?;
        let terrain = TerrainPacket {
            cells: map
                .cells()
                .filter(|(coord, _)| map.is_playable(*coord) == Some(true))
                .map(|(coord, terrain)| Cell {
                    x: coord.x,
                    y: coord.y,
                    height: terrain.height,
                    blocked: terrain.blocked,
                })
                .collect(),
        };
        let input_templates = input::template_capabilities(&compilation.rules);
        Ok(Self {
            #[cfg(feature = "window")]
            presentation_identity: Arc::new(()),
            sim,
            rules: compilation.rules,
            symbols: compilation.symbols,
            map,
            houses,
            setup,
            initial_scene,
            terrain,
            input_templates,
            capture: None,
            persistent_capture: false,
            capture_truncated: false,
            controller: None,
        })
    }

    pub fn sim(&self) -> &Sim {
        &self.sim
    }

    /// Configure the deterministic path-search pool for headless scale runs.
    pub(crate) fn set_pathfinding_workers(&mut self, workers: usize) -> bool {
        self.sim.set_pathfinding_workers(workers)
    }

    /// Configure read-only selection and path-search workers for headless scale runs.
    pub(crate) fn set_simulation_workers(&mut self, workers: usize) -> bool {
        self.sim.set_simulation_workers(workers)
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    pub fn symbols(&self) -> &Symbols {
        &self.symbols
    }

    /// Update source locations after recompiling an equivalent ruleset.
    pub fn replace_symbols(&mut self, symbols: Symbols) {
        self.symbols = symbols;
    }

    pub fn houses(&self) -> &[HouseSetup] {
        &self.houses
    }

    pub fn setup_commands(&self) -> &[Command] {
        &self.setup
    }

    /// Immutable scenario seeds, never current amounts or unseen state.
    #[cfg(feature = "window")]
    pub(crate) fn resource_origins(
        &self,
    ) -> impl Iterator<Item = (engine_map::CellCoord, u32)> + '_ {
        self.initial_scene
            .resources
            .iter()
            .filter(|r| r.amount > 0)
            .map(|r| (r.cell, r.resource.0))
    }

    pub fn terrain(&self) -> &TerrainPacket {
        &self.terrain
    }

    pub fn map(&self) -> &StaticMap {
        &self.map
    }

    pub fn shared_map(&self) -> Arc<StaticMap> {
        Arc::clone(&self.map)
    }

    pub fn configure_ai(&mut self, plan: Option<ai::AiPlan>) -> io::Result<()> {
        if self.sim.frame() != 1 {
            return Err(io::Error::other(
                "AI configuration requires an initialized scene before the first turn",
            ));
        }
        self.controller = match plan {
            Some(plan) => Some(
                ai::Controller::new(plan, &self.rules, self.houses.len()).ok_or_else(|| {
                    io::Error::other("AI plan does not match the session rules and houses")
                })?,
            ),
            None => None,
        };
        Ok(())
    }

    pub fn has_ai(&self) -> bool {
        self.controller.is_some()
    }

    pub fn ai_work(&self) -> ai::AiWork {
        self.controller
            .as_ref()
            .map_or_else(ai::AiWork::default, |ai| ai.work)
    }

    pub fn step(&mut self, commands: &[Command]) -> Result<(), Box<dyn Error>> {
        self.step_inner::<false>(commands, None).map(|_| ())
    }

    /// Measure phase boundaries through the normal session frame driver.
    /// Recording and observation cannot currently be enabled together.
    pub fn step_observed(
        &mut self,
        commands: &[Command],
        observer: &mut dyn FrameObserver,
    ) -> Result<(), Box<dyn Error>> {
        self.step_inner::<false>(commands, Some(observer))
            .map(|_| ())
    }

    /// Return admissions and rejections for the supplied commands, excluding AI input.
    pub fn step_with_ability_receipts(
        &mut self,
        commands: &[Command],
    ) -> Result<AbilityReceipts, Box<dyn Error>> {
        self.step_inner::<true>(commands, None)
    }

    fn step_inner<const RECEIPT: bool>(
        &mut self,
        commands: &[Command],
        observer: Option<&mut dyn FrameObserver>,
    ) -> Result<AbilityReceipts, Box<dyn Error>> {
        if observer.is_some() && self.capture.is_some() {
            return Err(
                io::Error::other("frame observation is unavailable while recording").into(),
            );
        }
        let human_commands = commands.len();
        let commands = match &mut self.controller {
            Some(ai) => ai.commands(commands, &self.sim, &self.rules, &self.map),
            None => commands,
        };
        if self.persistent_capture
            && !self.capture_truncated
            && let Some(capture) = &self.capture
            && !capture.can_record(commands)?
        {
            self.capture_truncated = true;
        }
        let mut receipt = if let Some(capture) = &mut self.capture
            && !self.capture_truncated
        {
            if RECEIPT && human_commands > 0 {
                capture.step_with_ability_receipts(&mut self.sim, commands)?
            } else {
                capture.step(&mut self.sim, commands)?;
                AbilityReceipts::default()
            }
        } else if let Some(observer) = observer {
            self.sim
                .step_observed(commands, observer)
                .map_err(|error| {
                    io::Error::other(format!("frame {}: {error:?}", self.sim.frame()))
                })?;
            AbilityReceipts::default()
        } else if RECEIPT && human_commands > 0 {
            self.sim
                .step_with_ability_receipts(commands)
                .map_err(|error| {
                    io::Error::other(format!("frame {}: {error:?}", self.sim.frame()))
                })?
                .1
        } else {
            self.sim.step(commands).map_err(|error| {
                io::Error::other(format!("frame {}: {error:?}", self.sim.frame()))
            })?;
            AbilityReceipts::default()
        };
        if let Some(ai) = &mut self.controller {
            ai.observe_committed_commands(&self.sim);
        }
        receipt.retain_prefix(human_commands);
        Ok(receipt)
    }

    pub fn scenario_fingerprints(&self) -> (u64, u64) {
        (self.rules.fingerprint(), self.map.fingerprint())
    }

    pub fn start_recording(&mut self) -> io::Result<()> {
        if self.sim.frame() != 1 || self.capture.is_some() {
            return Err(io::Error::other(
                "recording must start immediately after scenario setup",
            ));
        }
        self.capture = Some(Recorder::new_with_scene(
            &self.rules,
            Arc::clone(&self.map),
            self.houses.clone(),
            self.initial_scene.clone(),
            self.setup.clone(),
        )?);
        self.persistent_capture = false;
        self.capture_truncated = false;
        Ok(())
    }

    /// Start background recording, allowing play to continue if replay limits are reached.
    pub fn start_persistent_recording(&mut self) -> io::Result<()> {
        self.start_recording()?;
        self.persistent_capture = true;
        Ok(())
    }

    /// Preserve the active recording policy when a scenario is restarted.
    #[cfg(feature = "window")]
    pub(crate) fn recording_is_persistent(&self) -> bool {
        self.capture.is_some() && self.persistent_capture
    }

    pub fn finish_recording(&mut self) -> io::Result<Replay> {
        if self.capture_truncated {
            return Err(io::Error::other(
                "recording exceeded replay limits and no longer covers the current frame",
            ));
        }
        self.capture
            .take()
            .ok_or_else(|| io::Error::other("no active recording"))?
            .finish()
    }

    /// Copy the current recorded prefix while leaving the session running.
    pub fn snapshot_recording(&self) -> io::Result<Replay> {
        if self.capture_truncated {
            return Err(io::Error::other(
                "recording exceeded replay limits and no longer covers the current frame",
            ));
        }
        self.capture
            .as_ref()
            .ok_or_else(|| io::Error::other("no active recording"))?
            .snapshot()
    }

    pub fn verify(&self, replay: &Replay) -> Result<Vec<u64>, ReplayError> {
        replay.verify_on_map(self.rules.clone(), Arc::clone(&self.map))
    }
}

fn describe_initialization(error: InitError, symbols: &Symbols) -> io::Error {
    let text = error.to_string();
    if let Some(navigation) = error.navigation {
        let reference = match navigation {
            engine_sim::NavigationInitError::Span { index, .. } => {
                Some((RuleKind::SurfaceSpan, index))
            }
            engine_sim::NavigationInitError::Link { index, .. } => {
                Some((RuleKind::SurfaceLink, index))
            }
            _ => None,
        };
        if let Some((kind, index)) = reference
            && let Ok(id) = u32::try_from(index)
            && let Some(symbol) = symbols
                .iter()
                .find(|item| item.kind == kind && item.id == id)
        {
            let location = &symbol.location;
            return io::Error::other(format!(
                "{}:{} [{}] {text}",
                location.source, location.line, location.section
            ));
        }
        return io::Error::other(format!("simulation initialization: {text}"));
    }
    let lines = error
        .details
        .iter()
        .zip(text.lines())
        .map(|(detail, message)| {
            let subject = detail
                .referenced_event
                .map_or(detail.subject, RuntimeUnsupported::Event);
            let (kind, id) = match subject {
                RuntimeUnsupported::Pathfinding
                | RuntimeUnsupported::FogOfWar
                | RuntimeUnsupported::Diplomacy => {
                    return message.to_owned();
                }
                RuntimeUnsupported::Event(id) => (RuleKind::Event, id.0),
                RuntimeUnsupported::Counter(id) => (RuleKind::Counter, id.0),
                RuntimeUnsupported::Entity(id) => (RuleKind::Entity, id.0),
                RuntimeUnsupported::Ability(id) => (RuleKind::Ability, id.0),
                RuntimeUnsupported::Status(id) => (RuleKind::Status, id.0),
                RuntimeUnsupported::TileResource(id) => (RuleKind::TileResource, id.0),
                RuntimeUnsupported::CellPlacement(id) => (RuleKind::CellPlacement, id.0),
            };
            if let Some(symbol) = symbols
                .iter()
                .find(|item| item.kind == kind && item.id == id)
            {
                let location = &symbol.location;
                format!(
                    "{}:{} [{}] {}",
                    location.source, location.line, location.section, message
                )
            } else {
                message.to_owned()
            }
        });
    let mut lines = lines.take(16).collect::<Vec<_>>();
    if lines.is_empty() {
        return io::Error::other(format!("simulation initialization: {text}"));
    }
    if error.details.len() > lines.len() {
        lines.push(format!(
            "{} more initialization diagnostics",
            error.details.len() - lines.len()
        ));
    }
    io::Error::other(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_sim::{RuntimeUnsupportedDetail, RuntimeUnsupportedReason};

    #[test]
    fn navigation_initialization_diagnostic_identifies_authored_span() {
        let symbols = engine_schema::compile_ini(
            "surface.ini",
            "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=1,0\nHeight=2\nLandType=Clear\n",
        )
        .unwrap()
        .symbols;
        let error = InitError {
            navigation: Some(engine_sim::NavigationInitError::Span {
                index: 0,
                problem: engine_sim::NavigationProblem::OutsideMap,
            }),
            ..InitError::default()
        };
        let message = describe_initialization(error, &symbols).to_string();
        assert!(
            message.contains("surface.ini:1 [SurfaceSpan:Deck]"),
            "{message}"
        );
        assert!(message.contains("OutsideMap"), "{message}");
    }

    #[test]
    fn singleton_pathfinding_initialization_diagnostic_needs_no_symbol() {
        let symbols = engine_schema::compile_ini("empty.ini", "").unwrap().symbols;
        let subject = RuntimeUnsupported::Pathfinding;
        let error = InitError {
            unsupported_operations: vec![subject],
            details: vec![RuntimeUnsupportedDetail {
                subject,
                referenced_event: None,
                reason: RuntimeUnsupportedReason::Field("OrthogonalStepCost"),
            }],
            player_limit_exceeded: false,
            navigation: None,
        };
        assert_eq!(
            describe_initialization(error, &symbols).to_string(),
            "Pathfinding has unsupported OrthogonalStepCost"
        );
    }
}
