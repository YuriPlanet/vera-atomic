// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Layered loader and typed rule compilation.
const RULES_MAGIC: &[u8] = b"VA\0";

mod cell_placement;
mod cell_query;
mod compile;
mod decode;
pub(crate) use decode::decode_tables;
mod cycles;
mod elevation;
mod encode;
mod fog;
mod navigation;
mod ops;
pub(crate) mod parse;
mod passage;
mod pathfinding;
pub(crate) mod preset;
mod schema;
mod terrain;
mod tile_resource;
mod typed;
pub use cell_placement::{
    CellOccupancy, CellPlacementDef, CellPlacementOrder, LandVariant, PlacementHouse, SpanRule,
    WeightedChoice, WeightedChoiceDef,
};
pub use cell_query::{
    CellBlockFilter, CellOccupancyFilter, CellQueryDef, CellQueryShape, CellResourceFilter,
    CellSelector, CellSite,
};
pub use fog::{FogMode, FogOfWarDef};
pub use navigation::{OccupiedSurfacePolicy, SurfaceLinkDef, SurfacePoint, SurfaceSpanDef};
pub use passage::{PassageDecision, PassageRelation, PassageRule, PassageVisibility};
pub use pathfinding::{
    BlockedGoal, CornerMode, GroupFormation, Heuristic, PathSmoothing, PathfindingDef,
    UnreachableGoal,
};
pub use terrain::{LandType, LandTypeMask, SurfaceMask};
mod value_expr;
use crate::{Compilation, Diagnostic, SourceLocation};
use std::collections::{BTreeMap, BTreeSet};
pub use typed::*;
#[derive(Clone, Copy, Debug)]
pub struct IniLayer<'a> {
    pub name: &'a str,
    pub text: &'a str,
}
#[derive(Clone, Debug)]
pub(crate) struct Field {
    pub alternatives: Vec<Field>,
    pub number: Option<preset::calc::Number>,
    pub value: String,
    pub location: SourceLocation,
}
#[derive(Clone, Debug)]
pub(crate) struct Section {
    pub kind: String,
    pub name: String,
    pub externally_bindable: Option<bool>,
    pub private_to_preset_pack: bool,
    pub location: SourceLocation,
    pub fields: BTreeMap<String, Field>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Symbol {
    pub kind: Kind,
    pub id: u32,
    pub name: String,
    /// Whether presentation and scenario configuration may bind this name.
    pub externally_bindable: bool,
    /// The symbol is an anonymous implementation detail of a mounted preset pack.
    pub private_to_preset_pack: bool,
    pub location: SourceLocation,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Kind {
    Tag,
    Counter,
    Entity,
    Event,
    Condition,
    Effect,
    Ability,
    Filter,
    UiBinding,
    CastStep,
    DataLink,
    QueueManager,
    UiButton,
    Locomotor,
    UiSlot,
    Armor,
    Warhead,
    CellField,
    TileEffect,
    SearchArea,
    ValueExpr,
    Status,
    ElevationModel,
    TileResource,
    CellPlacement,
    CellQuery,
    Pathfinding,
    SurfaceSpan,
    SurfaceLink,
    FogOfWar,
}
pub(crate) fn encode_tables(t: &TypedTables) -> Vec<u8> {
    encode::encode(t)
}
pub(crate) fn encode_simulation_tables(t: &TypedTables) -> Vec<u8> {
    encode::encode_simulation(t)
}
pub(crate) fn threat_sources_fingerprint(t: &TypedTables) -> u64 {
    encode::threat_sources_fingerprint(t)
}
type SectionKey = (String, String);
type Sections = BTreeMap<SectionKey, Section>;
pub(crate) fn valid_rule_kind(kind: &str) -> bool {
    schema::kind(kind).is_some() || kind == "EntityDefaults"
}
pub(crate) fn externally_bindable_kind(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Tag
            | Kind::Counter
            | Kind::Entity
            | Kind::Condition
            | Kind::Ability
            | Kind::UiButton
            | Kind::UiBinding
            | Kind::UiSlot
            | Kind::Warhead
            | Kind::Status
            | Kind::CellField
            | Kind::TileResource
    )
}
pub(crate) fn load_sections(layers: &[IniLayer<'_>]) -> (Sections, Vec<Diagnostic>) {
    let mut errors = Vec::new();
    let mut sections: BTreeMap<(String, String), Section> = BTreeMap::new();
    for layer in layers {
        let mut current: Option<(String, String)> = None;
        let mut seen = BTreeSet::new();
        let mut keys = BTreeSet::new();
        for entry in crate::ini_text::lines(layer.text) {
            let line = entry.number;
            let text = entry.content;
            if text.is_empty() {
                continue;
            }
            if text.starts_with('[') {
                current = None;
                let Some(inner) = entry.section() else {
                    errors.push(error(layer.name, "", line, "invalid section header"));
                    continue;
                };
                let Some((kind, name)) = inner.split_once(':').or_else(|| {
                    matches!(
                        inner,
                        "ElevationModel" | "EntityDefaults" | "Pathfinding" | "FogOfWar"
                    )
                    .then_some((inner, "Global"))
                }) else {
                    errors.push(error(layer.name, inner, line, "expected Kind:Name"));
                    continue;
                };
                let (kind, name) = (kind.trim(), name.trim());
                if kind == "ElevationModel" && inner != "ElevationModel" {
                    errors.push(error(layer.name, inner, line, "expected [ElevationModel]"));
                    continue;
                }
                if kind == "EntityDefaults" && inner != "EntityDefaults" {
                    errors.push(error(layer.name, inner, line, "expected [EntityDefaults]"));
                    continue;
                }
                if kind == "Pathfinding" && inner != "Pathfinding" {
                    errors.push(error(layer.name, inner, line, "expected [Pathfinding]"));
                    continue;
                }
                if kind == "FogOfWar" && inner != "FogOfWar" {
                    errors.push(error(layer.name, inner, line, "expected [FogOfWar]"));
                    continue;
                }
                if !is_rule_section_kind(kind) || !crate::named(name) {
                    errors.push(error(
                        layer.name,
                        inner,
                        line,
                        "invalid section kind or name",
                    ));
                    continue;
                }
                let id = (kind.to_owned(), name.to_owned());
                if !seen.insert(id.clone()) {
                    errors.push(error(layer.name, inner, line, "duplicate section in layer"));
                    continue;
                }
                if kind == "PresetCompat" && sections.contains_key(&id) {
                    errors.push(error(
                        layer.name,
                        inner,
                        line,
                        "duplicate compatibility declaration across libraries",
                    ));
                    continue;
                }
                sections.entry(id.clone()).or_insert_with(|| Section {
                    kind: kind.into(),
                    name: name.into(),
                    externally_bindable: None,
                    private_to_preset_pack: false,
                    location: SourceLocation {
                        source: layer.name.into(),
                        section: inner.into(),
                        line,
                    },
                    fields: BTreeMap::new(),
                });
                if matches!(
                    kind,
                    "Preset" | "PresetSection" | "PresetBinding" | "PresetCompat"
                ) {
                    sections.get_mut(&id).unwrap().location = SourceLocation {
                        source: layer.name.into(),
                        section: inner.into(),
                        line,
                    };
                }
                current = Some(id);
            } else {
                let Some(id) = current.as_ref() else {
                    errors.push(error(layer.name, "", line, "key outside a section"));
                    continue;
                };
                let label = format!("{}:{}", id.0, id.1);
                let Some((key, value)) = entry.pair() else {
                    errors.push(error(layer.name, &label, line, "expected key=value"));
                    continue;
                };
                let key = key.trim();
                if key.is_empty() || !keys.insert((id.clone(), key.to_owned())) {
                    errors.push(error(
                        layer.name,
                        &label,
                        line,
                        "empty or duplicate key in layer",
                    ));
                    continue;
                }
                sections.get_mut(id).unwrap().fields.insert(
                    key.into(),
                    Field {
                        alternatives: Vec::new(),
                        number: None,
                        value: value.trim().into(),
                        location: SourceLocation {
                            source: layer.name.into(),
                            section: label,
                            line,
                        },
                    },
                );
            }
        }
    }
    (sections, errors)
}

/// Whether a section kind belongs to the Atomic rule compiler.
pub fn is_rule_section_kind(kind: &str) -> bool {
    schema::kind(kind).is_some()
        || kind == "EntityDefaults"
        || matches!(
            kind,
            "Preset" | "PresetSection" | "PresetBinding" | "PresetCompat"
        )
}
pub fn compile_layers(layers: &[IniLayer<'_>]) -> Result<Compilation, Vec<Diagnostic>> {
    compile_layers_with_private_templates(layers, &BTreeMap::new())
}
pub(crate) fn compile_layers_with_private_templates(
    layers: &[IniLayer<'_>],
    private_templates: &BTreeMap<String, bool>,
) -> Result<Compilation, Vec<Diagnostic>> {
    let layers: Vec<_> = std::iter::once(IniLayer {
        name: "<built-in presets>",
        text: include_str!("presets.ini"),
    })
    .chain(layers.iter().copied())
    .collect();
    let (mut sections, mut errors) = load_sections(&layers);
    for section in sections.values_mut() {
        let Some(field) = section.fields.remove("@PublicBinding") else {
            continue;
        };
        if !schema::kind(&section.kind).is_some_and(externally_bindable_kind) {
            errors.push(error(
                &field.location.source,
                &field.location.section,
                field.location.line,
                "@PublicBinding is unsupported for this rule kind",
            ));
            continue;
        }
        match field.value.as_str() {
            "yes" => {
                section.externally_bindable = Some(true);
            }
            "no" => {
                section.externally_bindable = Some(false);
            }
            _ => errors.push(error(
                &field.location.source,
                &field.location.section,
                field.location.line,
                "@PublicBinding must be yes or no",
            )),
        }
    }
    preset::expand(&mut sections, &mut errors, private_templates);
    let mut index = parse::Index::default();
    let default_auto_tag = sections
        .remove(&("EntityDefaults".into(), "Global".into()))
        .map(|section| {
            let mut reader = parse::Reader::new(&section, &mut index, &mut errors);
            let enabled = reader.optional::<bool>("AutoNameTag").unwrap_or(true);
            reader.finish();
            enabled
        })
        .unwrap_or(true);
    {
        let entities: Vec<_> = sections
            .values()
            .filter(|s| s.kind == "Entity")
            .map(|s| {
                (
                    s.name.clone(),
                    s.location.clone(),
                    s.externally_bindable,
                    s.private_to_preset_pack,
                )
            })
            .collect();
        for (name, location, externally_bindable, private_to_preset_pack) in entities {
            if let Some(tag) = sections.get(&("Tag".into(), name.clone())) {
                errors.push(error(
                    &tag.location.source,
                    &tag.location.section,
                    tag.location.line,
                    format!(
                        "explicit Tag:{name} conflicts with implicit tag for Entity:{name} ({}:{})",
                        location.source, location.line
                    ),
                ));
            }
            sections
                .entry(("Tag".into(), name.clone()))
                .or_insert_with(|| Section {
                    kind: "Tag".into(),
                    name: name.clone(),
                    externally_bindable,
                    private_to_preset_pack,
                    location: location.clone(),
                    fields: BTreeMap::new(),
                });
            let entity = sections.get_mut(&("Entity".into(), name.clone())).unwrap();
            let mut reader = parse::Reader::new(entity, &mut index, &mut errors);
            let auto_tag = reader
                .optional::<bool>("AutoNameTag")
                .unwrap_or(default_auto_tag);
            entity.fields.remove("AutoNameTag");
            if !auto_tag {
                continue;
            }
            let tags = entity.fields.entry("Tags".into()).or_insert_with(|| Field {
                alternatives: Vec::new(),
                number: None,
                value: String::new(),
                location,
            });
            if !parse::list(&tags.value).is_ok_and(|xs| xs.contains(&name.as_str())) {
                if !tags.value.is_empty() {
                    tags.value.push(',');
                }
                tags.value.push_str(&name);
            }
        }
    }
    compile::compile(sections, errors)
}
pub(super) fn error(
    source: &str,
    section: &str,
    line: usize,
    message: impl Into<String>,
) -> Diagnostic {
    Diagnostic {
        source: source.into(),
        section: section.into(),
        line,
        message: message.into(),
    }
}
