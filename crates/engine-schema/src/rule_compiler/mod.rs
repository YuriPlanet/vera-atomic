//! Layered loader and typed rule compilation.
mod compile;
mod encode;
mod ops;
mod parse;
mod preset;
mod schema;
mod typed;
use crate::{Compilation, Diagnostic, SourceLocation};
use std::collections::{BTreeMap, BTreeSet};
pub use typed::*;
#[derive(Clone, Copy, Debug)]
pub struct IniLayer<'a> {
    pub name: &'a str,
    pub text: &'a str,
}
#[derive(Clone, Debug)]
pub(super) struct Field {
    pub value: String,
    pub location: SourceLocation,
}
#[derive(Clone, Debug)]
pub(super) struct Section {
    pub kind: String,
    pub name: String,
    pub location: SourceLocation,
    pub fields: BTreeMap<String, Field>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Symbol {
    pub kind: Kind,
    pub id: u32,
    pub name: String,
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
    WeaponSlot,
    UiBinding,
    CastStep,
    DataLink,
    QueueManager,
    UiButton,
    Locomotor,
    UiSlot,
    UiPanel,
    Rule,
}
pub(crate) fn encode_tables(t: &TypedTables) -> Vec<u8> {
    encode::encode(t)
}
fn is_legacy(sections: &BTreeMap<(String, String), Section>) -> bool {
    sections.values().all(|s| {
        matches!(s.kind.as_str(), "Tag" | "Counter" | "Entity" | "Rule")
            && (s.kind != "Entity"
                || (s.fields.contains_key("Tags") && s.fields.keys().all(|k| k == "Tags")))
    })
}
type SectionKey = (String, String);
type Sections = BTreeMap<SectionKey, Section>;
type Order = BTreeMap<SectionKey, usize>;
pub(super) fn load_sections(layers: &[IniLayer<'_>]) -> (Sections, Order, Vec<Diagnostic>) {
    let mut errors = Vec::new();
    let mut sections: BTreeMap<(String, String), Section> = BTreeMap::new();
    let mut order = BTreeMap::new();
    let mut next_order = 0usize;
    for layer in layers {
        let mut current: Option<(String, String)> = None;
        let mut seen = BTreeSet::new();
        let mut keys = BTreeSet::new();
        for (i, raw) in layer.text.lines().enumerate() {
            let line = i + 1;
            let text = raw.split(';').next().unwrap_or("").trim();
            if text.is_empty() {
                continue;
            }
            if text.starts_with('[') {
                current = None;
                let Some(inner) = text.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
                    errors.push(error(layer.name, "", line, "invalid section header"));
                    continue;
                };
                let Some((kind, name)) = inner.split_once(':') else {
                    errors.push(error(layer.name, inner, line, "expected Kind:Name"));
                    continue;
                };
                let (kind, name) = (kind.trim(), name.trim());
                if (schema::kind(kind).is_none()
                    && !matches!(
                        kind,
                        "Preset" | "PresetSection" | "PresetBinding" | "PresetCompat"
                    ))
                    || !crate::named(name)
                {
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
                if !order.contains_key(&id) {
                    order.insert(id.clone(), next_order);
                    next_order += 1;
                }
                sections.entry(id.clone()).or_insert_with(|| Section {
                    kind: kind.into(),
                    name: name.into(),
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
                let Some((key, value)) = text.split_once('=') else {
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
    (sections, order, errors)
}
pub fn compile_layers(layers: &[IniLayer<'_>]) -> Result<Compilation, Vec<Diagnostic>> {
    let layers: Vec<_> = std::iter::once(IniLayer {
        name: "<built-in presets>",
        text: include_str!("presets.ini"),
    })
    .chain(layers.iter().copied())
    .collect();
    let (mut sections, order, mut errors) = load_sections(&layers);
    preset::expand(&mut sections, &mut errors);
    let legacy = is_legacy(&sections);
    if !legacy {
        let entities: Vec<_> = sections
            .values()
            .filter(|s| s.kind == "Entity")
            .map(|s| (s.name.clone(), s.location.clone()))
            .collect();
        for (name, location) in entities {
            sections
                .entry(("Tag".into(), name.clone()))
                .or_insert_with(|| Section {
                    kind: "Tag".into(),
                    name: name.clone(),
                    location: location.clone(),
                    fields: BTreeMap::new(),
                });
            let entity = sections.get_mut(&("Entity".into(), name.clone())).unwrap();
            let tags = entity.fields.entry("Tags".into()).or_insert_with(|| Field {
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
    compile::compile(sections, order, legacy, errors)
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
