// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl ScenarioSession {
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
        scene: Option<&crate::app::scenario::scene::SceneFile>,
    ) -> Result<Vec<u64>, Box<dyn Error>> {
        let (rules, map) = if let Some(scene) = scene {
            let config = scene
                .retail()
                .ok_or_else(|| io::Error::other("verify --scene requires [Retail]"))?;
            let imported =
                retail::load_retail_scene_map(root, archive, entry, &config.projection())?;
            let plan = RetailPlan::new(&imported, scene)?;
            let rules = compile_demo_rules_with_plan(layer, Some(&plan))?.rules;
            (rules, Arc::new(imported.map))
        } else {
            let imported = retail::load_retail_map(root, archive, entry)?;
            (compile_demo_rules(layer)?.rules, Arc::new(imported.map))
        };
        replay
            .verify_on_map(rules, map)
            .map_err(|error| io::Error::other(format!("{error:?}")).into())
    }
}
