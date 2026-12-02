// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl DemoSession {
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
    ) -> Result<Vec<u64>, Box<dyn Error>> {
        let imported = retail::load_retail_map(root, archive, entry)?;
        let rules = compile_ini("demo.ini", DEMO_RULES)
            .map_err(|errors| io::Error::other(format!("{errors:?}")))?
            .rules;
        replay
            .verify_on_map(rules, Arc::new(imported.map))
            .map_err(|error| io::Error::other(format!("{error:?}")).into())
    }
}
