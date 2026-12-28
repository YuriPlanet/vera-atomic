// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile visual parameters against the current typed rules.
mod animation;
mod definition;
mod presets;

use self::animation::clips;
use super::{Remap, VisualConfig, VisualKind, effects, extended};
use crate::ini::{self, IniError, diagnostic as error, required};
use engine_assets::pal_file::Color;
use engine_schema::{RuleKind, Rules, Symbols};
use std::collections::BTreeMap;

const MAX_CONFIG_BYTES: usize = 1024 * 1024;

impl VisualConfig {
    /// Compile visual definitions without changing the simulation rules or symbols.
    pub fn compile(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
    ) -> Result<Self, IniError> {
        Self::compile_for_theater(source, text, rules, symbols, None)
    }

    // The map compiler and the test inventory share the same case-insensitive names.
    pub(crate) fn declared_profiles(
        source: &str,
        text: &str,
    ) -> Result<std::collections::BTreeSet<String>, IniError> {
        Ok(ini::sections(source, text, usize::MAX)?
            .into_iter()
            .filter_map(|s| {
                s.name
                    .strip_prefix("AssetProfile:")
                    .map(str::to_ascii_uppercase)
            })
            .collect::<std::collections::BTreeSet<_>>())
    }

    /// A region changes asset resolution only. Parse each referenced profile
    /// once. All templates and layers retain the same indices and semantics.
    pub fn compile_for_map(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
        theater: &str,
        biomes: &engine_map::theater::Biomes,
    ) -> Result<Self, IniError> {
        let mut root = Self::compile_for_theater(source, text, rules, symbols, Some(theater))?;
        if biomes.is_empty() {
            return Ok(root);
        }
        let mut known = BTreeMap::new();
        let declared = Self::declared_profiles(source, text)?;
        for (&c, name) in biomes {
            if !known.contains_key(name) {
                if known.len() >= 32 || !declared.contains(&name.to_ascii_uppercase()) {
                    return Err(error(
                        source,
                        "VisualAssets",
                        0,
                        format!("invalid biome profile {name} at {c:?}"),
                    ));
                }
                let region = Self::compile_for_theater(source, text, rules, symbols, Some(name))?;
                let index = if region.asset_profile == root.asset_profile {
                    None
                } else {
                    let i = root.regions.len();
                    root.regions.push(region);
                    Some(i)
                };
                known.insert(name, index);
            }
            if let Some(i) = known[name] {
                root.region_index.insert(c, i);
            }
        }
        Ok(root)
    }

    pub(crate) fn expanded_entries(
        source: &str,
        text: &str,
        theater: Option<&str>,
    ) -> Result<(Option<super::discovery::AssetProfile>, Vec<ini::Section>), IniError> {
        if text.len() > MAX_CONFIG_BYTES {
            return Err(error(source, "", 0, "visual INI exceeds size limit"));
        }
        let (discovery_sections, mut sections): (Vec<_>, Vec<_>) =
            presets::expand(source, ini::sections(source, text, usize::MAX)?)?
                .into_iter()
                .partition(|entry| {
                    entry.name == "VisualAssets" || entry.name.starts_with("AssetProfile:")
                });
        let asset_profile = super::discovery::compile(source, discovery_sections, theater)?;
        for entry in &mut sections {
            if let Some((line, value)) = entry.fields.get_mut("Palette")
                && value == "{resourcePalette}"
            {
                *value = asset_profile
                    .as_ref()
                    .and_then(|profile| profile.resource_palette.clone())
                    .ok_or_else(|| {
                        error(
                            source,
                            &entry.name,
                            *line,
                            "resource palette requires an AssetProfile ResourcePalette",
                        )
                    })?;
            }
            for key in ["Palette", "Image", "Images", "SlopeImages"] {
                if let Some((line, value)) = entry.fields.get_mut(key)
                    && (value.contains("{ext}") || value.contains("{theater}"))
                {
                    let ext = asset_profile
                        .as_ref()
                        .and_then(|profile| profile.extension())
                        .ok_or_else(|| {
                            error(
                                source,
                                &entry.name,
                                *line,
                                "asset placeholders require a profile Extension",
                            )
                        })?;
                    *value = value.replace("{ext}", ext).replace("{theater}", ext);
                }
            }
        }
        Ok((asset_profile, sections))
    }

    /// Compile presentation assets using the selected map's theater.
    pub fn compile_for_theater(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
        theater: Option<&str>,
    ) -> Result<Self, IniError> {
        let (asset_profile, mut sections) = Self::expanded_entries(source, text, theater)?;
        let light_detail = super::alpha::quality(source, &mut sections)?;
        let deaths = super::animations::death_clips(source, &mut sections)?;
        let (beam_sections, sections): (Vec<_>, Vec<_>) = sections
            .into_iter()
            .partition(|entry| entry.name.starts_with("BeamVisual:"));
        let mut target_tints = Vec::new();
        let mut beam_styles =
            super::beam::compile(source, beam_sections, symbols, &mut target_tints)?;
        if !light_detail.combat {
            for beam in beam_styles.values_mut() {
                beam.contact.fill(0);
            }
        }
        let (animation_sections, sections): (Vec<_>, Vec<_>) =
            sections.into_iter().partition(|entry| {
                entry.name.starts_with("Animation:") || entry.name.starts_with("AnimationBinding:")
            });
        let mut animations =
            super::animations::compile(source, animation_sections, deaths, rules, symbols)?;
        let (sets, sections): (Vec<_>, Vec<_>) = sections.into_iter().partition(|s| {
            s.name.starts_with("FragmentVoxel:")
                || s.name.starts_with("FragmentSet:")
                || s.name.starts_with("FragmentMotion:")
        });
        let mut resource_art = Vec::new();
        animations.fragments =
            super::fragments::compile(source, sets, &animations.clips, &mut resource_art)?;
        let (terrain_sections, sections): (Vec<_>, Vec<_>) = sections
            .into_iter()
            .partition(|entry| entry.name.starts_with("TerrainShadow:"));
        let terrain_shadows = super::terrain_shadow::compile(source, terrain_sections)?;
        let (emitter_sections, sections): (Vec<_>, Vec<_>) = sections
            .into_iter()
            .partition(|entry| entry.name.starts_with("Emitter:"));
        let emitters = super::emitter::compile(
            source,
            emitter_sections,
            rules,
            symbols,
            &animations.clips,
            light_detail,
        )?;
        let (mut state_sections, sections): (Vec<_>, Vec<_>) = sections
            .into_iter()
            .partition(|entry| entry.name.starts_with("StateTint:"));
        state_sections.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        let state_styles = super::state_tint::compile(source, state_sections, rules, symbols)?;
        let (deck_sections, sections): (Vec<_>, Vec<_>) = sections
            .into_iter()
            .partition(|s| s.name.starts_with("DeckVisual:"));
        let (cursor_sections, mut sections): (Vec<_>, Vec<_>) = sections
            .into_iter()
            .partition(|s| s.name == "CursorAssets" || s.name.starts_with("Cursor:"));
        let cursors = super::cursor::compile(source, cursor_sections, symbols)?;
        let rank = |name: &str| {
            if name.starts_with("Sequence:") {
                0
            } else {
                1 + u8::from(name.starts_with("Layer:"))
            }
        };
        sections.sort_unstable_by(|left, right| {
            (rank(&left.name), &left.name).cmp(&(rank(&right.name), &right.name))
        });
        let mut sequences = BTreeMap::new();
        let mut result = Self {
            cursors,
            tactical: None,
            death_effects: Default::default(),
            rally: None,
            insignia: Default::default(),
            fields: vec![None; rules.cell_fields.len()],
            static_beams: vec![None; rules.templates().len()],
            beam_styles,
            target_tints,
            beam_bindings: vec![BTreeMap::new(); rules.templates().len()],
            terrain_animation: None,
            environment: Default::default(),
            fog_visual: super::fog::FogVisual::default(),
            fallbacks: Default::default(),
            light_detail,
            pulse_sizes: BTreeMap::new(),
            alpha_images: BTreeMap::new(),
            state_styles,
            animations,
            emitters,
            asset_profile,
            regions: Vec::new(),
            region_index: BTreeMap::new(),
            alternate_defs: vec![None; rules.templates().len()],
            terrain_shadows,
            defs: vec![None; rules.templates().len()],
            lighting: None,
            scenes: BTreeMap::new(),
            illumination: vec![None; rules.templates().len()],
            extended_effects: vec![None; rules.templates().len()],
            layers: vec![Vec::new(); rules.templates().len()],
            delivery_layers: false,
            stateful_layers: vec![false; rules.templates().len()],
            resource_art,
            resources: vec![None; rules.tile_resources.len()],
            smudge_art: Vec::new(),
            smudge_catalog: BTreeMap::new(),
            smudge_bindings: vec![None; rules.templates().len()],
            hidden_body: vec![false; rules.templates().len()],
            cast_shadows: [0, 0],
            map_overlays: BTreeMap::new(),
            decks: Default::default(),
            meter_colors: vec![None; rules.ui_slots.len()],
            houses: [None; 32],
        };
        for mut entry in sections {
            result.bind_pulse_sizes(source, &mut entry, rules, symbols)?;
            let section = entry.name.as_str();
            let line = entry.line;
            let fields = &mut entry.fields;
            if section == "HealthDigits"
                || section.starts_with("HealthBar:")
                || section.starts_with("Badge:")
                || section.starts_with("Pips:")
            {
                result.insignia.parse(source, entry, rules, symbols)?;
                continue;
            } else if section == "DeathEffects" {
                result.death_effects =
                    crate::presentation::RemovalFilter::parse(fields, source, section, symbols)?;
            } else if section == "TacticalFeedback" {
                result.tactical = Some(super::tactical::parse(
                    source,
                    entry.fields,
                    symbols,
                    rules,
                )?);
                continue;
            } else if section == "RallyLine" {
                result.rally = Some(super::rally::parse(source, entry.fields)?);
                continue;
            } else if section == "EffectFallbacks" {
                result.fallbacks.read(source, fields)?;
            } else if section == "FogOfWar" {
                result.fog_visual = super::fog::compile(fields, source, section)?;
            } else if section == "WaterGlint" || section.starts_with("ResourceGlint:") {
                result
                    .environment
                    .parse(source, entry, symbols, &result.animations.clips)?;
                continue;
            } else if let Some(name) = section.strip_prefix("HiddenBody:") {
                let id = symbols
                    .template(name)
                    .ok_or_else(|| error(source, section, line, "unknown hidden template"))?;
                result.hidden_body[id.0 as usize] = true;
            } else if section == "CastShadows" {
                for (key, dst) in ["UnitDarkening", "EntranceDarkening"]
                    .into_iter()
                    .zip(&mut result.cast_shadows)
                {
                    *dst = ini::number(fields, source, section, key, 0)?;
                    if *dst > 100 {
                        return Err(error(
                            source,
                            section,
                            line,
                            format!("{key} must be 0..100"),
                        ));
                    }
                }
            } else if section == "TerrainAnimation" {
                result.terrain_animation = Some(super::terrain_animation::compile(
                    fields, source, section, line,
                )?);
            } else if let Some(rank) = section.strip_prefix("Lighting:") {
                let rank = rank.parse::<u8>().map_err(|_| {
                    error(source, section, line, "lighting priority must be 0..255")
                })?;
                let key = super::lighting::switch(fields, source, section, line, symbols, rules)?;
                let ramp = super::lighting::ramp(fields, source, section, line, &key)?;
                let profile = super::lighting::compile(fields, source, section)?;
                if result.scenes.insert(rank, (key, ramp, profile)).is_some() {
                    return Err(error(source, section, line, "duplicate lighting priority"));
                }
            } else if section == "Lighting" {
                result.lighting = Some(super::lighting::compile(fields, source, section)?);
            } else if let Some(name) = section.strip_prefix("Meter:") {
                let id = symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::UiSlot && s.name == name)
                    .ok_or_else(|| error(source, section, line, format!("unknown UiSlot {name}")))?
                    .id as usize;
                let color = required(fields, source, section, line, "Color")?;
                let value = match color.as_str() {
                    "Blue" => [0.2, 0.55, 1.0],
                    "Red" => [1.0, 0.24, 0.22],
                    "Green" => [0.23, 0.85, 0.16],
                    "Yellow" => [1.0, 0.81, 0.14],
                    "White" => [0.88; 3],
                    _ => return Err(error(source, section, line, "invalid meter color")),
                };
                let slot = result
                    .meter_colors
                    .get_mut(id)
                    .ok_or_else(|| error(source, section, line, "invalid UiSlot ID"))?;
                if slot.replace(value).is_some() {
                    return Err(error(source, section, line, "duplicate meter"));
                }
            } else if let Some(name) = section.strip_prefix("Sequence:") {
                if name.is_empty() || name.contains(':') {
                    return Err(error(source, section, line, "Sequence requires a name"));
                }
                let sequence = clips(fields, source, section, line, false)?;
                sequences.insert(name.to_owned(), sequence);
            } else if let Some(name) = section.strip_prefix("MapOverlayVisual:") {
                if name.is_empty() || name.contains(':') {
                    return Err(error(source, section, line, "invalid map overlay name"));
                }
                let mut visual = super::resources::compile(fields, source, section, line, name)?;
                visual.discovery = super::discovery::validated_mode(
                    fields,
                    source,
                    section,
                    line,
                    result.asset_profile.as_ref(),
                )?;
                visual.depth_only = match fields.remove("DepthOnly") {
                    None => false,
                    Some((_, v)) if v == "no" => false,
                    Some((_, v)) if v == "yes" && visual.writes_depth && !visual.shadow => true,
                    Some((at, _)) => {
                        return Err(error(
                            source,
                            section,
                            at,
                            "DepthOnly requires yes/no and masks require depth writes without shadows",
                        ));
                    }
                };
                visual.optional = true;
                for alias in name.split(',').map(str::trim) {
                    if alias.is_empty() {
                        return Err(error(source, section, line, "empty map overlay name"));
                    }
                    let key = alias.to_ascii_lowercase();
                    let mut def = visual.clone();
                    def.template_name = alias.into();
                    def.image = visual.image.replace("{name}", &key);
                    if result.map_overlays.insert(key, def).is_some() {
                        return Err(error(source, section, line, "duplicate map overlay visual"));
                    }
                }
            } else if let Some(name) = section.strip_prefix("SmudgeVisual:") {
                if name.is_empty() || name.contains(':') {
                    return Err(error(source, section, line, "invalid smudge visual name"));
                }
                let key = name.to_ascii_lowercase();
                if result.smudge_catalog.contains_key(&key) {
                    return Err(error(source, section, line, "duplicate SmudgeVisual"));
                }
                let start = result.smudge_art.len();
                result
                    .smudge_art
                    .extend(super::smudge::compile(fields, source, section, line, name)?);
                result
                    .smudge_catalog
                    .insert(key, start..result.smudge_art.len());
            } else if let Some(name) = section.strip_prefix("FieldVisual:") {
                let slot = symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::CellField && s.name == name)
                    .and_then(|s| result.fields.get_mut(s.id as usize))
                    .filter(|entry| entry.is_none())
                    .ok_or_else(|| {
                        error(source, section, line, "unknown or duplicate cell field")
                    })?;
                *slot = Some(super::FieldStyle {
                    color: effects::color(fields, source, section, "Color", [255; 3])?,
                    tint: effects::bounded(fields, source, section, "Tint", 0, 0..=100)?,
                    light: effects::bounded(fields, source, section, "Light", 0, 0..=100)?,
                });
            } else if let Some(name) = section.strip_prefix("ResourceVisual:") {
                let id = symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::TileResource && s.name == name)
                    .ok_or_else(|| {
                        error(
                            source,
                            section,
                            line,
                            format!("unknown tile resource {name}"),
                        )
                    })?
                    .id as usize;
                if result.resources.get(id).is_none_or(Option::is_some) {
                    return Err(error(
                        source,
                        section,
                        line,
                        "duplicate or invalid resource",
                    ));
                }
                result.resources[id] = Some(super::resources::compile_set(
                    fields,
                    source,
                    section,
                    line,
                    name,
                    &mut result.resource_art,
                )?);
            } else if let Some(name) = section.strip_prefix("AlphaImage:") {
                let id = symbols
                    .template(name)
                    .ok_or_else(|| error(source, section, line, "unknown AlphaImage template"))?;
                let image =
                    super::alpha::alpha_image(fields, source, section, line, rules, symbols)?;
                result.alpha_images.insert(id.0, image);
            } else if let Some(name) = section.strip_prefix("Illumination:") {
                let template = symbols
                    .template(name)
                    .ok_or_else(|| error(source, section, line, "unknown Illumination template"))?;
                result.illumination[template.0 as usize] =
                    Some(super::illumination::compile(fields, source, section, line)?);
            } else if let Some(name) = section.strip_prefix("StaticBeam:") {
                let template = symbols
                    .template(name)
                    .ok_or_else(|| error(source, section, line, "unknown StaticBeam template"))?;
                let key = required(fields, source, section, line, "Style")?.to_ascii_lowercase();
                let style = *result
                    .beam_styles
                    .get(&key)
                    .ok_or_else(|| error(source, section, line, "unknown StaticBeam style"))?;
                let ends = [
                    super::emitter::vector(fields, source, section, "From", [0; 3])?,
                    super::emitter::vector(fields, source, section, "To", [0; 3])?,
                ];
                if ends[0] == ends[1]
                    || style.house_color
                    || style.follow
                    || style.target_tint.is_some()
                {
                    return Err(error(
                        source,
                        section,
                        line,
                        "StaticBeam requires distinct endpoints and a fixed style",
                    ));
                }
                result.static_beams[template.0 as usize] =
                    Some(super::beam::StaticBeam { ends, style });
            } else if let Some(name) = section.strip_prefix("VisualEffects:") {
                let template = symbols.template(name).ok_or_else(|| {
                    error(source, section, line, "unknown VisualEffects template")
                })?;
                let tint = extended::state_tint(fields, source, section, line, symbols)?;
                let light = extended::light(fields, source, section, line)?;
                let debris = extended::debris(
                    fields,
                    source,
                    section,
                    line,
                    symbols,
                    &mut result.animations.fragments,
                )?;
                if tint.is_none() && light.is_none() && debris.is_none() {
                    return Err(error(
                        source,
                        section,
                        line,
                        "VisualEffects requires at least one effect",
                    ));
                }
                result.extended_effects[template.0 as usize] = Some(extended::ExtendedVisual {
                    tint,
                    light,
                    debris,
                });
            } else if let Some(id) = section.strip_prefix("House:") {
                let house: usize = id
                    .parse()
                    .map_err(|_| error(source, section, line, "invalid House ID"))?;
                if house >= 32 {
                    return Err(error(source, section, line, "House ID must be 0..31"));
                }
                if result.houses[house].is_some() {
                    return Err(error(source, section, line, "duplicate House ID"));
                }
                let colors = required(fields, source, section, line, "Colors")?;
                let parsed = colors
                    .split(',')
                    .map(|value| {
                        let [r, g, b] = effects::rgb_hex(value.trim())?;
                        Some(Color::rgb(r, g, b))
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| {
                        error(source, section, line, "Colors requires 16 RGB hex colors")
                    })?;
                result.houses[house] = Some(parsed.try_into().map_err(|_| {
                    error(source, section, line, "Colors requires 16 RGB hex colors")
                })?);
            } else if let Some(name) = section.strip_prefix("OptionalVisual:")
                && !name.is_empty()
                && !name.contains(':')
                && symbols.template(name).is_none()
            {
                // This optional template is absent from the current ruleset.
                continue;
            } else if section.starts_with("Visual:")
                || section.starts_with("OptionalVisual:")
                || section.starts_with("Layer:")
            {
                definition::compile(&mut result, source, &mut entry, rules, symbols, &sequences)?;
            } else {
                return Err(error(
                    source,
                    section,
                    line,
                    "unknown visual configuration section",
                ));
            }
            if let Some((key, (at, _))) = entry.fields.into_iter().next() {
                return Err(error(
                    source,
                    &entry.name,
                    at,
                    format!("unknown field {key}"),
                ));
            }
        }
        result.decks =
            super::deck::compile(source, deck_sections, &result.map_overlays, rules, symbols)?;
        super::smudge::require_clip_art(source, &mut result)?;
        for (template, binding) in result.smudge_bindings.iter().enumerate() {
            if let Some(name) = binding
                && !result.smudge_catalog.contains_key(name)
            {
                let section = result.defs[template]
                    .as_ref()
                    .map_or("Visual", |def| def.template_name.as_str());
                return Err(error(
                    source,
                    section,
                    0,
                    format!("unknown Smudge.Art {name}"),
                ));
            }
        }
        for (id, bindings) in result.beam_bindings.iter().enumerate() {
            for ((_, binding), name) in bindings {
                if result
                    .beam_styles
                    .get(name)
                    .is_some_and(|s| s.target_tint.is_some())
                    && !matches!(binding, super::beam::Binding::Linked(..))
                {
                    return Err(error(
                        source,
                        "BeamVisual",
                        0,
                        format!("target tint on {name} requires LinkedEffect"),
                    ));
                }
                if !result.beam_styles.contains_key(name) {
                    return Err(error(
                        source,
                        "BeamVisual",
                        0,
                        format!("unknown FireEffect style {name}"),
                    ));
                }
            }
            for style in &result.emitters[id] {
                if let Some(key) = style.beam()
                    && !bindings.values().any(|name| name == key)
                {
                    return Err(error(
                        source,
                        "Emitter",
                        0,
                        format!("OnBeam {key} needs a matching beam on its host"),
                    ));
                }
            }
        }
        for (i, &hidden) in result.hidden_body.iter().enumerate() {
            if hidden && (result.defs[i].is_some() || result.static_beams[i].is_some()) {
                return Err(error(
                    source,
                    "HiddenBody",
                    0,
                    format!("template {i} also declares a visible body"),
                ));
            }
        }
        let mut groups = BTreeMap::<String, u32>::new();
        for definition in result.defs.iter_mut().flatten() {
            if let Some(connection) = &mut definition.connectivity {
                let next = groups.len() as u32;
                connection.group_id = *groups.entry(connection.group.clone()).or_insert(next);
            }
        }
        let validate_debris = |debris: Option<super::DebrisStyle>,
                               name: &str|
         -> Result<(), IniError> {
            if let Some(d) = debris {
                for part in &result.animations.fragments.choices[d.choices] {
                    use super::fragments::{Image, Landing};
                    let Image::Voxel { voxel, .. } = part.image else {
                        continue;
                    };
                    let template = match voxel {
                        super::fragments::Voxel::Visual(id) => Some(id),
                        super::fragments::Voxel::Asset(_) => None,
                    };
                    let rest = match part.landing {
                        Landing::Rest { template, .. } => template,
                        _ => None,
                    };
                    if !template.into_iter().chain(rest).all(|id| {
                        result.definition(id).is_some_and(|def| {
                            matches!(&def.kind, VisualKind::Vxl { .. }) && def.remap == Remap::None
                        })
                    }) {
                        return Err(error(
                            source,
                            name,
                            0,
                            "Debris.Visual requires a configured VXL primary visual without House remap",
                        ));
                    }
                }
            }
            Ok(())
        };
        for def in result.defs.iter().flatten() {
            validate_debris(def.debris, &format!("Visual:{}", def.template_name))?;
        }
        for (id, effect) in result
            .extended_effects
            .iter()
            .enumerate()
            .filter_map(|(id, effect)| effect.map(|effect| (id, effect)))
        {
            if let Some(def) = result.defs[id].as_ref()
                && ((effect.tint.is_some() && def.state_tint.is_some())
                    || (effect.light.is_some() && def.light.is_some())
                    || (effect.debris.is_some() && def.debris.is_some()))
            {
                return Err(error(
                    source,
                    "VisualEffects",
                    0,
                    "duplicate effect between VisualEffects and Visual",
                ));
            }
            validate_debris(effect.debris, "VisualEffects")?;
        }
        result
            .animations
            .validate_notice_ports(&result.defs, symbols)?;
        super::discovery::expand(&mut result);
        for (index, layers) in result.layers.iter().enumerate() {
            let mut exits = std::collections::BTreeSet::new();
            for layer in layers {
                if let Some(id) = layer.state.exit_ability
                    && (!exits.insert(id)
                        || !matches!(layer.visual.kind, VisualKind::Shp)
                        || layer.visual.infantry.is_some())
                {
                    return Err(error(
                        source,
                        &layer.name,
                        0,
                        "exit requires a unique removal ability and a SHP idle strip",
                    ));
                }
            }
            if let Some(def) = result.defs[index].as_ref() {
                if def.turret_spin_per_tick != 0
                    && (rules.templates()[index].aim.is_some()
                        || !layers.iter().any(|l| l.turret_facing))
                {
                    return Err(error(
                        source,
                        &def.template_name,
                        0,
                        "TurretSpinPerTick requires turret layers and no gameplay Aim axis",
                    ));
                }
                super::building::check_limit(
                    source,
                    &format!("Visual:{}", def.template_name),
                    0,
                    layers.len(),
                )?;
            }
        }
        result.delivery_layers = result
            .defs
            .iter()
            .flatten()
            .any(|d| d.dock_motion.is_some());
        for (flag, layers) in result.stateful_layers.iter_mut().zip(&result.layers) {
            result.delivery_layers |= layers.iter().any(|l| {
                l.state.delivery.is_some()
                    || l.state.servicing.is_some()
                    || l.state.activity.is_some_and(|trigger| {
                        matches!(trigger.source, super::building::ActivitySource::Service(_))
                    })
            });
            *flag = layers.iter().any(|layer| layer.state != Default::default());
        }
        if result.asset_profile.is_none()
            && result
                .defs
                .iter()
                .flatten()
                .chain(result.layers.iter().flatten().map(|layer| &layer.visual))
                .any(|def| def.discovery.is_some())
        {
            return Err(error(
                source,
                "VisualAssets",
                0,
                "ImageDiscovery requires SelectedProfile",
            ));
        }
        Ok(result)
    }
}
