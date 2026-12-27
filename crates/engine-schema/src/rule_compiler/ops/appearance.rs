// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn parse(source: &str, i: &mut Index) -> Result<AppearanceSource, String> {
    if source == "Clear" {
        return Ok(AppearanceSource::Clear);
    }
    let (name, args) = call(source)?;
    match (name, args.as_slice()) {
        ("Copy", [actor]) => Ok(AppearanceSource::Copy(ActorSelector::parse(actor, i)?)),
        ("Template", [template, owner]) => Ok(AppearanceSource::Template(
            TemplateId::parse(template, i)?,
            match *owner {
                "None" => None,
                _ => Some(ActorSelector::parse(owner, i)?),
            },
        )),
        _ => Err("Eff_SetAppearance expects Clear, Copy(entity) or Template(id, owner)".into()),
    }
}
