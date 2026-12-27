// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Launch policy shared by captured maps and live CnCNet rooms.
use super::{MatchConfig, Player, Sections, error, flag, get};
use std::{collections::BTreeSet, io};

pub(super) const ROOM_SWITCHES: &[&str] = &[
    "alliesallowed",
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
];

/// The two supported room policies share the standard map category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchMode {
    Battle,
    FreeForAll,
}

impl MatchMode {
    pub(super) fn parse(s: &Sections) -> io::Result<Self> {
        let mode = match get(s, "settings", "gamemode")
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            None => None,
            Some("1" | "battle") => Some(Self::Battle),
            Some("2" | "freeforall") => Some(Self::FreeForAll),
            Some(other) => return Err(error(format!("unsupported GameMode {other}"))),
        };
        let alliances = flag(
            s,
            "settings",
            "alliesallowed",
            mode != Some(Self::FreeForAll),
        )?;
        if mode == Some(Self::FreeForAll) && alliances {
            return Err(error("FreeForAll conflicts with AlliesAllowed"));
        }
        Ok(if alliances {
            Self::Battle
        } else {
            Self::FreeForAll
        })
    }

    pub(crate) fn validate(self, players: &[Player]) -> io::Result<()> {
        // MatchConfig can also be supplied by the captured-input API.
        // The two disjoint id ranges for preset teams and unteamed houses
        // must still hold when no launcher INI parser ran.
        let limit = engine_sim::MAX_PLAYERS as usize;
        let mut slots = BTreeSet::new();
        let mut teams = BTreeSet::new();
        for player in players {
            if player.slot >= limit || !slots.insert(player.slot) {
                return Err(error("invalid or duplicate player slot"));
            }
            if let Some(team) = player.team {
                if team >= limit {
                    return Err(error("invalid HouseTeams group"));
                }
                if self == Self::FreeForAll && !teams.insert(team) {
                    return Err(error(
                        "FreeForAll disallows both HouseTeams and preset alliances",
                    ));
                }
            }
        }
        Ok(())
    }
}

impl MatchConfig {
    /// A free-for-all needs a rule-side lock, including for replayed commands.
    /// Check the condition itself: the last-opponent guard alone cannot
    /// distinguish a locked room from an ordinary two-player battle.
    pub(crate) fn validate_diplomacy(
        &self,
        host: &crate::session::SessionHost,
        binding: Option<&str>,
    ) -> io::Result<()> {
        if self.mode != MatchMode::FreeForAll {
            return Ok(());
        }
        let control = binding
            .and_then(|name| host.symbols().counter(name))
            .ok_or_else(|| error("FreeForAll requires [RoomSwitches] AlliesAllowed"))?;
        let gate = host
            .rules()
            .diplomacy
            .and_then(|policy| policy.change_condition)
            .ok_or_else(|| error("FreeForAll requires [Diplomacy] ChangeCondition"))?;
        let sim = host.sim();
        if sim.counter(engine_sim::ScopeTarget::Global, control) != Some(0)
            || (0..self.players.len()).any(|index| {
                let mut budget = engine_sim::MAX_UI_BUTTON_CONDITION_WORK;
                !matches!(
                    sim.observe_house_condition(
                        engine_sim::HouseId(index as u32),
                        gate,
                        &mut budget
                    ),
                    Ok(false)
                )
            })
        {
            return Err(error(
                "FreeForAll requires disabled diplomacy for every participant",
            ));
        }
        Ok(())
    }
}
