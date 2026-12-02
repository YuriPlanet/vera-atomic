// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Application host for an assembled scenario, its observations and frame recording.

use std::{error::Error, io, sync::Arc};

use engine_map::StaticMap;
use engine_net::{Recorder, Replay, ReplayError};
use engine_render_proto::{Cell, TerrainPacket};
use engine_schema::{Compilation, Rules, Symbols};
use engine_sim::{Command, HouseSetup, Sim};

mod cues;
pub mod input;
mod snapshot;
pub mod ui;

pub struct SessionHost {
    sim: Sim,
    rules: Rules,
    symbols: Symbols,
    map: Arc<StaticMap>,
    houses: Vec<HouseSetup>,
    setup: Vec<Command>,
    terrain: TerrainPacket,
    input_templates: Vec<input::TemplateCapabilities>,
    capture: Option<Recorder>,
}

impl SessionHost {
    pub fn new(
        map: StaticMap,
        compilation: Compilation,
        houses: Vec<HouseSetup>,
        setup: Vec<Command>,
    ) -> io::Result<Self> {
        let map = Arc::new(map);
        let mut sim =
            Sim::try_new_on_map(compilation.rules.clone(), houses.clone(), Arc::clone(&map))
                .map_err(|error| io::Error::other(format!("initialization: {error}")))?;
        sim.step(&setup)
            .map_err(|error| io::Error::other(format!("setup: {error:?}")))?;
        let terrain = TerrainPacket {
            cells: map
                .cells()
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
            sim,
            rules: compilation.rules,
            symbols: compilation.symbols,
            map,
            houses,
            setup,
            terrain,
            input_templates,
            capture: None,
        })
    }

    pub fn sim(&self) -> &Sim {
        &self.sim
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    pub fn symbols(&self) -> &Symbols {
        &self.symbols
    }

    pub fn houses(&self) -> &[HouseSetup] {
        &self.houses
    }

    pub fn setup_commands(&self) -> &[Command] {
        &self.setup
    }

    pub fn terrain(&self) -> &TerrainPacket {
        &self.terrain
    }

    pub fn map(&self) -> &StaticMap {
        &self.map
    }

    pub fn step(&mut self, commands: &[Command]) -> Result<(), Box<dyn Error>> {
        if let Some(capture) = &mut self.capture {
            capture.step(&mut self.sim, commands)?;
        } else {
            self.sim.step(commands).map_err(|error| {
                io::Error::other(format!("frame {}: {error:?}", self.sim.frame()))
            })?;
        }
        Ok(())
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
        self.capture = Some(Recorder::new(
            &self.rules,
            Arc::clone(&self.map),
            self.houses.clone(),
            self.setup.clone(),
        )?);
        Ok(())
    }

    pub fn finish_recording(&mut self) -> io::Result<Replay> {
        self.capture
            .take()
            .ok_or_else(|| io::Error::other("no active recording"))?
            .finish()
    }

    pub fn verify(&self, replay: &Replay) -> Result<Vec<u64>, ReplayError> {
        replay.verify_on_map(self.rules.clone(), Arc::clone(&self.map))
    }
}
