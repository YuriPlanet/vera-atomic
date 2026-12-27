// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve launcher choices with pack defaults once. Initial grants and
//! replayable counter writes must always see the same effective values.
use super::*;
use crate::app::cncnet::MatchMode;

pub(super) struct Room {
    pub with_bases: bool,
    pub tech_level: u8,
    pub crates: bool,
    pub destroy_bridges: bool,
    pub fog_mode: Option<engine_schema::FogMode>,
}

impl Room {
    pub(super) fn prepare(
        pack: &Pack,
        config: &MatchConfig,
        setup: &mut Vec<Command>,
    ) -> io::Result<Self> {
        let switch = |key: &str| {
            config
                .switches
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| *v)
        };
        let fog = pack.compiled.rules.fog_of_war();
        if pack.room_fog && !fog.enabled {
            return Err(io::Error::other(
                "RoomFogOfWar requires [FogOfWar] Enabled=yes",
            ));
        }
        let fog_mode = switch("fogofwar")
            .filter(|_| pack.room_fog)
            .map(|dynamic| {
                if dynamic {
                    engine_schema::FogMode::ShroudAndFog
                } else {
                    engine_schema::FogMode::ShroudOnly
                }
            })
            .filter(|mode| *mode != fog.mode);
        let mut room = Self {
            fog_mode,
            with_bases: switch("bases").unwrap_or(true),
            tech_level: config.tech_level.unwrap_or(10),
            crates: switch("crates").or(pack.crates_enabled).unwrap_or(false),
            destroy_bridges: switch("bridgedestroy").unwrap_or(true),
        };
        for (key, name) in &pack.room_counters {
            let counter =
                pack.compiled.symbols.counter(name).ok_or_else(|| {
                    io::Error::other(format!("unknown room switch counter {name}"))
                })?;
            let def = &pack.compiled.rules.counters()[counter.0 as usize];
            let (min, max, choice) = match key.as_str() {
                "techlevel" => (1, 10, config.tech_level.map(i64::from)),
                "alliesallowed" => (0, 1, Some(i64::from(config.mode == MatchMode::Battle))),
                _ => (0, 1, switch(key).map(i64::from)),
            };
            if def.scope != engine_schema::Scope::Global || (def.min, def.max) != (min, max) {
                return Err(io::Error::other(format!(
                    "room setting {name} must be a Global {min}..{max} counter"
                )));
            }
            let value = choice.unwrap_or(def.initial);
            match key.as_str() {
                "techlevel" => room.tech_level = value as u8,
                "bases" => room.with_bases = value != 0,
                "crates" => room.crates = value != 0,
                "bridgedestroy" => room.destroy_bridges = value != 0,
                _ => {}
            }
            let delta = value - def.initial;
            if delta != 0 {
                setup.push(Command::AddCounter {
                    target: ScopeTarget::Global,
                    counter,
                    delta,
                });
            }
        }
        if room.crates
            && let Some(name) = &pack.seed_counter
        {
            let counter = pack
                .compiled
                .symbols
                .counter(name)
                .ok_or_else(|| io::Error::other("unknown SeedCounter"))?;
            let def = &pack.compiled.rules.counters()[counter.0 as usize];
            if def.scope != engine_schema::Scope::Global
                || def.initial != 0
                || def.max < i64::from(config.seed)
            {
                return Err(io::Error::other(
                    "SeedCounter must be Global with initial zero and accept Seed",
                ));
            }
            setup.push(Command::AddCounter {
                target: ScopeTarget::Global,
                counter,
                delta: i64::from(config.seed),
            });
        }
        Ok(room)
    }
}
