// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve convention-based scenario files, with explicit overrides taking precedence.
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct ScenarioPaths {
    pub map: Option<PathBuf>,
    pub scene: Option<PathBuf>,
    pub rules: Option<PathBuf>,
    pub sidebar: Option<PathBuf>,
    pub visuals: Option<PathBuf>,
    pub audio: Option<PathBuf>,
    pub strings: Option<PathBuf>,
    pub ai: Option<PathBuf>,
    pub ui_layout: Option<PathBuf>,
    pub hotkeys: Option<PathBuf>,
    pub csf: Option<PathBuf>,
}

impl ScenarioPaths {
    pub fn resolve(supplied: &Path) -> io::Result<Self> {
        let dir = if supplied.components().count() == 1 {
            let bundled = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("scenarios")
                .join(supplied);
            if bundled.is_dir() {
                bundled
            } else {
                supplied.to_path_buf()
            }
        } else {
            supplied.to_path_buf()
        };
        if !dir.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("scenario directory not found: {}", dir.display()),
            ));
        }
        let optional = |name: &str| {
            let p = dir.join(name);
            p.is_file().then_some(p)
        };
        Ok(Self {
            map: Some(dir.join("yrsandbox.map")),
            scene: Some(dir.join("scene.ini")),
            rules: Some(dir.join("rules.ini")),
            sidebar: optional("sidebar.ini"),
            visuals: optional("visuals.ini"),
            audio: optional("audio.ini"),
            strings: optional("strings.ini"),
            ai: optional("ai.ini"),
            ui_layout: optional("ui-layout.ini"),
            hotkeys: optional("hotkeys.ini"),
            csf: None,
        })
    }
}

pub(crate) mod cli;
pub mod map;
pub mod scene;
pub use map::{
    load_retail_map_for_rules, load_retail_map_with_art_for_rules, load_scenario_map,
    load_scenario_map_for_rules, load_scenario_map_with_art, load_scenario_map_with_art_for_rules,
};
pub use scene::SceneFile;
