//! Deterministic offline input recording and playback.

use std::sync::Arc;

use engine_map::StaticMap;
use engine_sim::{Command, HouseSetup, InitError, LegacyCommand, Rules, Sim, StepError};

pub use engine_sim::MAX_WAYPOINTS;
mod recorder;
pub use recorder::Recorder;
mod recording;
pub use recording::MAX_FRAMES as MAX_RECORDING_FRAMES;

#[cfg(test)]
mod m1_replay_tests;

/// A replay's setup is applied as one simulation frame before its recorded frames.
#[derive(Clone, Debug)]
pub struct Replay {
    rules_fingerprint: u64,
    house_count: u32,
    input: InputVersion,
    world: Option<ReplayWorld>,
}

#[derive(Clone, Debug)]
struct InputLog<C> {
    setup: Vec<C>,
    frames: Vec<Vec<C>>,
}

#[derive(Clone, Debug)]
enum InputVersion {
    Legacy(InputLog<LegacyCommand>),
    Opaque(InputLog<Command>),
}

#[derive(Clone, Debug)]
struct ReplayWorld {
    map_fingerprint: u64,
    houses: Vec<HouseSetup>,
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
    Diverged {
        frame: usize,
        expected: u64,
        actual: u64,
    },
    Initialization(InitError),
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
            input: InputVersion::Opaque(InputLog { setup, frames }),
            world: None,
        }
    }

    /// Run archived slot/generation inputs using the original hash encoding.
    pub fn new_legacy(
        rules: &Rules,
        house_count: u32,
        setup: Vec<LegacyCommand>,
        frames: Vec<Vec<LegacyCommand>>,
    ) -> Self {
        Self {
            rules_fingerprint: rules.fingerprint(),
            house_count,
            input: InputVersion::Legacy(InputLog { setup, frames }),
            world: None,
        }
    }

    pub fn frame_count(&self) -> usize {
        match &self.input {
            InputVersion::Legacy(input) => input.frames.len(),
            InputVersion::Opaque(input) => input.frames.len(),
        }
    }

    /// Access a current-format frame for editing or comparison by zero-based index.
    pub fn frame_commands_mut(&mut self, index: usize) -> Option<&mut Vec<Command>> {
        let InputVersion::Opaque(input) = &mut self.input else {
            return None;
        };
        input.frames.get_mut(index)
    }

    /// Run from a fresh simulation and return one hash per recorded frame.
    /// The setup itself advances the simulation but its hash is not returned.
    pub fn run(&self, rules: Rules) -> Result<Vec<u64>, ReplayError> {
        self.validate_rules(&rules)?;
        if self.world.is_some() {
            return Err(ReplayError::MapRequired);
        }
        let sim = Sim::try_new(rules, self.house_count).map_err(ReplayError::Initialization)?;
        self.apply_frames(sim, None, false)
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
        self.verify_map(rules, map, false)
    }

    /// Verify the recording using its format, then return the historical hash projection.
    /// Useful for comparing archived v1 baselines against equivalent new-format input.
    pub fn verify_legacy_hashes_on_map(
        &self,
        rules: Rules,
        map: Arc<StaticMap>,
    ) -> Result<Vec<u64>, ReplayError> {
        self.verify_map(rules, map, true)
    }

    fn verify_map(
        &self,
        rules: Rules,
        map: Arc<StaticMap>,
        legacy_output: bool,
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
        let sim = Sim::try_new_on_map(rules, world.houses.clone(), map)
            .map_err(ReplayError::Initialization)?;
        self.apply_frames(sim, Some(&world.expected), legacy_output)
    }

    fn apply_frames(
        &self,
        sim: Sim,
        expected: Option<&[u64]>,
        legacy_output: bool,
    ) -> Result<Vec<u64>, ReplayError> {
        match &self.input {
            InputVersion::Legacy(input) => input.apply(
                sim,
                expected,
                Sim::step_legacy,
                Sim::legacy_state_hash,
                false,
            ),
            InputVersion::Opaque(input) => {
                input.apply(sim, expected, Sim::step, Sim::state_hash, legacy_output)
            }
        }
    }
}

impl<C> InputLog<C> {
    fn apply(
        &self,
        mut sim: Sim,
        expected: Option<&[u64]>,
        step: impl Fn(&mut Sim, &[C]) -> Result<u64, StepError>,
        hash: impl Fn(&Sim) -> u64,
        legacy_output: bool,
    ) -> Result<Vec<u64>, ReplayError> {
        step(&mut sim, &self.setup).map_err(ReplayError::Setup)?;
        self.frames
            .iter()
            .enumerate()
            .map(|(index, commands)| {
                step(&mut sim, commands).map_err(|source| ReplayError::Frame {
                    frame: index + 1,
                    source,
                })?;
                let actual = hash(&sim);
                if let Some(expected) = expected
                    && expected[index] != actual
                {
                    return Err(ReplayError::Diverged {
                        frame: index + 1,
                        expected: expected[index],
                        actual,
                    });
                }
                Ok(if legacy_output {
                    sim.legacy_state_hash()
                } else {
                    actual
                })
            })
            .collect()
    }
}
