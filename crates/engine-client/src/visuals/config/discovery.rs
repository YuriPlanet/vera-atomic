// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit, presentation-only asset discovery configured in visuals.ini.
use crate::ini::{Fields, IniError, Section, diagnostic, required};
use engine_schema::{Symbols, TagId};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum DiscoveryMode {
    Extension,
    Letters,
    Both,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VoxelParts {
    pub auto: bool,
    pub shadows: bool,
    pub alternate_tag: Option<TagId>,
    pub generated: bool,
}

pub(super) fn voxel_parts(
    fields: &mut Fields,
    source: &str,
    section: &str,
    symbols: &Symbols,
    primary_vxl: bool,
) -> Result<VoxelParts, IniError> {
    let (auto, shadows) = match fields.remove("VoxelParts") {
        None => (false, false),
        Some((_, value)) if value == "yes" => (true, false),
        Some((_, value)) if value == "WithShadows" => (true, true),
        Some((_, value)) if value == "no" => (false, false),
        Some((line, _)) => {
            return Err(diagnostic(
                source,
                section,
                line,
                "VoxelParts must be yes, WithShadows or no",
            ));
        }
    };
    let alternate_tag = fields
        .remove("Alternate.Tag")
        .map(|(line, name)| {
            symbols
                .tag(&name)
                .ok_or_else(|| diagnostic(source, section, line, "unknown Alternate.Tag"))
        })
        .transpose()?;
    if (auto || alternate_tag.is_some()) && !primary_vxl {
        return Err(diagnostic(
            source,
            section,
            0,
            "VoxelParts and Alternate.Tag require a primary VXL visual",
        ));
    }
    Ok(VoxelParts {
        auto,
        shadows,
        alternate_tag,
        generated: false,
    })
}

fn suffix(name: &str, suffix: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem}{suffix}.{extension}"),
        None => format!("{name}{suffix}"),
    }
}

pub(super) fn hva_for_image(image: &str) -> String {
    let slash = image.rfind('/').map_or(0, |index| index + 1);
    let stem = image[slash..]
        .rsplit_once('.')
        .map_or(image, |(stem, _)| &image[..slash + stem.len()]);
    format!("{stem}.hva")
}

pub(super) fn expand(config: &mut super::VisualConfig) {
    for (index, source) in config.defs.iter().enumerate() {
        let Some(source) = source else { continue };
        let super::VisualKind::Vxl { hva } = &source.kind else {
            continue;
        };
        let make = |part: &str| {
            let mut def = source.clone();
            def.image = suffix(&source.image, part);
            def.kind = super::VisualKind::Vxl {
                hva: suffix(hva, part),
            };
            def.optional = true;
            def.voxel_parts = VoxelParts {
                generated: true,
                ..Default::default()
            };
            def.body_half = false;
            def.shadow_index = 0;
            if part != "WO" {
                def.shadow = source.voxel_parts.shadows && !source.no_shadow;
                def.alpha = None;
                def.idle = super::FrameLayout {
                    start: 0,
                    facings: 32,
                    facing_stride: 1,
                    frames: 1,
                    ticks_per_frame: 1,
                    facing_offset: 0,
                };
                def.moving = None;
                def.fire = None;
                def.fire_flh.clear();
                def.fire_beam.clear();
            }
            def
        };
        if source.voxel_parts.auto {
            for part in ["TUR", "BARL"] {
                let visual = make(part);
                if config.layers[index]
                    .iter()
                    .any(|layer| layer.visual.image.eq_ignore_ascii_case(&visual.image))
                {
                    continue;
                }
                config.layers[index].push(super::VisualLayer {
                    name: format!(":{part}"),
                    visual,
                    behind: false,
                    turret_facing: true,
                    show_blueprint: false,
                    pickable: true,
                    recoil: None,
                    state: Default::default(),
                });
            }
        }
        if source.voxel_parts.alternate_tag.is_some() {
            config.alternate_defs[index] = Some(make("WO"));
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetProfile {
    pub(super) resource_palette: Option<String>,
    extension: Option<String>,
    second: Option<char>,
    fallback_second: Option<char>,
}

fn letter(
    fields: &mut Fields,
    key: &str,
    source: &str,
    section: &str,
) -> Result<Option<char>, IniError> {
    fields
        .remove(key)
        .map(|(line, value)| {
            let mut chars = value.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_alphanumeric() => Ok(c.to_ascii_uppercase()),
                _ => Err(diagnostic(
                    source,
                    section,
                    line,
                    format!("{key} requires one ASCII letter or digit"),
                )),
            }
        })
        .transpose()
}

pub(super) fn compile(
    source: &str,
    sections: Vec<Section>,
    theater: Option<&str>,
) -> Result<Option<AssetProfile>, IniError> {
    let mut selected = None;
    let mut profiles = BTreeMap::new();
    let mut fallback = None;
    for mut entry in sections {
        let section = entry.name.as_str();
        if section == "VisualAssets" {
            fallback = entry.fields.remove("FallbackProfile");
            let line = entry
                .fields
                .get("SelectedProfile")
                .map_or(entry.line, |(line, _)| *line);
            selected = Some((
                required(
                    &mut entry.fields,
                    source,
                    section,
                    entry.line,
                    "SelectedProfile",
                )?,
                line,
            ));
        } else {
            let name = section.strip_prefix("AssetProfile:").unwrap_or_default();
            if name.is_empty() || name.contains(':') {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "AssetProfile requires a name",
                ));
            }
            let extension = entry
                .fields
                .remove("Extension")
                .map(|(line, extension)| {
                    if extension.is_empty()
                        || extension.len() > 8
                        || !extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
                    {
                        return Err(diagnostic(
                            source,
                            section,
                            line,
                            "Extension requires 1..8 ASCII letters or digits",
                        ));
                    }
                    Ok(extension.to_ascii_lowercase())
                })
                .transpose()?;
            let profile = AssetProfile {
                resource_palette: entry
                    .fields
                    .remove("ResourcePalette")
                    .map(|(_, value)| value),
                extension,
                second: letter(&mut entry.fields, "Second", source, section)?,
                fallback_second: letter(&mut entry.fields, "FallbackSecond", source, section)?,
            };
            if profiles
                .insert(name.to_ascii_uppercase(), profile)
                .is_some()
            {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "duplicate asset profile name",
                ));
            }
        }
        if let Some((key, (line, _))) = entry.fields.into_iter().next() {
            return Err(diagnostic(
                source,
                section,
                line,
                format!("unknown field {key}"),
            ));
        }
    }
    match selected {
        Some((name, line)) => {
            let name = if name.eq_ignore_ascii_case("Auto") {
                theater
                    .map(str::to_ascii_uppercase)
                    .filter(|name| profiles.contains_key(name))
                    .or_else(|| fallback.map(|(_, name)| name.to_ascii_uppercase()))
                    .ok_or_else(|| {
                        diagnostic(
                            source,
                            "VisualAssets",
                            line,
                            "Auto requires a matching theater or FallbackProfile",
                        )
                    })?
            } else {
                name.to_ascii_uppercase()
            };
            profiles.remove(&name).map(Some).ok_or_else(|| {
                diagnostic(
                    source,
                    "VisualAssets",
                    line,
                    format!("unknown asset profile {name}"),
                )
            })
        }
        None if profiles.is_empty() => Ok(None),
        None => Err(diagnostic(
            source,
            "VisualAssets",
            0,
            "SelectedProfile is required when asset profiles are declared",
        )),
    }
}

pub(super) fn validated_mode(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    profile: Option<&AssetProfile>,
) -> Result<Option<DiscoveryMode>, IniError> {
    let discovery_line = fields.get("ImageDiscovery").map_or(line, |(at, _)| *at);
    let discovery = mode(fields, source, section)?;
    if let Some(mode) = discovery {
        let profile = profile.ok_or_else(|| {
            diagnostic(
                source,
                section,
                discovery_line,
                "ImageDiscovery requires SelectedProfile",
            )
        })?;
        if !profile.supports(mode) {
            return Err(diagnostic(
                source,
                section,
                discovery_line,
                "ImageDiscovery requires an Extension in the selected profile",
            ));
        }
    }
    Ok(discovery)
}

pub(super) fn mode(
    fields: &mut Fields,
    source: &str,
    section: &str,
) -> Result<Option<DiscoveryMode>, IniError> {
    let Some((line, value)) = fields.remove("ImageDiscovery") else {
        return Ok(None);
    };
    match value.as_str() {
        "Literal" => Ok(None),
        "Extension" => Ok(Some(DiscoveryMode::Extension)),
        "Letters" => Ok(Some(DiscoveryMode::Letters)),
        "Both" => Ok(Some(DiscoveryMode::Both)),
        _ => Err(diagnostic(
            source,
            section,
            line,
            "ImageDiscovery must be Literal, Extension, Letters or Both",
        )),
    }
}

impl AssetProfile {
    pub(super) fn extension(&self) -> Option<&str> {
        self.extension.as_deref()
    }

    pub(super) fn supports(&self, mode: DiscoveryMode) -> bool {
        mode == DiscoveryMode::Letters || self.extension.is_some()
    }

    pub(crate) fn candidates(&self, name: &str, mode: DiscoveryMode) -> Vec<String> {
        let (directory, filename) = name
            .rsplit_once('/')
            .map_or(("", name), |(dir, file)| (dir, file));
        let (stem, ext) = filename.rsplit_once('.').unwrap_or((filename, ""));
        let use_letters = matches!(mode, DiscoveryMode::Letters | DiscoveryMode::Both);
        let extension = if matches!(mode, DiscoveryMode::Extension | DiscoveryMode::Both) {
            self.extension.as_deref().unwrap_or(ext)
        } else {
            ext
        };
        let make = |second: Option<char>| {
            let mut chars: Vec<char> = stem.chars().collect();
            if use_letters
                && let Some(second) = second
                && chars.len() > 1
            {
                chars[1] = second;
            }
            let name: String = chars.into_iter().collect();
            let filename = if extension.is_empty() {
                name
            } else {
                format!("{name}.{extension}")
            };
            if directory.is_empty() {
                filename
            } else {
                format!("{directory}/{filename}")
            }
        };
        let mut result = vec![make(self.second)];
        if use_letters && let Some(fallback) = self.fallback_second {
            let candidate = make(Some(fallback));
            if !result
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&candidate))
            {
                result.push(candidate);
            }
        }
        if !result
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(name))
        {
            result.push(name.to_owned());
        }
        result
    }
}
