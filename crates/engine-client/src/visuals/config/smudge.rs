// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Named, shared visual-only decal stages.
use super::{ShpDepthMode, VisualDef, resources};
use crate::ini::{Fields, IniError, diagnostic, required};

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    name: &str,
) -> Result<Vec<VisualDef>, IniError> {
    let images = required(fields, source, section, line, "Images")?;
    let names: Vec<_> = images.split(',').map(str::trim).collect();
    if names.is_empty() || names.len() > 16 || names.iter().any(|name| name.is_empty()) {
        return Err(diagnostic(
            source,
            section,
            line,
            "Images requires 1 to 16 nonempty asset names",
        ));
    }
    let palette = fields
        .remove("Palette")
        .ok_or_else(|| diagnostic(source, section, line, "missing Palette"))?;
    let anchor = fields.remove("Anchor");
    if let Some((key, (at, _))) = fields.iter().next() {
        return Err(diagnostic(
            source,
            section,
            *at,
            format!("unknown field {key}"),
        ));
    }
    names
        .into_iter()
        .map(|image| {
            let mut stage = Fields::new();
            stage.insert("Image".into(), (line, image.to_owned()));
            stage.insert("Palette".into(), palette.clone());
            if let Some(anchor) = &anchor {
                stage.insert("Anchor".into(), anchor.clone());
            }
            let mut def = resources::compile(&mut stage, source, section, line, name)?;
            def.optional = true;
            def.depth_mode = ShpDepthMode::Ground;
            Ok(def)
        })
        .collect()
}
