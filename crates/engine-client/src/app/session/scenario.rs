// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{Compilation, Diagnostic, RuleSources, vrules::PresetPack};

enum RuleInput {
    Ini(RuleSources),
    Runtime {
        bytes: Vec<u8>,
        compiled: Compilation,
    },
}

impl PartialEq for RuleInput {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ini(a), Self::Ini(b)) => a == b,
            (Self::Runtime { bytes: a, .. }, Self::Runtime { bytes: b, .. }) => a == b,
            _ => false,
        }
    }
}
impl Eq for RuleInput {}

#[derive(PartialEq, Eq)]
pub struct RuleLayerFile {
    input: RuleInput,
    presets: Vec<PresetPack>,
}

fn read_vrules(path: &Path) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    if file.metadata()?.len() > engine_schema::vrules::MAX_VRULES_BYTES as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: vrules file exceeds size limit", path.display()),
        ));
    }
    let mut bytes = Vec::new();
    file.take((engine_schema::vrules::MAX_VRULES_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > engine_schema::vrules::MAX_VRULES_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "vrules file exceeds size limit",
        ));
    }
    Ok(bytes)
}

fn is_vrules(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("vrules"))
}

impl RuleLayerFile {
    pub fn read(path: &Path) -> io::Result<Self> {
        Self::read_with_presets(path, &[])
    }

    pub fn read_with_presets(path: &Path, presets: &[std::path::PathBuf]) -> io::Result<Self> {
        let input = if is_vrules(path) {
            if !presets.is_empty() {
                return Err(io::Error::other(
                    "--presets cannot be combined with RuntimeRules",
                ));
            }
            let bytes = read_vrules(path)?;
            let compiled = engine_schema::vrules::read_runtime_rules(&bytes)
                .map_err(|error| io::Error::other(error.to_string()))?;
            RuleInput::Runtime { bytes, compiled }
        } else {
            RuleInput::Ini(RuleSources::read(path).map_err(rule_errors)?)
        };
        Ok(Self {
            input,
            presets: Self::read_presets(presets)?,
        })
    }

    pub(crate) fn read_presets(presets: &[std::path::PathBuf]) -> io::Result<Vec<PresetPack>> {
        use engine_schema::vrules::{compile_preset_library, read_preset_pack};
        let mut packed = Vec::with_capacity(presets.len());
        for preset in presets {
            let pack = if is_vrules(preset) {
                let bytes = read_vrules(preset)?;
                read_preset_pack(&bytes).map_err(|error| io::Error::other(error.to_string()))?
            } else {
                let sources = RuleSources::read(preset).map_err(rule_errors)?;
                let layers = sources.layers().collect::<Vec<_>>();
                compile_preset_library(&layers).map_err(rule_errors)?
            };
            packed.push(pack);
        }
        Ok(packed)
    }

    #[cfg(test)]
    pub fn new(name: String, text: String) -> Self {
        Self {
            input: RuleInput::Ini(RuleSources::inline(name, text)),
            presets: Vec::new(),
        }
    }
}

pub fn compile_scenario_rules(layer: Option<&RuleLayerFile>) -> io::Result<Compilation> {
    use engine_schema::vrules::compile_with_preset_packs;
    let Some(layer) = layer else {
        return compile_layers(&[IniLayer {
            name: "demo.ini",
            text: BASE_RULES,
        }])
        .map_err(rule_errors);
    };
    // An explicit input describes the entire ruleset, just like its binary export.
    let input = match &layer.input {
        RuleInput::Runtime { compiled, .. } => return Ok(compiled.clone()),
        RuleInput::Ini(input) => input,
    };
    let layers = input.layers().collect::<Vec<_>>();
    if !layer.presets.is_empty() {
        compile_with_preset_packs(&layer.presets, &layers).map_err(rule_errors)
    } else {
        compile_layers(&layers).map_err(rule_errors)
    }
}

fn rule_errors(errors: Vec<Diagnostic>) -> io::Error {
    let messages = errors.iter().take(16).map(|error| {
        format!(
            "{}:{} [{}] {}",
            error.source, error.line, error.section, error.message
        )
    });
    let mut messages = messages.collect::<Vec<_>>();
    if errors.len() > messages.len() {
        messages.push(format!(
            "{} more rule diagnostics",
            errors.len() - messages.len()
        ));
    }
    io::Error::other(messages.join("\n"))
}

impl ScenarioSession {
    /// Assemble exactly the houses and spawns declared in the application scene.
    pub fn from_map_with_scene(
        map: StaticMap,
        layer: Option<&RuleLayerFile>,
        scene: &crate::app::scenario::scene::SceneFile,
    ) -> Result<Self, Box<dyn Error>> {
        Self::from_compiled(
            Arc::new(map),
            compile_scenario_rules(layer)?,
            0,
            Some(scene),
        )
    }

    pub fn load_scene(
        root: &Path,
        archive: &str,
        entry: &str,
        layer: Option<&RuleLayerFile>,
        scene: &crate::app::scenario::scene::SceneFile,
    ) -> Result<Self, Box<dyn Error>> {
        let imported = crate::app::scenario::load_retail_map_for_rules(
            root,
            archive,
            entry,
            Some(scene),
            layer,
        )?;
        if scene.retail().is_some() {
            Self::from_retail_scene(imported, layer, scene)
        } else {
            Self::from_map_with_scene(imported.map, layer, scene)
        }
    }

    pub fn load(
        root: &Path,
        archive: &str,
        entry: &str,
        count: usize,
        layer: Option<&RuleLayerFile>,
    ) -> Result<Self, Box<dyn Error>> {
        let imported =
            crate::app::scenario::load_retail_map_for_rules(root, archive, entry, None, layer)?;
        Self::from_map_with_layer(imported.map, count, layer)
    }

    pub fn from_map(map: StaticMap, count: usize) -> Result<Self, Box<dyn Error>> {
        Self::from_map_with_layer(map, count, None)
    }

    pub fn from_map_with_layer(
        map: StaticMap,
        count: usize,
        layer: Option<&RuleLayerFile>,
    ) -> Result<Self, Box<dyn Error>> {
        Self::from_compiled(Arc::new(map), compile_scenario_rules(layer)?, count, None)
    }

    pub fn from_compiled(
        map: Arc<StaticMap>,
        compiled: Compilation,
        count: usize,
        scene: Option<&crate::app::scenario::scene::SceneFile>,
    ) -> Result<Self, Box<dyn Error>> {
        if let Some(scene) = scene {
            let map = scene.apply_terrain(map)?;
            let (houses, setup) = scene.assemble(&map, &compiled.symbols, &compiled.rules)?;
            return Ok(Self {
                host: SessionHost::new_shared(map, compiled, houses, setup)?,
                waypoints: [(0, 0); 3],
                #[cfg(feature = "window")]
                retail_plan: None,
            });
        }
        if count == 0 || count > MAX_ENTITIES {
            return Err(io::Error::other(format!("expected 1–{MAX_ENTITIES} entities")).into());
        }
        let template = compiled
            .symbols
            .template("Scout")
            .ok_or_else(|| io::Error::other("missing demo template"))?;
        let (cells, waypoints) = layout(&map, count)?;
        let setup: Vec<_> = cells
            .into_iter()
            .map(|cell| Command::Spawn {
                template,
                house: HouseId(0),
                position: Position {
                    x: center_coordinate(cell.x),
                    y: center_coordinate(cell.y),
                },
            })
            .collect();
        let houses = vec![HouseSetup {
            side: 0,
            alliance: 0,
        }];
        Ok(Self {
            host: SessionHost::new_shared(map, compiled, houses, setup)?,
            waypoints,
            #[cfg(feature = "window")]
            retail_plan: None,
        })
    }

    /// Assemble a deliberately minimal, multi-house scene from a launch config.
    pub fn from_match(
        map: StaticMap,
        config: &crate::app::cncnet::MatchConfig,
        bytes: &[u8],
    ) -> Result<Self, Box<dyn Error>> {
        Self::from_match_parts(map, config, &crate::app::cncnet::map::extract(bytes)?)
    }
    pub(crate) fn from_match_parts(
        map: StaticMap,
        config: &crate::app::cncnet::MatchConfig,
        parts: &crate::app::cncnet::map::MapParts,
    ) -> Result<Self, Box<dyn Error>> {
        parts.validate_room(config)?;
        let compiled = compile_layers(&[
            IniLayer {
                name: "demo.ini",
                text: BASE_RULES,
            },
            IniLayer {
                name: "spawnmap.ini",
                text: &parts.typed_layer,
            },
        ])
        .map_err(|errors| io::Error::other(format!("spawnmap rules: {errors:?}")))?;
        let template = compiled
            .symbols
            .template("Scout")
            .ok_or_else(|| io::Error::other("missing Scout template"))?;
        let starts = parts.starting_cells(config, |cell| {
            map.is_playable(cell) == Some(true)
                && map.cell(cell).is_some_and(|t| t.allows_surface(1))
        })?;
        let mut setup = Vec::new();
        let mut houses = Vec::new();
        for (player, cell) in config.players.iter().zip(&starts) {
            houses.push(HouseSetup {
                side: player.side,
                alliance: player.team.map_or(32 + player.slot as u32, |v| v as u32),
            });
            setup.push(Command::Spawn {
                template,
                house: HouseId((houses.len() - 1) as u32),
                position: Position {
                    x: center_coordinate(cell.x),
                    y: center_coordinate(cell.y),
                },
            });
        }
        let local_start = starts
            .first()
            .ok_or_else(|| io::Error::other("match has no local player"))?;
        let host = SessionHost::new(map, compiled, houses, setup)?;
        config.validate_diplomacy(&host, None)?;
        Ok(Self {
            host,
            waypoints: [(local_start.x, local_start.y); 3],
            #[cfg(feature = "window")]
            retail_plan: None,
        })
    }
}
