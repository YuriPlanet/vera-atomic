// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl DemoSession {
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

    pub fn record_scripted(&mut self, frames: usize) -> Result<Replay, Box<dyn Error>> {
        if frames == 0 || frames > MAX_RECORDING_FRAMES {
            return Err(io::Error::other("invalid frame count").into());
        }
        self.start_recording()?;
        for frame in 1..=frames {
            self.step(self.scripted_order(frame))?;
        }
        Ok(self.finish_recording()?)
    }

    pub fn verify(&self, replay: &Replay) -> Result<Vec<u64>, ReplayError> {
        replay.verify_on_map(self.rules.clone(), Arc::clone(&self.map))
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
