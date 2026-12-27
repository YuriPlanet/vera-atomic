// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, one-level layout instancing. Only names owned by the source
//! layout prefix are rebound. Shared roots, commands and rule IDs stay shared.
use super::{
    IniError, MAX_BYTES, MAX_IMAGES, MAX_SECTIONS, Section, fail, finish, name, needed,
    node_section,
};
use std::collections::BTreeSet;

fn reference(value: &str, old: &str, new: &str, owned: &BTreeSet<&str>) -> String {
    let token = value.trim();
    if owned.contains(token)
        && let Some(tail) = token.strip_prefix(old)
    {
        return format!("{new}{tail}");
    }
    value.to_string()
}

fn rebind(
    key: &str,
    v: &str,
    old: &str,
    new: &str,
    nodes: &BTreeSet<&str>,
    images: &BTreeSet<&str>,
) -> Option<String> {
    let node = |t: &str| reference(t, old, new, nodes);
    Some(match key {
        "Roots" | "Children" => v.split(',').map(node).collect::<Vec<_>>().join(","),
        "DialogPanel" | "DialogButton" | "ImageRef" | "ProgressImageRef" | "Mask" | "RowChrome"
        | "ClockOverlay" | "DisabledOverlay" => reference(v, old, new, images),
        "EndAtGrid" | "AfterGrid" => node(v),
        "Action" => {
            let (verb, rest) = v.split_once('(')?;
            if !matches!(verb, "ToggleOverlay" | "ScrollSlotGrid") {
                return None;
            }
            let end = rest.find([',', ')'])?;
            format!("{verb}({}{}", node(&rest[..end]), &rest[end..])
        }
        _ => return None,
    })
}

pub(super) fn expand(
    source: &str,
    sections: Vec<Section>,
    mut bytes: usize,
) -> Result<Vec<Section>, IniError> {
    const KEY: &str = "UiVariant:";
    let mut variants = Vec::new();
    let (variants_in, mut plain): (Vec<_>, Vec<_>) =
        sections.into_iter().partition(|s| s.name.starts_with(KEY));
    if variants_in.is_empty() {
        return Ok(plain);
    }
    let mut used = plain
        .iter()
        .map(|s| s.name.clone())
        .collect::<BTreeSet<_>>();
    let nodes = plain
        .iter()
        .filter_map(|s| s.name.strip_prefix(node_section(&s.name)?))
        .collect();
    let images = plain
        .iter()
        .filter_map(|s| s.name.strip_prefix("UiImage:"))
        .collect();
    for mut variant in variants_in {
        let dest = name(&variant, KEY, source)?.to_string();
        let (_, base) = needed(
            &mut variant.fields,
            source,
            &variant.name,
            variant.line,
            "Source",
        )?;
        let archive = variant.fields.remove("Archive");
        let error = |reason: &str| fail(source, &variant.name, variant.line, reason);
        let root = format!("UiLayout:{base}");
        let Some(layout) = plain.iter().find(|s| s.name == root) else {
            return Err(error("Source must be an explicitly declared UiLayout"));
        };
        // Apply a shared theme only to explicitly listed pictures. Each image still
        // passes through the usual Accent/AccentFrom parser after expansion.
        let mut accents = BTreeSet::new();
        if let Some((line, raw)) = variant.fields.remove("AccentImages") {
            for suffix in raw.split(',').map(str::trim) {
                if suffix.is_empty()
                    || !accents.insert(suffix.to_owned())
                    || accents.len() > MAX_IMAGES
                {
                    return Err(fail(
                        source,
                        &variant.name,
                        line,
                        "invalid or duplicate AccentImages suffix",
                    ));
                }
            }
        }
        let accent = variant
            .fields
            .get("DialogAccent")
            .or_else(|| layout.fields.get("DialogAccent"))
            .cloned();
        let from = variant.fields.remove("AccentFrom");
        if !accents.is_empty() && accent.is_none() {
            return Err(error("AccentImages requires DialogAccent"));
        }
        if let Some((line, value)) = &from {
            if accents.is_empty() {
                return Err(error("default AccentFrom requires AccentImages"));
            }
            super::images::accent_source(source, &variant.name, *line, value, accent.is_some())?;
        }
        for template in &plain {
            let Some((prefix, local)) = template.name.split_once(':') else {
                continue;
            };
            let Some(suffix) = local.strip_prefix(&base) else {
                continue;
            };
            let image = prefix == "UiImage";
            if !image && template.name != root && node_section(&template.name).is_none() {
                continue;
            }
            let qualified = format!("{prefix}:{dest}{suffix}");
            if !used.insert(qualified.clone()) {
                return Err(error("variant collides with an existing section"));
            }
            if used.len() > MAX_SECTIONS {
                return Err(error("expanded canvas exceeds section limit"));
            }
            let mut fields = template.fields.clone();
            if image {
                if fields.contains_key("Archive")
                    && let Some(value) = &archive
                {
                    fields.insert("Archive".to_string(), value.clone());
                }
                if accents.remove(suffix) {
                    if let Some(value) = &accent {
                        fields.insert("Accent".into(), value.clone());
                    }
                    if let Some(value) = &from {
                        fields.insert("AccentFrom".into(), value.clone());
                    }
                }
                for key in ["Image", "Palette", "Accent", "AccentFrom", "FallbackColor"] {
                    if let Some(value) = variant.fields.remove(&format!("{key}.{suffix}")) {
                        fields.insert(key.to_string(), value);
                    }
                }
            } else {
                if template.name == root {
                    for key in ["DialogAccent", "DialogHighlight"] {
                        if let Some(value) = variant.fields.remove(key) {
                            fields.insert(key.into(), value);
                        }
                    }
                }
                for (key, (_, v)) in &mut fields {
                    if let Some(value) = rebind(key, v, &base, &dest, &nodes, &images) {
                        *v = value;
                    }
                }
            }
            bytes += qualified.len()
                + fields
                    .iter()
                    .map(|(k, (_, v))| k.len() + v.len() + 2)
                    .sum::<usize>();
            if bytes > MAX_BYTES {
                return Err(error("expanded canvas exceeds size limit"));
            }
            variants.push(Section {
                name: qualified,
                line: variant.line,
                fields,
            });
        }
        if let Some(first) = accents.first() {
            return Err(error(&format!("unknown AccentImages suffix {first}")));
        }
        finish(variant.fields, source, &variant.name)?;
    }
    plain.append(&mut variants);
    Ok(plain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::sections;
    const SRC: &str = "[UiLayout:A]\nRoots=ASide,Field\n[UiImage:ATop]\nImage=top.shp\nPalette=h.pal\nArchive=h.mix\n[UiRegion:ASide]\nChildren=AButton\n[UiWidget:AButton]\nImageRef=ATop\nLabel=ASide\nAction=RequestAbility(ASide)\n";
    fn compile(v: &str) -> Result<Vec<Section>, IniError> {
        let s = format!("{SRC}{v}");
        expand("ui", sections("ui", &s, MAX_SECTIONS)?, s.len())
    }
    #[test]
    fn variant_owns_its_references_and_images_only() {
        let s = compile("[UiVariant:B]\nSource=A\nArchive=b.mix\nImage.Top=b.shp\n").unwrap();
        let get = |n: &str, k: &str| s.iter().find(|v| v.name == n).unwrap().fields[k].1.as_str();
        assert_eq!(get("UiLayout:B", "Roots"), "BSide,Field");
        assert_eq!(get("UiRegion:BSide", "Children"), "BButton");
        assert_eq!(get("UiWidget:BButton", "ImageRef"), "BTop");
        assert_eq!(get("UiWidget:BButton", "Label"), "ASide");
        assert_eq!(get("UiWidget:BButton", "Action"), "RequestAbility(ASide)");
        assert_eq!(get("UiImage:ATop", "Archive"), "h.mix");
        assert_eq!(get("UiImage:BTop", "Archive"), "b.mix");
        assert_eq!(get("UiImage:BTop", "Image"), "b.shp");
        assert_eq!(get("UiImage:BTop", "Palette"), "h.pal");
    }
    #[test]
    fn rejects_unknown_overrides_conflicts_and_recursive_sources() {
        for tail in [
            "[UiVariant:A]\nSource=A",
            "[UiVariant:B]\nSource=A\nImage.Other=o.shp",
            "[UiVariant:B]\nSource=A\n[UiImage:BTop]\nImage=h.shp",
            "[UiVariant:B]\nSource=A\n[UiVariant:C]\nSource=B",
        ] {
            assert!(compile(tail).is_err(), "{tail}");
        }
    }
}
