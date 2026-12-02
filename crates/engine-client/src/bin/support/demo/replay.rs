// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl DemoSession {
    /// Record an explicitly assembled scene without inventing demo-script orders.
    pub fn record_empty(&mut self, frames: usize) -> Result<Replay, Box<dyn Error>> {
        if frames == 0 || frames > MAX_RECORDING_FRAMES {
            return Err(io::Error::other("invalid frame count").into());
        }
        self.host.start_recording()?;
        for _ in 0..frames {
            self.host.step(&[])?;
        }
        Ok(self.host.finish_recording()?)
    }

    pub fn record_scripted(&mut self, frames: usize) -> Result<Replay, Box<dyn Error>> {
        if frames == 0 || frames > MAX_RECORDING_FRAMES {
            return Err(io::Error::other("invalid frame count").into());
        }
        self.host.start_recording()?;
        for frame in 1..=frames {
            self.step(self.scripted_order(frame))?;
        }
        Ok(self.host.finish_recording()?)
    }

    pub fn verify_retail(
        root: &Path,
        archive: &str,
        entry: &str,
        replay: &Replay,
        layer: Option<&RuleLayerFile>,
    ) -> Result<Vec<u64>, Box<dyn Error>> {
        let imported = retail::load_retail_map(root, archive, entry)?;
        let rules = compile_demo_rules(layer)?.rules;
        replay
            .verify_on_map(rules, Arc::new(imported.map))
            .map_err(|error| io::Error::other(format!("{error:?}")).into())
    }
}
