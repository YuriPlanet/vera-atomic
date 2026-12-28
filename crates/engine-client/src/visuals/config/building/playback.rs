// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Playback {
    #[default]
    Loop,
    Once,
    OnceThenHide,
    Reverse,
    ReverseThenHide,
}

impl Playback {
    pub(super) fn idle_only(fields: &Fields) -> bool {
        fields.get("Playback").is_some_and(|(_, s)| s != "Loop")
    }

    pub(super) fn read(fields: &mut Fields, source: &str, section: &str) -> Result<Self, IniError> {
        let Some((line, name)) = fields.remove("Playback") else {
            return Ok(Self::Loop);
        };
        match name.as_str() {
            "Loop" => Ok(Self::Loop),
            "Once" => Ok(Self::Once),
            "OnceThenHide" => Ok(Self::OnceThenHide),
            "Reverse" => Ok(Self::Reverse),
            "ReverseThenHide" => Ok(Self::ReverseThenHide),
            _ => Err(diagnostic(
                source,
                section,
                line,
                "Playback must be Loop, Once, OnceThenHide, Reverse or ReverseThenHide",
            )),
        }
    }

    pub(crate) fn hides_on_end(self) -> bool {
        matches!(self, Self::OnceThenHide | Self::ReverseThenHide)
    }

    #[cfg(feature = "window")]
    pub(crate) fn reversed(self) -> bool {
        matches!(self, Self::Reverse | Self::ReverseThenHide)
    }
}
