// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Launch boundary for the CnCNet local client. No transport is admitted here.
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    pub slot: usize,
    pub side: u32,
    pub color: u32,
    pub start: Option<usize>,
    pub team: Option<usize>,
    pub ai: Option<u8>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct MatchConfig {
    pub scenario: PathBuf,
    pub players: Vec<Player>,
    pub seed: u32,
    pub credits: u32,
    pub speed: u8,
    pub unit_count: u32,
    pub video: [u32; 2],
    pub audio: [f32; 3],
    pub switches: Vec<(String, bool)>,
    pub unconsumed: Vec<String>,
}
type Sections = BTreeMap<String, BTreeMap<String, String>>;
fn error(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}
fn ini(text: &str, source: &str) -> io::Result<Sections> {
    let mut sections = Sections::new();
    let mut current = String::new();
    for entry in engine_schema::ini_text::lines(text.trim_start_matches('\u{feff}')) {
        let line = entry.content;
        let i = entry.number - 1;
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            let name = entry
                .section()
                .ok_or_else(|| error(format!("{source}:{}: invalid section", i + 1)))?
                .trim()
                .to_ascii_lowercase();
            if name.is_empty() {
                return Err(error(format!("{source}:{}: empty section", i + 1)));
            }
            sections.entry(name.clone()).or_default();
            current = name;
        } else {
            let (key, value) = entry
                .pair()
                .ok_or_else(|| error(format!("{source}:{}: expected key=value", i + 1)))?;
            let key = key.trim().to_ascii_lowercase();
            let section = sections
                .get_mut(&current)
                .ok_or_else(|| error(format!("{source}:{}: key outside section", i + 1)))?;
            if key.is_empty() {
                return Err(error(format!("{source}:{}: empty key", i + 1)));
            }
            section.insert(key, value.trim().to_owned());
        }
    }
    Ok(sections)
}
fn get<'a>(s: &'a Sections, section: &str, key: &str) -> Option<&'a str> {
    s.get(section)?.get(key).map(String::as_str)
}
fn number(
    s: &Sections,
    section: &str,
    key: &str,
    default: i64,
    min: i64,
    max: i64,
) -> io::Result<i64> {
    let n = get(s, section, key)
        .map(str::parse::<i64>)
        .transpose()
        .map_err(|_| error(format!("[{section}] {key}: invalid integer")))?
        .unwrap_or(default);
    if !(min..=max).contains(&n) {
        return Err(error(format!("[{section}] {key}: expected {min}..={max}")));
    }
    Ok(n)
}
fn flag(s: &Sections, section: &str, key: &str, default: bool) -> io::Result<bool> {
    match get(s, section, key).map(str::to_ascii_lowercase).as_deref() {
        None => Ok(default),
        Some("yes" | "true" | "1") => Ok(true),
        Some("no" | "false" | "0") => Ok(false),
        _ => Err(error(format!("[{section}] {key}: invalid boolean"))),
    }
}
fn bounded_read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(error(format!("{} exceeds size limit", path.display())));
    }
    Ok(bytes)
}
pub fn read(directory: &Path) -> io::Result<(MatchConfig, Vec<u8>)> {
    let (config, _, map) = read_spawn_inputs(directory)?;
    Ok((config, map))
}

/// Capture the exact launcher inputs before parsing for diagnostics and replay bundles.
pub fn read_spawn_inputs(directory: &Path) -> io::Result<(MatchConfig, Vec<u8>, Vec<u8>)> {
    let launch = bounded_read(&directory.join("spawn.ini"), 1024 * 1024)?;
    let settings_path = directory.join("RA2MD.INI");
    let video = match bounded_read(&settings_path, 1024 * 1024) {
        Ok(v) => v,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let config = parse(
        &String::from_utf8_lossy(&launch),
        &String::from_utf8_lossy(&video),
    )?;
    let launch_dir = directory.canonicalize()?;
    let map_path = launch_dir.join(&config.scenario).canonicalize()?;
    if map_path.parent() != Some(launch_dir.as_path()) {
        return Err(error("[Settings] Scenario must resolve beside spawn.ini"));
    }
    let map = bounded_read(&map_path, 16 * 1024 * 1024)?;
    Ok((config, launch, map))
}
pub fn parse(launch: &str, preferences: &str) -> io::Result<MatchConfig> {
    let s = ini(launch, "spawn.ini")?;
    if !s.contains_key("settings") {
        return Err(error("spawn.ini: missing [Settings]"));
    }
    if number(&s, "settings", "playercount", 1, 1, 32)? != 1
        || s.keys()
            .any(|s| s == "tunnel" || s == "relay" || s.starts_with("other"))
    {
        return Err(error("network launches require CnCNet L2"));
    }
    if get(&s, "settings", "campaignid").is_some()
        || (flag(&s, "settings", "issingleplayer", false)?
            && ["difficultymodehuman", "difficultymodecomputer"]
                .iter()
                .any(|key| get(&s, "settings", key).is_some()))
    {
        return Err(error(
            "campaign launches are not supported by this skirmish entry",
        ));
    }
    for key in ["forcemultiplayer", "loadsavegame", "isspectator", "ra2mode"] {
        if flag(&s, "settings", key, false)? {
            return Err(error(format!(
                "[Settings] {key} is not supported by this scene baseline"
            )));
        }
    }
    if let Some(rows) = s.get("isspectator") {
        for key in rows.keys() {
            if !key.starts_with("multi") {
                continue;
            }
            let slot = key
                .strip_prefix("multi")
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|v| (1..=32).contains(v))
                .ok_or_else(|| error(format!("[IsSpectator] invalid slot {key}")))?;
            if key != &format!("multi{slot}") {
                return Err(error(format!("[IsSpectator] noncanonical slot {key}")));
            }
            if flag(&s, "isspectator", key, false)? {
                return Err(error(format!(
                    "[IsSpectator] {key}: spectator launches are unsupported"
                )));
            }
        }
    }
    let raw = get(&s, "settings", "scenario").unwrap_or("spawnmap.ini");
    let scenario = PathBuf::from(raw);
    if raw.contains([':', '/', '\\'])
        || scenario.components().count() != 1
        || !matches!(scenario.components().next(), Some(Component::Normal(_)))
    {
        return Err(error(
            "[Settings] Scenario must name a file beside spawn.ini",
        ));
    }
    let ai_count = number(&s, "settings", "aiplayers", 0, 0, 31)? as usize;
    let mut players = vec![Player {
        slot: 0,
        side: number(&s, "settings", "side", 0, 0, u32::MAX as i64)? as u32,
        color: number(&s, "settings", "color", 0, 0, 30)? as u32,
        start: None,
        team: None,
        ai: None,
    }];
    for (section, rows) in &s {
        if [
            "househandicaps",
            "housecountries",
            "housecolors",
            "spawnlocations",
            "houseteams",
        ]
        .contains(&section.as_str())
        {
            for key in rows.keys() {
                if !key.starts_with("multi") {
                    continue;
                }
                let slot = key
                    .strip_prefix("multi")
                    .and_then(|v| v.parse::<usize>().ok())
                    .filter(|v| (1..=32).contains(v))
                    .ok_or_else(|| error(format!("[{section}] invalid slot {key}")))?;
                if key != &format!("multi{slot}") {
                    return Err(error(format!("[{section}] noncanonical slot {key}")));
                }
                if slot == 1
                    && section == "househandicaps"
                    && number(&s, section, key, -1, -1, 2)? >= 0
                {
                    return Err(error("AI slot conflicts with local player"));
                }
            }
        }
    }
    for slot in 1..32 {
        let key = format!("multi{}", slot + 1);
        let ai = number(&s, "househandicaps", &key, -1, -1, 2)?;
        if ai >= 0 {
            players.push(Player {
                slot,
                side: number(&s, "housecountries", &key, 0, 0, u32::MAX as i64)? as u32,
                color: number(&s, "housecolors", &key, (slot % 8) as i64, 0, 30)? as u32,
                start: None,
                team: None,
                ai: Some(ai as u8),
            });
        }
    }
    if players.len() != ai_count + 1 {
        return Err(error(format!(
            "AIPlayers={ai_count} does not match active HouseHandicaps"
        )));
    }
    let mut starts = BTreeSet::new();
    for p in &mut players {
        let key = format!("multi{}", p.slot + 1);
        let start = number(&s, "spawnlocations", &key, -1, -2, 31)?;
        if start >= 0 {
            if !starts.insert(start) {
                return Err(error("duplicate starting waypoint"));
            }
            p.start = Some(start as usize);
        }
        p.team = get(&s, "houseteams", &key)
            .map(|_| number(&s, "houseteams", &key, 0, 0, 31).map(|v| v as usize))
            .transpose()?;
    }
    let legacy: Vec<_> = s
        .keys()
        .filter(|key| key.starts_with("multi") && key.ends_with("_alliances"))
        .collect();
    if !legacy.is_empty() {
        if s.contains_key("houseteams") {
            return Err(error("HouseTeams cannot be combined with legacy alliances"));
        }
        let mut allies = [[false; 32]; 32];
        for p in &players {
            allies[p.slot][p.slot] = true;
        }
        for section in legacy {
            let index = section
                .strip_prefix("multi")
                .and_then(|v| v.strip_suffix("_alliances"))
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|v| (1..=8).contains(v))
                .ok_or_else(|| error(format!("invalid alliance section [{section}]")))?
                - 1;
            if !players.iter().any(|p| p.slot == index) {
                return Err(error(format!("[{section}] names inactive house")));
            }
            for (key, raw) in &s[section] {
                if ![
                    "houseallyone",
                    "houseallytwo",
                    "houseallythree",
                    "houseallyfour",
                    "houseallyfive",
                    "houseallysix",
                    "houseallyseven",
                    "houseallyeight",
                ]
                .contains(&key.as_str())
                {
                    continue;
                }
                let target = raw
                    .parse::<usize>()
                    .map_err(|_| error(format!("[{section}] invalid ally")))?;
                if target >= 8 || !players.iter().any(|p| p.slot == target) {
                    return Err(error(format!("[{section}] ally {target} is inactive")));
                }
                allies[index][target] = true;
            }
        }
        for a in &players {
            for b in &players {
                if allies[a.slot][b.slot] != allies[b.slot][a.slot] {
                    return Err(error("legacy alliances must be symmetric"));
                }
                if allies[a.slot][b.slot] {
                    for c in &players {
                        if allies[b.slot][c.slot] && !allies[a.slot][c.slot] {
                            return Err(error("legacy alliances must form complete teams"));
                        }
                    }
                }
            }
        }
        for p in &mut players {
            let members: Vec<_> = (0..32).filter(|&i| allies[p.slot][i]).collect();
            if members.len() > 1 {
                p.team = Some(members[0]);
            }
        }
    }
    for key in [
        "expectedversion",
        "expectedrulesdigest",
        "expectedmapdigest",
        "readmissionsection",
    ] {
        if get(&s, "settings", key).is_some() {
            return Err(error(format!("[Settings] {key} is not supported")));
        }
    }
    let seed = number(&s, "settings", "seed", 0, i32::MIN as i64, u32::MAX as i64)? as u32;
    let credits = number(&s, "settings", "credits", 10000, 0, i32::MAX as i64)? as u32;
    let unit_count = number(&s, "settings", "unitcount", 0, 0, 20000)? as u32;
    let speed = number(&s, "settings", "gamespeed", 0, 0, 6)? as u8;
    let mut switches = Vec::new();
    for key in [
        "shortgame",
        "bases",
        "bridgedestroy",
        "superweapons",
        "buildoffally",
        "crates",
        "mcvredeploy",
        "fogofwar",
        "multiengineer",
        "harvestertruce",
        "alliesallowed",
    ] {
        if get(&s, "settings", key).is_some() {
            switches.push((key.to_owned(), flag(&s, "settings", key, false)?));
        }
    }
    let consumed = [
        "scenario",
        "playercount",
        "aiplayers",
        "side",
        "color",
        "seed",
        "credits",
        "unitcount",
        "gamespeed",
        "issingleplayer",
        "forcesingleplayer",
        "forcemultiplayer",
        "loadsavegame",
        "isspectator",
        "ra2mode",
        "shortgame",
        "bases",
        "bridgedestroy",
        "superweapons",
        "buildoffally",
        "crates",
        "mcvredeploy",
        "fogofwar",
        "multiengineer",
        "harvestertruce",
        "alliesallowed",
    ];
    let mut unconsumed = Vec::new();
    for (section, rows) in &s {
        if section == "settings" {
            for key in rows.keys() {
                if !consumed.contains(&key.as_str()) {
                    unconsumed.push(format!("[Settings] {key}"));
                }
            }
        } else if [
            "househandicaps",
            "housecountries",
            "housecolors",
            "spawnlocations",
            "houseteams",
            "isspectator",
        ]
        .contains(&section.as_str())
        {
            for key in rows.keys().filter(|key| !key.starts_with("multi")) {
                unconsumed.push(format!("[{section}] {key}"));
            }
        } else if section.starts_with("multi") && section.ends_with("_alliances") {
            for key in rows.keys() {
                if ![
                    "houseallyone",
                    "houseallytwo",
                    "houseallythree",
                    "houseallyfour",
                    "houseallyfive",
                    "houseallysix",
                    "houseallyseven",
                    "houseallyeight",
                ]
                .contains(&key.as_str())
                {
                    unconsumed.push(format!("[{section}] {key}"));
                }
            }
        } else if ![
            "househandicaps",
            "housecountries",
            "housecolors",
            "spawnlocations",
            "houseteams",
            "isspectator",
        ]
        .contains(&section.as_str())
            && !(section.starts_with("multi") && section.ends_with("_alliances"))
        {
            unconsumed.push(format!("[{section}]"));
        }
    }
    let prefs = ini(preferences, "RA2MD.INI")?;
    for (section, rows) in &prefs {
        for key in rows.keys() {
            if !(section == "video" && ["screenwidth", "screenheight"].contains(&key.as_str())
                || section == "audio"
                    && ["soundvolume", "voicevolume", "scorevolume"].contains(&key.as_str()))
            {
                unconsumed.push(format!("RA2MD.INI [{section}] {key}"));
            }
        }
    }
    let width = number(&prefs, "video", "screenwidth", 1280, 320, 16384)? as u32;
    let height = number(&prefs, "video", "screenheight", 800, 200, 16384)? as u32;
    let mut audio = [1.0; 3];
    for (index, key) in ["soundvolume", "voicevolume", "scorevolume"]
        .iter()
        .enumerate()
    {
        if let Some(value) = get(&prefs, "audio", key) {
            let v = value
                .parse::<f32>()
                .map_err(|_| error(format!("[Audio] {key}: invalid volume")))?;
            if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                return Err(error(format!("[Audio] {key}: expected 0..=1")));
            }
            audio[index] = v;
        }
    }
    Ok(MatchConfig {
        scenario,
        players,
        seed,
        credits,
        speed,
        unit_count,
        video: [width, height],
        audio,
        switches,
        unconsumed,
    })
}

pub fn load_session(
    directory: &Path,
) -> Result<(MatchConfig, crate::app::session::ScenarioSession), Box<dyn std::error::Error>> {
    load_session_with_pack(directory, discover_pack(None)?.as_deref())
}

pub fn load_session_with_pack(
    directory: &Path,
    pack: Option<&Path>,
) -> Result<(MatchConfig, crate::app::session::ScenarioSession), Box<dyn std::error::Error>> {
    let (config, session, ()) = assemble_session(
        directory,
        std::env::var_os("VERA_ASSET_ROOT"),
        pack,
        |root, name, bytes, options| {
            if pack.is_some() {
                crate::app::retail::load_scenario_bytes(root, name, bytes, options)
            } else {
                crate::app::retail::load_map_bytes(root, name, bytes)
            }
            .map(|map| (map, ()))
        },
    )?;
    Ok((config, session))
}

#[cfg(test)]
fn load_session_with_asset_root(
    directory: &Path,
    configured: Option<OsString>,
) -> Result<(MatchConfig, crate::app::session::ScenarioSession), Box<dyn std::error::Error>> {
    let (config, session, ()) =
        assemble_session(directory, configured, None, |root, name, bytes, _| {
            crate::app::retail::load_map_bytes(root, name, bytes).map(|map| (map, ()))
        })?;
    Ok((config, session))
}

pub fn load_session_with_art(
    directory: &Path,
) -> Result<
    (
        MatchConfig,
        crate::app::session::ScenarioSession,
        crate::app::retail::RetailArt,
    ),
    Box<dyn std::error::Error>,
> {
    load_session_with_art_and_pack(directory, discover_pack(None)?.as_deref())
}

pub fn load_session_with_art_and_pack(
    directory: &Path,
    pack: Option<&Path>,
) -> Result<
    (
        MatchConfig,
        crate::app::session::ScenarioSession,
        crate::app::retail::RetailArt,
    ),
    Box<dyn std::error::Error>,
> {
    let (config, _, bytes) = read_spawn_inputs(directory)?;
    load_session_with_art_from_inputs(directory, config, &bytes, pack)
}

pub fn load_session_with_art_from_inputs(
    directory: &Path,
    config: MatchConfig,
    bytes: &[u8],
    pack: Option<&Path>,
) -> Result<
    (
        MatchConfig,
        crate::app::session::ScenarioSession,
        crate::app::retail::RetailArt,
    ),
    Box<dyn std::error::Error>,
> {
    let (config, session, mut art) = assemble_captured(
        directory,
        std::env::var_os("VERA_ASSET_ROOT"),
        config,
        bytes,
        pack,
        |root, name, bytes, options| {
            if pack.is_some() {
                crate::app::retail::load_scenario_bytes_with_art(root, name, bytes, options)
            } else {
                crate::app::retail::load_map_bytes_with_art(root, name, bytes)
            }
        },
    )?;
    if let Some(pack) = pack {
        art.sources.mount_pack(pack)?;
    }
    Ok((config, session, art))
}

fn assemble_session<T>(
    directory: &Path,
    configured: Option<OsString>,
    pack: Option<&Path>,
    load_map: impl FnOnce(
        &Path,
        &str,
        &[u8],
        &engine_map::retail::ProjectionOptions,
    ) -> Result<(engine_map::retail::LoadedMap, T), engine_map::MapError>,
) -> Result<(MatchConfig, crate::app::session::ScenarioSession, T), Box<dyn std::error::Error>> {
    let (config, bytes) = read(directory)?;
    assemble_captured(directory, configured, config, &bytes, pack, load_map)
}

fn assemble_captured<T>(
    directory: &Path,
    configured: Option<OsString>,
    config: MatchConfig,
    bytes: &[u8],
    pack: Option<&Path>,
    load_map: impl FnOnce(
        &Path,
        &str,
        &[u8],
        &engine_map::retail::ProjectionOptions,
    ) -> Result<(engine_map::retail::LoadedMap, T), engine_map::MapError>,
) -> Result<(MatchConfig, crate::app::session::ScenarioSession, T), Box<dyn std::error::Error>> {
    let asset_root = asset_root(directory, configured)?;
    let parts = map::extract(bytes)?;
    let pack = pack
        .map(|path| pack::Pack::read(path, &parts.typed_layer, config.players.len() as u32))
        .transpose()?;
    let options = pack
        .as_ref()
        .and_then(|p| p.retail.as_ref())
        .map_or_else(engine_map::retail::ProjectionOptions::default, |r| {
            r.projection()
        });
    let (imported, art) = load_map(
        &asset_root,
        &config.scenario.to_string_lossy(),
        bytes,
        &options,
    )?;
    let mut config = config;
    let session = if let Some(pack) = pack {
        pack.assign_sides(&mut config);
        crate::app::session::ScenarioSession::from_spawn_pack(imported, &config, &parts, pack)?
    } else {
        crate::app::session::ScenarioSession::from_match(imported.map, &config, bytes)?
    };
    Ok((config, session, art))
}

fn asset_root(directory: &Path, configured: Option<OsString>) -> io::Result<PathBuf> {
    let Some(configured) = configured else {
        return Ok(directory.to_path_buf());
    };
    let root = PathBuf::from(configured);
    if !root.is_absolute() {
        return Err(error("VERA_ASSET_ROOT must be an absolute directory path"));
    }
    Ok(root)
}

pub fn report(config: &MatchConfig, session: &crate::app::session::ScenarioSession) {
    let (rules, map) = session.host.scenario_fingerprints();
    println!(
        "spawn check: map={map:016x} rules={rules:016x} active_players={}",
        config.players.len()
    );
    println!(
        "spawn check: credits={} unit_count={} speed={} seed={} mode_switches={}",
        config.credits,
        config.unit_count,
        config.speed,
        config.seed,
        config.switches.len()
    );
    if !config.unconsumed.is_empty() {
        println!(
            "spawn baseline: unconsumed launch metadata: {}",
            config.unconsumed.join(", ")
        );
    }
}

#[cfg(test)]
mod tests;

pub mod map;
pub(crate) mod pack;
pub use pack::discover_pack;

/// Read a standalone Atomic pack without map-specific overrides.
pub fn read_pack_rules(directory: &std::path::Path) -> std::io::Result<engine_schema::Compilation> {
    let pack = pack::Pack::read(directory, "", 0)?;
    pack.money_counter()?;
    for side in pack.sides.values() {
        for name in side.base.iter().chain(&side.units) {
            pack.starting_template(name)?;
        }
    }
    Ok(pack.compiled)
}
