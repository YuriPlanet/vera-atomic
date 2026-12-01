//! Deterministic, in-memory offline replays. This crate does not provide networking.

use engine_sim::{Command, InitError, Rules, Sim, StepError};

mod demo;
pub use demo::{DemoProgress, DemoSession, Order};
pub use engine_sim::MAX_WAYPOINTS;

/// A replay's setup is applied as one simulation frame before its recorded frames.
#[derive(Clone, Debug)]
pub struct Replay {
    rules_fingerprint: u64,
    house_count: u32,
    setup: Vec<Command>,
    frames: Vec<Vec<Command>>,
}

/// Identifies where the replay failed. Recorded frame numbers start at one.
#[derive(Debug)]
pub enum ReplayError {
    RulesMismatch { expected: u64, actual: u64 },
    Initialization(InitError),
    Setup(StepError),
    Frame { frame: usize, source: StepError },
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
            setup,
            frames,
        }
    }

    /// Run from a fresh simulation and return one hash per recorded frame.
    /// The setup itself advances the simulation but its hash is not returned.
    pub fn run(&self, rules: Rules) -> Result<Vec<u64>, ReplayError> {
        let actual = rules.fingerprint();
        if actual != self.rules_fingerprint {
            return Err(ReplayError::RulesMismatch {
                expected: self.rules_fingerprint,
                actual,
            });
        }
        let mut sim = Sim::try_new(rules, self.house_count).map_err(ReplayError::Initialization)?;
        sim.step(&self.setup).map_err(ReplayError::Setup)?;
        self.frames
            .iter()
            .enumerate()
            .map(|(index, commands)| {
                sim.step(commands).map_err(|source| ReplayError::Frame {
                    frame: index + 1,
                    source,
                })?;
                Ok(sim.state_hash())
            })
            .collect()
    }
}
