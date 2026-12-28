// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only deck variants. Pairs face the negative then positive axis.
//! Compare include/overlay.hh:249–266 and src/cell.cpp::Draw_Overlay.

use super::VisualDef;
use crate::ini::{Fields, IniError, Section, diagnostic as error};
use engine_schema::{CounterId, Rules, Scope, Symbols};
use std::{
    collections::{BTreeMap, BTreeSet},
    str::FromStr,
};

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Art {
    pub name: String,
    pub data: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(not(any(feature = "window", test)), allow(dead_code))]
pub(crate) struct Style {
    pub along_x: bool,
    pub center_lanes: bool,
    pub intact: Vec<Art>,
    pub transitions: [Art; 2],
    pub cracked: Art,
    pub ends: [Art; 2],
    // Negative and positive abutments, each with its intact and broken frame.
    pub heads: Option<[[Art; 2]; 2]>,
    pub pattern: Option<[u8; 16]>,
    pub damage: Option<(CounterId, i64)>,
    pub shadow_offset: [i32; 2],
}

impl Style {
    fn images_mut(&mut self) -> impl Iterator<Item = &mut Art> {
        self.intact
            .iter_mut()
            .chain(&mut self.transitions)
            .chain(std::iter::once(&mut self.cracked))
            .chain(&mut self.ends)
            .chain(self.heads.iter_mut().flatten().flatten())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Image {
    name: String,
    // Sorted data byte to style index, including any map-only alias.
    frames: Vec<(u8, u32)>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Catalog {
    styles: Vec<Style>,
    images: Vec<Image>,
}

impl Catalog {
    #[cfg(any(feature = "window", test))]
    pub(crate) fn find(&self, name: &str, data: u8) -> Option<&Style> {
        // Match MapOverlayVisual's ASCII fold without allocating on lookup.
        let index = self
            .images
            .binary_search_by(|image| {
                image
                    .name
                    .bytes()
                    .cmp(name.bytes().map(|b| b.to_ascii_lowercase()))
            })
            .ok()?;
        let frames = &self.images[index].frames;
        let at = frames.binary_search_by_key(&data, |&(byte, _)| byte).ok()?;
        self.styles.get(frames[at].1 as usize)
    }
}

fn values<T: FromStr + Default + Copy, const N: usize>(text: &str) -> Option<[T; N]> {
    let mut parts = text.split(',');
    let mut result = [T::default(); N];
    for item in &mut result {
        *item = parts.next()?.trim().parse().ok()?;
    }
    parts.next().is_none().then_some(result)
}

fn damage(
    source: &str,
    section: &str,
    fields: &mut Fields,
    rules: &Rules,
    symbols: &Symbols,
) -> Result<Option<(CounterId, i64)>, IniError> {
    let ((at, name), (line, value)) =
        match (fields.remove("DamageCounter"), fields.remove("DamageAt")) {
            (None, None) => return Ok(None),
            (Some(counter), Some(at)) => (counter, at),
            (Some((line, _)), None) | (None, Some((line, _))) => {
                return Err(error(
                    source,
                    section,
                    line,
                    "DamageCounter and DamageAt must be specified together",
                ));
            }
        };
    let (id, counter) = symbols
        .counter(&name)
        .and_then(|id| Some((id, rules.counters().get(id.0 as usize)?)))
        .filter(|(_, c)| c.scope == Scope::Entity)
        .ok_or_else(|| {
            error(
                source,
                section,
                at,
                format!("DamageCounter requires an Entity counter, got {name}"),
            )
        })?;
    let threshold = value
        .parse::<i64>()
        .ok()
        .filter(|&v| counter.initial < v && v <= counter.max)
        .ok_or_else(|| {
            error(
                source,
                section,
                line,
                format!(
                    "DamageAt must be above {} and at most {}",
                    counter.initial, counter.max
                ),
            )
        })?;
    Ok(Some((id, threshold)))
}

pub(super) fn compile(
    source: &str,
    sections: Vec<Section>,
    overlays: &BTreeMap<String, VisualDef>,
    rules: &Rules,
    symbols: &Symbols,
) -> Result<Catalog, IniError> {
    let mut names = BTreeSet::new();
    let mut styles = Vec::with_capacity(sections.len());
    let mut images: BTreeMap<String, Vec<(u8, u32)>> = BTreeMap::new();
    for Section {
        name: section,
        line,
        mut fields,
    } in sections
    {
        let label = section.strip_prefix("DeckVisual:").unwrap_or_default();
        if label.is_empty()
            || label.trim() != label
            || label.contains(':')
            || !names.insert(label.to_ascii_lowercase())
        {
            return Err(error(
                source,
                &section,
                line,
                "DeckVisual requires a unique name",
            ));
        }
        let slot = styles.len();
        let has_heads = fields.contains_key("Heads");
        let lanes = fields.remove("LaneData");
        let center_lanes = match fields.remove("LaneAnchor") {
            None => false,
            Some((_, mode)) if lanes.is_some() && mode == "Cell" => false,
            Some((_, mode)) if lanes.is_some() && mode == "Center" => true,
            Some((at, _)) => {
                return Err(error(
                    source,
                    &section,
                    at,
                    "LaneAnchor requires LaneData and must be Cell or Center",
                ));
            }
        };
        if let Some((at, _)) = &lanes
            && fields.contains_key("DefaultData")
        {
            return Err(error(
                source,
                &section,
                *at,
                "LaneData and DefaultData cannot be combined",
            ));
        }
        let mut take = |key: &str| {
            fields
                .remove(key)
                .ok_or_else(|| error(source, &section, line, format!("missing {key}")))
        };
        let (at, axis) = take("Axis")?;
        let along_x = match axis.as_str() {
            "X" => true,
            "Y" => false,
            _ => return Err(error(source, &section, at, "Axis must be X or Y")),
        };

        // One entry per data-selected map image. These are local frame numbers,
        // before applying MapOverlayVisual.Start, exactly as in resolve_map_overlay.
        let mut register =
            |at: usize, name: &str, data: u8, slot: usize| -> Result<&VisualDef, IniError> {
                let key = name.to_ascii_lowercase();
                let def = overlays.get(&key).ok_or_else(|| {
                    error(
                        source,
                        &section,
                        at,
                        format!("unknown MapOverlayVisual {name}"),
                    )
                })?;
                // The surface picking index is built once, before any changes of artwork.
                if def.depth_only || !def.writes_depth {
                    return Err(error(
                        source,
                        &section,
                        at,
                        format!(
                            "deck frame {name}:{data} requires DepthOnly=no and WriteDepth=yes"
                        ),
                    ));
                }
                if u32::from(data) >= def.idle.frames {
                    return Err(error(
                        source,
                        &section,
                        at,
                        format!(
                            "{name}:{data} exceeds MapOverlayVisual Frames={}",
                            def.idle.frames
                        ),
                    ));
                }
                let frames = images.entry(key).or_default();
                let index = match frames.binary_search_by_key(&data, |&(byte, _)| byte) {
                    Ok(_) => {
                        return Err(error(
                            source,
                            &section,
                            at,
                            format!("duplicate deck frame {name}:{data}"),
                        ));
                    }
                    Err(index) => index,
                };
                frames.insert(index, (data, slot as u32));
                Ok(def)
            };
        let mut art = |key: &str, min: usize, max: usize| -> Result<Vec<Art>, IniError> {
            let (at, list) = take(key)?;
            let invalid = || {
                error(
                    source,
                    &section,
                    at,
                    format!("{key} requires {min}..{max} MapOverlayVisual:data entries"),
                )
            };
            let mut items = Vec::with_capacity(max);
            for item in list.split(',') {
                if items.len() == max {
                    return Err(invalid());
                }
                let (image, data) = item.split_once(':').ok_or_else(invalid)?;
                let data = data.trim().parse::<u8>().map_err(|_| invalid())?;
                let def = register(at, image.trim(), data, slot)?;
                items.push(Art {
                    name: def.template_name.clone(),
                    data,
                });
            }
            if items.len() < min {
                return Err(invalid());
            }
            Ok(items)
        };
        let intact = art("Intact", 1, 4)?;
        let transitions = art("Transitions", 2, 2)?.try_into().expect("checked pair");
        let cracked = art("Cracked", 1, 1)?.pop().expect("checked single frame");
        let ends = art("Ends", 2, 2)?.try_into().expect("checked pair");
        let heads = if has_heads {
            let [a, b, c, d]: [Art; 4] =
                art("Heads", 4, 4)?.try_into().expect("checked head pairs");
            Some([[a, b], [c, d]])
        } else {
            None
        };
        if let Some((at, value)) = fields.remove("DefaultData") {
            let data = value
                .parse::<u8>()
                .map_err(|_| error(source, &section, at, "DefaultData must be a data byte"))?;
            register(at, &intact[0].name, data, slot)?;
        }
        let pattern = fields
            .remove("Pattern")
            .map(|(at, value)| {
                values::<u8, 16>(&value)
                    .filter(|items| items.iter().all(|&i| usize::from(i) < intact.len()))
                    .ok_or_else(|| {
                        error(
                            source,
                            &section,
                            at,
                            "Pattern requires 16 zero-based Intact indices",
                        )
                    })
            })
            .transpose()?;
        let shadow_offset = fields
            .remove("ShadowOffset")
            .map(|(at, value)| {
                values::<i32, 2>(&value)
                    .filter(|items| items.iter().all(|v| v.unsigned_abs() <= 256))
                    .ok_or_else(|| {
                        error(
                            source,
                            &section,
                            at,
                            "ShadowOffset requires two pixel offsets within +/-256",
                        )
                    })
            })
            .transpose()?
            .unwrap_or([0, 0]);
        let damage = damage(source, &section, &mut fields, rules, symbols)?;
        if let Some((key, (at, _))) = fields.into_iter().next() {
            return Err(error(source, &section, at, format!("unknown field {key}")));
        }
        styles.push(Style {
            along_x,
            center_lanes,
            intact,
            transitions,
            cracked,
            ends,
            heads,
            pattern,
            damage,
            shadow_offset,
        });
        if let Some((at, list)) = lanes {
            let center = styles[slot].intact[0].data;
            // At a common data byte, unique (name, data) keys already ensure distinct names.
            if !styles[slot].images_mut().all(|a| a.data == center) {
                return Err(error(
                    source,
                    &section,
                    at,
                    "LaneData requires distinct images sharing one center data byte",
                ));
            }
            for value in list.split(',') {
                let data = value.trim().parse::<u8>().map_err(|_| {
                    error(
                        source,
                        &section,
                        at,
                        "LaneData requires a nonempty list of data bytes",
                    )
                })?;
                let mut lane = styles[slot].clone();
                for image in lane.images_mut() {
                    register(at, &image.name, data, styles.len())?;
                    image.data = data;
                }
                styles.push(lane);
            }
        }
    }
    Ok(Catalog {
        styles,
        images: images
            .into_iter()
            .map(|(name, frames)| Image { name, frames })
            .collect(),
    })
}
