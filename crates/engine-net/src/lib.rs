// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic offline input recording and playback.

use std::sync::Arc;

use engine_map::StaticMap;
use engine_sim::{
    Command, HouseSetup, InitError, InitialScene, Rules, SceneInitError, Sim, StepError,
};

pub use engine_sim::MAX_WAYPOINTS;
mod recorder;
pub use recorder::{RecordedSim, Recorder};
mod recording;
pub use recording::MAX_FRAMES as MAX_RECORDING_FRAMES;

#[cfg(test)]
mod recording_roundtrip_tests;

/// A replay's setup is applied as one simulation frame before its recorded frames.
#[derive(Clone, Debug)]
pub struct Replay {
    rules_fingerprint: u64,
    house_count: u32,
    input: InputLog,
    world: Option<ReplayWorld>,
}

#[derive(Clone, Debug)]
struct InputLog {
    setup: Vec<Command>,
    frames: Vec<Vec<Command>>,
}

#[derive(Clone, Debug)]
struct ReplayWorld {
    map_fingerprint: u64,
    houses: Vec<HouseSetup>,
    scene: InitialScene,
    expected: Vec<u64>,
}

/// Identifies where the replay failed. Recorded frame numbers start at one.
#[derive(Debug)]
pub enum ReplayError {
    RulesMismatch {
        expected: u64,
        actual: u64,
    },
    MapMismatch {
        expected: u64,
        actual: u64,
    },
    MapRequired,
    InvalidWorkers(usize),
    Diverged {
        frame: usize,
        expected: u64,
        actual: u64,
    },
    Initialization(InitError),
    SceneInitialization(SceneInitError),
    Setup(StepError),
    Frame {
        frame: usize,
        source: StepError,
    },
}

impl Replay {
    /// Capture a rules fingerprint, initial setup, and ordered input frames.
    pub fn new(
        rules: &Rules,
        house_count: u32,
        setup: Vec<Command>,
        frames: Vec<Vec<Command>>,
    ) -> Self {
        Self {
            rules_fingerprint: rules.fingerprint(),
            house_count,
            input: InputLog { setup, frames },
            world: None,
        }
    }

    /// Map identity recorded for on-map playback, if this is an on-map replay.
    pub fn map_fingerprint(&self) -> Option<u64> {
        self.world.as_ref().map(|world| world.map_fingerprint)
    }

    pub fn frame_count(&self) -> usize {
        self.input.frames.len()
    }

    /// Access a frame for editing or comparison by zero-based index.
    pub fn frame_commands_mut(&mut self, index: usize) -> Option<&mut Vec<Command>> {
        self.input.frames.get_mut(index)
    }

    /// Run from a fresh simulation and return one hash per recorded frame.
    /// The setup itself advances the simulation but its hash is not returned.
    pub fn run(&self, rules: Rules) -> Result<Vec<u64>, ReplayError> {
        self.validate_rules(&rules)?;
        if self.world.is_some() {
            return Err(ReplayError::MapRequired);
        }
        let sim = Sim::try_new(rules, self.house_count).map_err(ReplayError::Initialization)?;
        self.input.apply(sim, None)
    }

    fn validate_rules(&self, rules: &Rules) -> Result<(), ReplayError> {
        let actual = rules.fingerprint();
        if actual != self.rules_fingerprint {
            return Err(ReplayError::RulesMismatch {
                expected: self.rules_fingerprint,
                actual,
            });
        }
        Ok(())
    }

    pub fn verify_on_map(
        &self,
        rules: Rules,
        map: Arc<StaticMap>,
    ) -> Result<Vec<u64>, ReplayError> {
        self.verify_on_map_configured(rules, map, None)
    }

    /// Select runtime-only workers after setup and before recorded frames.
    pub fn verify_on_map_with_workers(
        &self,
        rules: Rules,
        map: Arc<StaticMap>,
        workers: usize,
    ) -> Result<Vec<u64>, ReplayError> {
        self.verify_on_map_configured(rules, map, Some(workers))
    }

    fn verify_on_map_configured(
        &self,
        rules: Rules,
        map: Arc<StaticMap>,
        workers: Option<usize>,
    ) -> Result<Vec<u64>, ReplayError> {
        self.validate_rules(&rules)?;
        let world = self.world.as_ref().ok_or(ReplayError::MapRequired)?;
        let actual = map.fingerprint();
        if actual != world.map_fingerprint {
            return Err(ReplayError::MapMismatch {
                expected: world.map_fingerprint,
                actual,
            });
        }
        let mut sim = Sim::try_start_on_map(
            rules,
            world.houses.clone(),
            map,
            &world.scene,
            &self.input.setup,
        )
        .map_err(ReplayError::SceneInitialization)?;
        if let Some(workers) = workers
            && !sim.set_simulation_workers(workers)
        {
            return Err(ReplayError::InvalidWorkers(workers));
        }
        self.input.apply_frames(sim, Some(&world.expected))
    }
}

impl InputLog {
    fn apply(&self, mut sim: Sim, expected: Option<&[u64]>) -> Result<Vec<u64>, ReplayError> {
        sim.step(&self.setup).map_err(ReplayError::Setup)?;
        self.apply_frames(sim, expected)
    }

    fn apply_frames(
        &self,
        mut sim: Sim,
        expected: Option<&[u64]>,
    ) -> Result<Vec<u64>, ReplayError> {
        self.frames
            .iter()
            .enumerate()
            .map(|(index, commands)| {
                sim.step(commands).map_err(|source| ReplayError::Frame {
                    frame: index + 1,
                    source,
                })?;
                let actual = sim.state_hash();
                if let Some(expected) = expected
                    && expected[index] != actual
                {
                    return Err(ReplayError::Diverged {
                        frame: index + 1,
                        expected: expected[index],
                        actual,
                    });
                }
                Ok(actual)
            })
            .collect()
    }
}
