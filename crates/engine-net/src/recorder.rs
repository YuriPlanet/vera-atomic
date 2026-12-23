// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded recording of caller-assembled on-map simulations.

use std::{io, sync::Arc};

use engine_map::StaticMap;
use engine_sim::{AbilityReceipts, Command, HouseSetup, InitialScene, Rules, Sim};

use crate::{InputLog, Replay, ReplayWorld, recording};

#[derive(Clone)]
pub struct Recorder {
    rules_fingerprint: u64,
    input: InputLog,
    world: ReplayWorld,
    bytes: u64,
    expected_frame: u64,
    expected_hash: u64,
}

impl Recorder {
    /// Check the current replay encoding limits without advancing the simulation.
    pub fn can_record(&self, commands: &[Command]) -> io::Result<bool> {
        Ok(self.input.frames.len() < recording::MAX_FRAMES
            && self.bytes + recording::frame_bytes(commands)? <= recording::MAX_BYTES)
    }
    pub fn new(
        rules: &Rules,
        map: Arc<StaticMap>,
        houses: Vec<HouseSetup>,
        setup: Vec<Command>,
    ) -> io::Result<Self> {
        Self::new_with_scene(rules, map, houses, InitialScene::default(), setup)
    }

    pub fn new_with_scene(
        rules: &Rules,
        map: Arc<StaticMap>,
        houses: Vec<HouseSetup>,
        scene: InitialScene,
        setup: Vec<Command>,
    ) -> io::Result<Self> {
        if houses.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "recording requires at least one house",
            ));
        }
        let bytes = recording::setup_bytes(houses.len(), &scene, &setup)?;
        // Independently reconstruct setup so a caller cannot silently record a
        // different world or an already-advanced simulation.
        let initial = Sim::try_start_on_map(
            rules.clone(),
            houses.clone(),
            Arc::clone(&map),
            &scene,
            &setup,
        )
        .map_err(|error| io::Error::other(format!("recording initialization: {error}")))?;
        Ok(Self {
            rules_fingerprint: rules.fingerprint(),
            input: InputLog {
                setup,
                frames: Vec::new(),
            },
            world: ReplayWorld {
                map_fingerprint: map.fingerprint(),
                houses,
                scene,
                expected: Vec::new(),
            },
            bytes,
            expected_frame: initial.frame(),
            expected_hash: initial.state_hash(),
        })
    }

    /// Record only a simulation matching setup and every previous recorded frame.
    /// A separately constructed simulation with identical logical state is accepted.
    /// Encoding and continuity are checked before advancing the simulation.
    pub fn step(&mut self, sim: &mut Sim, commands: &[Command]) -> io::Result<()> {
        self.step_inner::<false>(sim, commands).map(|_| ())
    }

    /// Record a frame and return all admitted operations in command order.
    pub fn step_with_ability_receipts(
        &mut self,
        sim: &mut Sim,
        commands: &[Command],
    ) -> io::Result<AbilityReceipts> {
        self.step_inner::<true>(sim, commands)
    }

    fn step_inner<const RECEIPT: bool>(
        &mut self,
        sim: &mut Sim,
        commands: &[Command],
    ) -> io::Result<AbilityReceipts> {
        if sim.frame() != self.expected_frame || sim.state_hash() != self.expected_hash {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "simulation does not match the recorded state",
            ));
        }
        if self.input.frames.len() == recording::MAX_FRAMES {
            return Err(io::Error::other("recording has reached its frame limit"));
        }
        let bytes = self.bytes + recording::frame_bytes(commands)?;
        if bytes > recording::MAX_BYTES {
            return Err(io::Error::other("recording has reached its byte limit"));
        }
        let receipt = if RECEIPT {
            sim.step_with_ability_receipts(commands)
                .map(|(_, receipt)| receipt)
        } else {
            sim.step(commands).map(|_| AbilityReceipts::default())
        }
        .map_err(|error| io::Error::other(format!("frame {}: {error:?}", sim.frame())))?;
        self.bytes = bytes;
        self.input.frames.push(commands.to_vec());
        self.expected_frame = sim.frame();
        self.expected_hash = sim.state_hash();
        self.world.expected.push(self.expected_hash);
        Ok(receipt)
    }

    pub fn finish(self) -> io::Result<Replay> {
        if self.input.frames.is_empty() {
            return Err(io::Error::other("no frames in recording"));
        }
        Ok(Replay {
            rules_fingerprint: self.rules_fingerprint,
            house_count: self.world.houses.len() as u32,
            input: self.input,
            world: Some(self.world),
        })
    }

    /// Copy the recorded prefix without interrupting subsequent recording.
    pub fn snapshot(&self) -> io::Result<Replay> {
        self.clone().finish()
    }
}
