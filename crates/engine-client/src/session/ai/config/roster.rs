// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Assign AI profiles to authorized seats before compiling ordinary native orders.
use super::*;

fn pairs(source: &str, section: &Section, key: &str) -> Result<BTreeMap<u32, u32>, IniError> {
    let error = || {
        ini::diagnostic(
            source,
            &section.name,
            section.line,
            format!("invalid or duplicate {key} assignment"),
        )
    };
    let (_, value) = section.fields.get(key).ok_or_else(error)?;
    let mut pairs = BTreeMap::new();
    for item in value.split(',').filter(|_| !value.is_empty()) {
        let (k, v) = item.split_once(':').ok_or_else(error)?;
        if pairs
            .insert(
                k.parse().map_err(|_| error())?,
                v.parse().map_err(|_| error())?,
            )
            .is_some()
        {
            return Err(error());
        }
    }
    Ok(pairs)
}

fn sections(source: &str, text: &str) -> Result<Vec<Section>, IniError> {
    if text.len() > super::super::MAX_CONFIG_BYTES {
        return Err(ini::diagnostic(source, "", 0, "AI roster too large"));
    }
    ini::sections(source, text, MAX_SECTIONS)
}

impl AiPlan {
    /// A scene supplies the local computer slots. In watch mode every active side needs a driver.
    pub fn for_scene(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
        houses: &[engine_sim::HouseSetup],
        watch: bool,
    ) -> Result<Option<Self>, IniError> {
        let all = sections(source, text)?;
        let Some(root) = all.iter().find(|s| s.name == "SkirmishAI") else {
            let plan = Self::from_sections(source, all, rules, symbols, houses.len())?;
            if watch && !plan.covers(houses.len()) {
                return Err(ini::diagnostic(
                    source,
                    "",
                    0,
                    "spectating requires a commander for every player",
                ));
            }
            return Ok(Some(plan));
        };
        let slots = pairs(source, root, if watch { "Watch" } else { "Local" })?;
        if slots
            .iter()
            .any(|(&i, &d)| i as usize >= houses.len() || d > 2 || (!watch && i == 0))
            || (watch && slots.len() != houses.len())
        {
            return Err(ini::diagnostic(
                source,
                &root.name,
                root.line,
                "invalid scene computer slots",
            ));
        }
        let seats = houses
            .iter()
            .enumerate()
            .map(|(i, h)| (h.side, slots.get(&(i as u32)).map(|&d| d as u8)))
            .collect::<Vec<_>>();
        Self::bind_seats(source, all, rules, symbols, &seats, None, false)
    }

    /// House order follows the compact simulation roster. None always stays human.
    pub fn for_seats(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
        seats: &[(u32, Option<u8>)],
        tech: Option<u8>,
    ) -> Result<Option<Self>, IniError> {
        Self::bind_seats(
            source,
            sections(source, text)?,
            rules,
            symbols,
            seats,
            tech,
            true,
        )
    }
    fn bind_seats(
        source: &str,
        all: Vec<Section>,
        rules: &Rules,
        symbols: &Symbols,
        seats: &[(u32, Option<u8>)],
        tech: Option<u8>,
        room: bool,
    ) -> Result<Option<Self>, IniError> {
        let error = |msg: &str| ini::diagnostic(source, "SkirmishAI", 0, msg);
        let root = all
            .iter()
            .find(|s| s.name == "SkirmishAI")
            .ok_or_else(|| error("missing roster"))?;
        let aliases = pairs(source, root, "Aliases")?;
        let mut p = Parser::new(source, root.clone(), rules, symbols);
        let stagger = p.bounded::<u64>("Stagger", 0, MAX_TIME)?;
        let handicaps = p
            .take("Handicaps")?
            .1
            .split(',')
            .map(|s| s.parse::<u8>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| error("invalid Handicaps"))?;
        if handicaps.len() != 3 || handicaps.iter().any(|&d| d > 2) {
            return Err(error("invalid Handicaps"));
        }
        for key in ["Aliases", "Watch", "Local"] {
            p.take(key)?;
        }
        p.finish()?;
        let defaults = all
            .iter()
            .find(|s| s.name == "Defaults")
            .ok_or_else(|| error("missing Defaults"))?;
        let mut profiles = BTreeMap::new();
        for s in &all {
            if let Some(id) = s.name.strip_prefix("Computer:") {
                let (side, d) = id
                    .split_once(':')
                    .ok_or_else(|| error("invalid Computer key"))?;
                let key = (
                    side.parse::<u32>().map_err(|_| error("invalid side"))?,
                    d.parse::<u8>().map_err(|_| error("invalid difficulty"))?,
                );
                if key.1 > 2 || profiles.insert(key, s).is_some() {
                    return Err(error("invalid or duplicate Computer"));
                }
            } else if s.name.starts_with("Commander:") {
                return Err(error("rosters cannot assign fixed commanders"));
            }
        }
        let mut selected = Vec::new();
        let mut used = BTreeSet::new();
        for (index, &(side, rank)) in seats.iter().enumerate() {
            let Some(rank) = rank else {
                continue;
            };
            let difficulty = if room {
                *handicaps
                    .get(rank as usize)
                    .ok_or_else(|| error("invalid handicap"))?
            } else {
                rank
            };
            let side = aliases.get(&side).copied().unwrap_or(side);
            let Some(profile) = profiles.get(&(side, difficulty)) else {
                return Err(error(&format!("missing Computer:{side}:{difficulty}")));
            };
            let mut fields = defaults.fields.clone();
            fields.extend(profile.fields.clone());
            if let Some((_, value)) = fields.get_mut("InitialDelay") {
                let base = value
                    .parse::<u64>()
                    .ok()
                    .filter(|&v| v <= MAX_TIME)
                    .ok_or_else(|| error("invalid InitialDelay"))?;
                *value = (base + stagger * index as u64).to_string();
            }
            if let Some(level) = tech
                && let Some((_, value)) = fields.get_mut("Tech")
            {
                *value = value
                    .parse::<u16>()
                    .map_err(|_| error("invalid Tech"))?
                    .min(level.into())
                    .to_string();
            }
            if let Some((_, names)) = fields.get("Orders") {
                used.extend(names.split(',').map(str::to_owned));
            }
            selected.push(Section {
                name: format!("Commander:{index}"),
                line: profile.line,
                fields,
            });
        }
        if selected.is_empty() {
            return Ok(None);
        }
        selected.extend(all.into_iter().filter(|s| {
            !matches!(s.name.as_str(), "SkirmishAI" | "Defaults")
                && !s.name.starts_with("Computer:")
                && s.name
                    .strip_prefix("Order:")
                    .is_none_or(|n| used.contains(n))
        }));
        Self::from_sections(source, selected, rules, symbols, seats.len()).map(Some)
    }
}
