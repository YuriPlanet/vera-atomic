// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Stable wire discriminants and ordered fields for fog configuration.
use super::super::fog::{FogMode, FogOfWarDef};
use super::Encode;

impl Encode for crate::IntentSignal {
    fn encode(&self, out: &mut Vec<u8>) {
        matches!(self, Self::Impact(_)).encode(out);
        self.detector().encode(out);
    }
}

impl Encode for FogMode {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::ShroudAndFog => 0u8,
            Self::ShroudOnly => 1u8,
            Self::FogOnly => 2u8,
        }
        .encode(out);
    }
}
impl Encode for FogOfWarDef {
    fn encode(&self, out: &mut Vec<u8>) {
        self.enabled.encode(out);
        self.mode.encode(out);
        self.share_alliance_vision.encode(out);
        self.radar_condition.encode(out);
    }
}
