// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The caller chooses which public tag on a committed visitor means work.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Client {
    pub tag: TagId,
    /// Only the transition strips are one-shots. An unqualified loop is
    /// eligible for the entire active interval, subject to its slot priority.
    pub edge: Option<bool>,
}

pub(super) fn read(
    fields: &mut Fields,
    source: &str,
    section: &str,
    symbols: &Symbols,
    playback: Playback,
) -> Result<Option<Client>, IniError> {
    let Some((line, value)) = fields.remove("When.ServiceClient") else {
        return Ok(None);
    };
    let invalid = || {
        diagnostic(
            source,
            section,
            line,
            "When.ServiceClient requires a known tag followed by ,Begin or ,End with Playback=OnceThenHide, or ,Active with Playback=Loop",
        )
    };
    let (name, phase) = value.split_once(',').ok_or_else(invalid)?;
    let tag = symbols.tag(name.trim()).ok_or_else(invalid)?;
    let edge = match (phase.trim(), playback) {
        ("Begin", Playback::OnceThenHide) => Some(true),
        ("End", Playback::OnceThenHide) => Some(false),
        ("Active", Playback::Loop) => None,
        _ => return Err(invalid()),
    };
    for key in [
        "When.Delivery",
        "When.Servicing",
        "When.Unloading",
        "When.DescentAge",
        "Idle.CycleByRate",
    ] {
        if fields.contains_key(key) {
            return Err(diagnostic(
                source,
                section,
                line,
                format!("When.ServiceClient cannot share its clock with {key}"),
            ));
        }
    }
    Ok(Some(Client { tag, edge }))
}
