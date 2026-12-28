// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Globally configured, opt-in simulation visibility and radar policy.
use super::parse::{Index, Parse, Reader};
use super::typed::ConditionId;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FogMode {
    #[default]
    ShroudAndFog,
    ShroudOnly,
    FogOnly,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FogOfWarDef {
    pub enabled: bool,
    pub mode: FogMode,
    pub share_alliance_vision: bool,
    pub radar_condition: Option<ConditionId>,
}

impl Default for FogOfWarDef {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: FogMode::ShroudAndFog,
            share_alliance_vision: true,
            radar_condition: None,
        }
    }
}

impl FogMode {
    /// Stable discriminant shared by rule archives, replay setup and state hashing.
    pub const fn wire(self) -> u8 {
        match self {
            Self::ShroudAndFog => 0,
            Self::ShroudOnly => 1,
            Self::FogOnly => 2,
        }
    }

    pub const fn from_wire(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::ShroudAndFog),
            1 => Some(Self::ShroudOnly),
            2 => Some(Self::FogOnly),
            _ => None,
        }
    }
}

impl Parse for FogMode {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "ShroudAndFog" => Ok(Self::ShroudAndFog),
            "ShroudOnly" => Ok(Self::ShroudOnly),
            "FogOnly" => Ok(Self::FogOnly),
            _ => Err(format!("invalid FogOfWar Mode {s}")),
        }
    }
}

pub(super) fn compile(reader: &mut Reader<'_>) -> FogOfWarDef {
    FogOfWarDef {
        enabled: reader.optional("Enabled").unwrap_or(false),
        mode: reader.optional("Mode").unwrap_or_default(),
        share_alliance_vision: reader.optional("ShareAllianceVision").unwrap_or(true),
        radar_condition: reader.optional("RadarCondition"),
    }
}
