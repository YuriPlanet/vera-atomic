// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Stage every changed configuration before replacing a running sandbox.
use super::*;
use crate::{
    ini,
    presentation::audio::{AudioConfig, AudioScheduler},
    session::SessionHost,
    sidebar::{MAX_STRING_INI_BYTES, StringTable},
    visuals::{VisualConfig, VisualError},
};
use engine_assets::{
    ArchiveSource,
    csf_file::{CsfFile, MAX_CSF_BYTES},
};
use engine_schema::{Rules, Symbols};
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};
use support::{
    scenario::SceneFile,
    session::{RetailPlan, RuleLayerFile, compile_demo_rules},
};

const MAX_VISUAL_BYTES: usize = 1024 * 1024;

#[derive(Default)]
pub(super) struct ConfigPaths {
    pub rules: Option<PathBuf>,
    pub presets: Vec<PathBuf>,
    pub sidebar: Option<PathBuf>,
    pub ui_layout: Option<PathBuf>,
    pub visuals: Option<PathBuf>,
    pub hotkeys: Option<PathBuf>,
    pub strings: Option<PathBuf>,
    pub csf: Option<PathBuf>,
    pub audio: Option<PathBuf>,
    pub ai: Option<PathBuf>,
}

#[derive(PartialEq, Eq)]
struct IniFile {
    name: String,
    text: String,
}

fn csf(path: &Path) -> io::Result<Arc<CsfFile>> {
    let read = || {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take((MAX_CSF_BYTES + 1) as u64)
            .read_to_end(&mut bytes)?;
        CsfFile::from_bytes(&bytes)
            .map(Arc::new)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    };
    read().map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
}

impl IniFile {
    fn read(path: Option<&Path>, limit: usize) -> io::Result<Option<Self>> {
        path.map(|path| {
            Ok(Self {
                name: path.display().to_string(),
                text: crate::ini::read(path, limit)?,
            })
        })
        .transpose()
    }

    fn locate_asset_error(&self, error: VisualError) -> VisualError {
        if error.line != 0 || error.section != "visual asset" {
            return error;
        }
        let mut section = "";
        for line in ini::lines(&self.text) {
            if let Some(name) = line.section() {
                section = name.trim();
            } else if let Some((field, value)) = line.pair()
                && (section.starts_with("Visual:")
                    || section.starts_with("OptionalVisual:")
                    || section.starts_with("Layer:"))
                && matches!(field.trim(), "Image" | "Palette" | "HVA" | "VPL")
                && value.trim().eq_ignore_ascii_case(&error.source)
            {
                return ini::diagnostic(
                    &self.name,
                    section,
                    line.number,
                    format!("{}={}: {}", field.trim(), error.source, error.message),
                );
            }
        }
        error
    }
}

#[derive(Default, PartialEq, Eq)]
pub(super) struct ConfigFiles {
    pub rules: Option<RuleLayerFile>,
    sidebar: Option<IniFile>,
    ui_layout: Option<IniFile>,
    visuals: Option<IniFile>,
    hotkeys: Option<IniFile>,
    strings: Option<IniFile>,
    csf: Option<Arc<CsfFile>>,
    audio: Option<IniFile>,
    ai: Option<IniFile>,
}

impl ConfigPaths {
    pub fn read(&self) -> io::Result<ConfigFiles> {
        if !self.presets.is_empty() && self.rules.is_none() {
            return Err(io::Error::other("--presets requires a rules INI"));
        }
        Ok(ConfigFiles {
            rules: self
                .rules
                .as_deref()
                .map(|path| RuleLayerFile::read_with_presets(path, &self.presets))
                .transpose()?,
            sidebar: IniFile::read(self.sidebar.as_deref(), sidebar::MAX_LAYOUT_BYTES)?,
            ui_layout: IniFile::read(self.ui_layout.as_deref(), sidebar::MAX_LAYOUT_BYTES)?,
            visuals: IniFile::read(self.visuals.as_deref(), MAX_VISUAL_BYTES)?,
            hotkeys: IniFile::read(self.hotkeys.as_deref(), Hotkeys::MAX_BYTES)?,
            strings: IniFile::read(self.strings.as_deref(), MAX_STRING_INI_BYTES)?,
            csf: self.csf.as_deref().map(csf).transpose()?,
            audio: IniFile::read(self.audio.as_deref(), AudioConfig::MAX_BYTES)?,
            ai: IniFile::read(self.ai.as_deref(), crate::session::ai::MAX_CONFIG_BYTES)?,
        })
    }

    pub fn apply_asset_csf(
        &self,
        files: &mut ConfigFiles,
        source: &impl ArchiveSource,
    ) -> Result<(), Box<dyn Error>> {
        if self.csf.is_none() {
            for name in ["ra2md.csf", "ra2.csf"] {
                if let Some(bytes) = source.read(name, MAX_CSF_BYTES)? {
                    files.csf = Some(Arc::new(CsfFile::from_bytes(&bytes)?));
                    break;
                }
            }
        }
        Ok(())
    }
}

impl ConfigFiles {
    pub fn canvas(
        &self,
        symbols: &Symbols,
    ) -> Result<crate::ui_canvas::CanvasConfig, ini::IniError> {
        let (source, text) = self.ui_layout.as_ref().map_or(
            (
                "ui-modern-default.ini",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/src/window/hud/ui-modern-default.ini"
                )),
            ),
            |file| (file.name.as_str(), file.text.as_str()),
        );
        crate::ui_canvas::CanvasConfig::compile(source, text, symbols)
    }
    pub fn ai(
        &self,
        host: &SessionHost,
        symbols: &Symbols,
    ) -> Result<Option<crate::session::ai::AiPlan>, ini::IniError> {
        self.ai
            .as_ref()
            .map(|file| {
                crate::session::ai::AiPlan::compile(
                    &file.name,
                    &file.text,
                    host.rules(),
                    symbols,
                    host.houses().len(),
                )
            })
            .transpose()
    }

    pub fn sidebar(
        &self,
        rules: &Rules,
        symbols: &Symbols,
        previous: Option<&WindowSidebar>,
    ) -> Result<Option<WindowSidebar>, Box<dyn Error>> {
        let strings = StringTable::compile(
            self.csf.clone(),
            self.strings
                .as_ref()
                .map(|file| (file.name.as_str(), file.text.as_str())),
        )?;
        Ok(self
            .sidebar
            .as_ref()
            .map(|file| {
                WindowSidebar::compile_with_strings(
                    &file.name, &file.text, rules, symbols, previous, &strings,
                )
            })
            .transpose()?)
    }

    #[cfg(test)]
    pub fn visual_config(
        &self,
        rules: &Rules,
        symbols: &Symbols,
    ) -> Result<Option<VisualConfig>, crate::ini::IniError> {
        self.visuals
            .as_ref()
            .map(|file| VisualConfig::compile(&file.name, &file.text, rules, symbols))
            .transpose()
    }

    pub fn visual_config_for_theater(
        &self,
        rules: &Rules,
        symbols: &Symbols,
        theater: Option<&str>,
    ) -> Result<Option<VisualConfig>, crate::ini::IniError> {
        self.visuals
            .as_ref()
            .map(|file| {
                VisualConfig::compile_for_theater(&file.name, &file.text, rules, symbols, theater)
            })
            .transpose()
    }

    pub fn hotkeys(&self) -> io::Result<Hotkeys> {
        self.hotkeys.as_ref().map_or_else(
            || Ok(Hotkeys::default()),
            |file| Hotkeys::parse(&file.name, &file.text),
        )
    }

    pub fn audio(
        &self,
        rules: &Rules,
        symbols: &Symbols,
    ) -> Result<Option<AudioConfig>, ini::IniError> {
        self.audio
            .as_ref()
            .map(|file| {
                let config = AudioConfig::compile(&file.name, &file.text, symbols)?;
                for (field, counter) in [
                    ("PowerCounter", config.power_counter()),
                    ("PowerDemandCounter", config.power_demand_counter()),
                ] {
                    if counter.is_some_and(|id| {
                        rules.counters()[id as usize].scope != engine_schema::Scope::House
                    }) {
                        let line = ini::lines(&file.text)
                            .find(|line| line.pair().is_some_and(|(key, _)| key.trim() == field))
                            .map_or(0, |line| line.number);
                        return Err(ini::diagnostic(
                            &file.name,
                            "Audio",
                            line,
                            format!("{field} requires a House counter"),
                        ));
                    }
                }
                Ok(config)
            })
            .transpose()
    }

    fn locate_asset_error(&self, error: VisualError) -> VisualError {
        match &self.visuals {
            Some(visuals) => visuals.locate_asset_error(error),
            None => error,
        }
    }
}

pub(super) struct SandboxReload {
    pub theater: Option<String>,
    pub paths: ConfigPaths,
    pub accepted: ConfigFiles,
    pub scene: Option<SceneFile>,
    pub count: usize,
    pub sources: Option<support::retail::RetailSources>,
    pub retail_plan: Option<std::sync::Arc<RetailPlan>>,
}

pub(super) struct ReloadNotice {
    pub text: String,
    pub failed: bool,
    pub expires: Option<Instant>,
}

struct CurrentSandbox<'a> {
    host: &'a SessionHost,
    terrain: Option<&'a crate::terrain::TerrainIndex>,
    frame: &'a RenderFramePacket,
    visuals: &'a SceneVisuals,
    sidebar: Option<&'a WindowSidebar>,
    audio: Option<&'a AudioConfig>,
    selected: &'a BTreeSet<Handle>,
    viewport: Option<[u32; 2]>,
    recording: bool,
}

struct RestartedSandbox {
    session: ScenarioSession,
    frame: RenderFramePacket,
}

struct PreparedReload {
    files: ConfigFiles,
    world: Option<RestartedSandbox>,
    symbols: Option<Symbols>,
    sidebar: Option<WindowSidebar>,
    visuals: Option<SceneVisuals>,
    hotkeys: Option<Hotkeys>,
    audio: Option<AudioScheduler>,
    message: &'static str,
}

struct BoxSource(Box<dyn ArchiveSource>);

impl ArchiveSource for BoxSource {
    fn read(
        &self,
        name: &str,
        max: usize,
    ) -> Result<Option<engine_assets::SharedBytes>, engine_assets::AssetError> {
        self.0.read(name, max)
    }
}

impl SandboxReload {
    fn prepare<S: ArchiveSource, C: ArchiveSource>(
        &self,
        files: ConfigFiles,
        current: CurrentSandbox<'_>,
        load_assets: impl Fn() -> Result<S, Box<dyn Error>>,
        load_cameos: impl Fn() -> Result<C, Box<dyn Error>>,
    ) -> Result<PreparedReload, Box<dyn Error>> {
        let mut world = None;
        let mut symbols = None;
        let ai_changed = files.ai != self.accepted.ai;
        if files.rules != self.accepted.rules || ai_changed {
            let compiled = compile_demo_rules(files.rules.as_ref())?;
            if compiled.rules.pathfinding.outside_playable_tag.is_some()
                && !current.host.shared_map().retains_outside_playable()
            {
                return Err(
                    "OutsidePlayableTag requires reopening the scenario to retain outside terrain"
                        .into(),
                );
            }
            if let Some(plan) = self.retail_plan.as_deref()
                && current.host.shared_map().retains_outside_playable()
            {
                let map = current.host.shared_map();
                let old = plan.outside_structure_cells(
                    current.host.rules(),
                    current.host.symbols(),
                    Some(&map),
                )?;
                let new =
                    plan.outside_structure_cells(&compiled.rules, &compiled.symbols, Some(&map))?;
                if old != new {
                    return Err("outside structure footprints changed; reopen the scenario".into());
                }
            }
            let next_symbols = compiled.symbols.iter();
            let old_symbols = current.host.symbols().iter();
            if !ai_changed
                && &compiled.rules == current.host.rules()
                && next_symbols.len() == old_symbols.len()
                && next_symbols.zip(old_symbols).all(|(next, old)| {
                    (next.kind, next.id, &next.name) == (old.kind, old.id, &old.name)
                })
            {
                symbols = Some(compiled.symbols);
            } else {
                let mut session = if let Some(plan) = &self.retail_plan {
                    let scene = self
                        .scene
                        .as_ref()
                        .ok_or("retail reload requires its initial scene")?;
                    ScenarioSession::from_retail_plan(
                        current.host.shared_map(),
                        plan.clone(),
                        compiled,
                        scene,
                    )?
                } else {
                    ScenarioSession::from_compiled(
                        current.host.shared_map(),
                        compiled,
                        self.count,
                        self.scene.as_ref(),
                    )?
                };
                let ai = files.ai(&session.host, session.host.symbols())?;
                session.host.configure_ai(ai)?;
                if current.recording {
                    if current.host.recording_is_persistent() {
                        session.host.start_persistent_recording()?;
                    } else {
                        session.host.start_recording()?;
                    }
                }
                session.host.enable_presentation();
                world = Some(RestartedSandbox {
                    frame: session.host.snapshot_for(LOCAL_HOUSE, None),
                    session,
                });
            }
        }
        let reset = world.is_some();
        let host = world
            .as_ref()
            .map_or(current.host, |next| &next.session.host);
        let names = symbols.as_ref().unwrap_or_else(|| host.symbols());
        let frame = world.as_ref().map_or(current.frame, |next| &next.frame);
        let mut sidebar = if reset
            || files.sidebar != self.accepted.sidebar
            || files.strings != self.accepted.strings
            || files.csf != self.accepted.csf
        {
            files.sidebar(host.rules(), names, current.sidebar.filter(|_| !reset))?
        } else {
            None
        };
        if let Some(sidebar) = &mut sidebar
            && sidebar.has_cameos()
        {
            if let Ok(source) = load_cameos() {
                sidebar.load_cameos(&source);
            } else if let Ok(source) = load_assets() {
                sidebar.load_cameos(&source);
            }
        }
        if let (Some(sidebar), Some(viewport)) = (&mut sidebar, current.viewport) {
            let empty = BTreeSet::new();
            sidebar.refresh_canvas(
                host,
                frame,
                if reset { &empty } else { current.selected },
                viewport,
            )?;
        }
        let visuals = if reset || files.visuals != self.accepted.visuals {
            let config =
                files.visual_config_for_theater(host.rules(), names, self.theater.as_deref())?;
            if let (Some(config), Some(plan)) = (&config, &self.retail_plan) {
                config.validate_damage_stages(&plan.damage_stages(names)?)?;
            }
            if reset || config.as_ref() != current.visuals.config() {
                let bounds = host.map().playable_bounds();
                let mut next = match config {
                    Some(config) => {
                        let source = load_assets()?;
                        SceneVisuals::load(config, &source, bounds)
                            .map_err(|error| files.locate_asset_error(error))?
                    }
                    None => SceneVisuals::new(bounds),
                };
                next.copy_map_overlays(current.visuals);
                if !reset {
                    next.copy_transients(current.visuals);
                }
                let alpha = next
                    .config()
                    .map_or_else(Vec::new, |config| config.marker_alphas());
                let cues = if reset {
                    frame.transient_fx.cues.as_slice()
                } else {
                    &[]
                };
                next.update_with_terrain(frame, cues, &alpha, current.terrain, Some(host))
                    .map_err(|error| files.locate_asset_error(error))?;
                Some(next)
            } else {
                None
            }
        } else {
            None
        };
        let hotkeys = (files.hotkeys != self.accepted.hotkeys)
            .then(|| files.hotkeys())
            .transpose()?;
        let audio = if reset || files.audio != self.accepted.audio {
            files
                .audio(host.rules(), names)?
                .filter(|config| reset || current.audio != Some(config))
                .map(AudioScheduler::new)
        } else {
            None
        };
        let message = if reset && current.recording {
            "Sandbox restarted from the initial scene. Recording starts fresh."
        } else if reset {
            "Sandbox restarted from the initial scene."
        } else if files == self.accepted {
            "No configuration changes."
        } else {
            "Configuration reloaded at the current frame."
        };
        Ok(PreparedReload {
            files,
            world,
            symbols,
            sidebar,
            visuals,
            hotkeys,
            audio,
            message,
        })
    }
}

fn stage_terrain_shadows(
    current: &support::retail::TerrainShadows,
    visuals: Option<&SceneVisuals>,
    host: &SessionHost,
    source: &impl ArchiveSource,
) -> Result<Option<support::retail::TerrainShadows>, VisualError> {
    visuals
        .map(|visuals| current.rebuild(host.map(), visuals.config(), source))
        .transpose()
}

impl App {
    pub(super) fn reload_sandbox(&mut self) {
        let result = self.try_reload();
        let (text, failed) = match result {
            Ok(message) => (message.to_owned(), false),
            Err(error) => (error.to_string(), true),
        };
        if failed {
            eprintln!("sandbox reload: {text}");
            self.shown_title = None;
            if let Some(gpu) = &self.gpu
                && let Some(first_line) = text.lines().next()
            {
                gpu.window
                    .set_title(&format!("F5 reload failed | {first_line}"));
            }
        }
        self.reload_notice = Some(ReloadNotice {
            text,
            failed,
            expires: (!failed).then(|| Instant::now() + Duration::from_secs(4)),
        });
    }

    fn try_reload(&mut self) -> Result<&'static str, Box<dyn Error>> {
        let reload = self.reload.as_ref().ok_or("no sandbox configuration")?;
        let source = reload
            .sources
            .as_ref()
            .ok_or("sandbox assets unavailable")?;
        let mut files = reload.paths.read()?;
        if reload.paths.csf.is_none() {
            reload
                .paths
                .apply_asset_csf(&mut files, &source.cameo_source()?)?;
        }
        let next = reload.prepare(
            files,
            CurrentSandbox {
                host: &self.session.host,
                terrain: Some(&self.terrain_index),
                frame: &self.frame,
                visuals: &self.visuals,
                sidebar: self.sidebar.as_ref(),
                audio: self.audio.as_ref().map(AudioScheduler::config),
                selected: &self.selected,
                viewport: self
                    .camera
                    .as_ref()
                    .map(|camera| camera.size.map(|value| value as u32)),
                recording: true,
            },
            || -> Result<BoxSource, Box<dyn Error>> { Ok(BoxSource(Box::new(source.clone()))) },
            || -> Result<BoxSource, Box<dyn Error>> {
                Ok(BoxSource(Box::new(source.cameo_source()?)))
            },
        )?;
        let next_host = next
            .world
            .as_ref()
            .map_or(&self.session.host, |world| &world.session.host);
        let terrain_shadows = stage_terrain_shadows(
            &self.terrain_shadows,
            next.visuals.as_ref(),
            next_host,
            source,
        )?;
        let canvas_config = next
            .files
            .canvas(next.symbols.as_ref().unwrap_or_else(|| next_host.symbols()))?;
        let candidate_sidebar = next.sidebar.as_ref().or_else(|| {
            next.world
                .is_none()
                .then_some(self.sidebar.as_ref())
                .flatten()
        });
        let panel_ids = candidate_sidebar.map(|sidebar| sidebar.panel_info());
        canvas_config.validate_context(next_host.rules(), panel_ids.as_deref())?;
        let canvas_assets = if crate::ui_canvas::assets::CanvasAssets::needs_assets(&canvas_config)
        {
            let source = source.cameo_source().ok();
            hud::assets::preload(
                &canvas_config,
                reload.paths.ui_layout.as_deref(),
                source.as_ref().map(|source| source as &dyn ArchiveSource),
            )
        } else {
            crate::ui_canvas::assets::CanvasAssets::default()
        };
        let viewport = self.camera.as_ref().map_or(self.window_size, |camera| {
            camera.size.map(|value| value.max(1.0) as u32)
        });
        let canvas = hud::CanvasState::prepared(
            canvas_config,
            canvas_assets,
            next_host,
            &self.selected,
            viewport,
            candidate_sidebar,
        )?;
        let mut audio_player = next.audio.as_ref().map(|audio| {
            audio::player(reload.paths.audio.as_deref(), Some(source), audio.config())
        });
        if let Some(player) = &mut audio_player {
            use crate::presentation::audio::AudioChannel;
            player.set_volume(
                AudioChannel::Effect,
                if self.overlay.fx_muted {
                    0
                } else {
                    self.overlay.fx
                },
            );
            player.set_volume(
                AudioChannel::Eva,
                if self.overlay.eva_muted {
                    0
                } else {
                    self.overlay.eva
                },
            );
            player.set_volume(
                AudioChannel::Music,
                if self.overlay.music_muted {
                    0
                } else {
                    self.overlay.music
                },
            );
            if let Some(audio) = &next.audio {
                player.start_music(audio.config());
            }
        }

        if let (Some(visuals), Some(gpu)) = (&next.visuals, &mut self.gpu) {
            gpu.replace_sprite_materials(&visuals.sprites)?;
        }
        self.clear_pointer_capture();
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.reset_canvas_configuration();
        }
        self.canvas = canvas;
        let reset = next.world.is_some();
        let relight = reset || next.visuals.is_some();
        self.canvas_cast.after_reload(reset);
        if let Some(world) = next.world {
            self.lighting.invalidate();
            self.session = world.session;
            self.frame = world.frame;
            self.previous_frame = self.frame.clone();
            self.presentation = Handoff::new(PRESENTATION_QUEUE_CAPACITY);
            self.selected.clear();
            self.formation_locks = Default::default();
            self.orders.clear();
            self.patrol = None;
            self.world_pressed = None;
            self.dragging_minimap = false;
            self.controls = Default::default();
            self.shake = Default::default();
            self.right_pressed = None;
            self.right_dragged = false;
            self.pan = None;
            self.target_mode = None;
            self.tactical_mode = None;
            self.groups = ControlGroups::default();
            self.last_group = None;
            self.order_rejected = false;
            self.ticks = 0;
            self.audio_started = 0;
            self.audio_dropped = 0;
            self.next_tick = Instant::now() + self.tick_period;
            self.next_redraw = Instant::now();
            self.reset_inspector();
        }
        if let Some(symbols) = next.symbols {
            self.session.host.replace_symbols(symbols);
            if let Some(inspector) = &mut self.inspector {
                inspector.update_symbols(self.session.host.symbols());
            }
        }
        if let Some(mut sidebar) = next.sidebar {
            sidebar.enable_minimap();
            self.sidebar = Some(sidebar);
            self.shown_title = None;
        }
        if let Some(visuals) = next.visuals {
            self.visual_alpha = visuals
                .config()
                .map_or_else(Vec::new, |config| config.marker_alphas());
            self.meter_colors = meter_colors(visuals.config());
            self.visuals = visuals;
        }
        if let Some(terrain_shadows) = terrain_shadows {
            self.terrain_shadows = terrain_shadows;
        }
        if relight {
            let ranges = self.lighting.reconfigure(
                self.visuals.config(),
                &self.frame,
                &mut self.terrain_geometry,
                self.session.host.terrain(),
            );
            if let Some(gpu) = &self.gpu {
                gpu.update_terrain_lighting(&self.terrain_geometry, &ranges);
            }
        }
        self.display_frame = self.frame.clone();
        self.display_sprites = self.visuals.sprites.clone();
        self.visuals.observe_cloak(&self.frame, &self.session.host);
        self.display_camera = None;
        if let Some(hotkeys) = next.hotkeys {
            self.hotkeys = hotkeys;
        }
        if let Some(audio) = next.audio {
            self.audio_player = audio_player;
            self.audio_feedback = Default::default();
            if reset {
                self.audio_feedback
                    .prime_initial(audio.config(), &self.frame);
            }
            self.audio = Some(audio);
        }
        if self.minimap.is_none() {
            let mut minimap = minimap::Minimap::new(self.session.host.terrain());
            minimap.set_rules(self.session.host.rules());
            self.minimap = Some(minimap);
        }
        if let Some(minimap) = &mut self.minimap {
            if reset {
                minimap.clear_pulses();
                minimap.set_rules(self.session.host.rules());
            }
            minimap.set_house_colors(self.visuals.config());
        }
        if let Some(reload) = &mut self.reload {
            reload.accepted = next.files;
        }
        Ok(next.message)
    }
}

#[cfg(test)]
mod discovery_tests;
#[cfg(test)]
mod fog_tests;
#[cfg(test)]
mod lighting_tests;
#[cfg(test)]
mod oil_tests;
#[cfg(test)]
mod shadow_tests;
#[cfg(test)]
mod source_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod outside_tests;
