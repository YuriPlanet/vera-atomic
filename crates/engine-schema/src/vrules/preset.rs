// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Offline compilation and mounting of anonymous preset libraries.

mod codec;
mod expression;
mod normalize;

use super::{PackError, PackKind, StripMode, decode_envelope, encode_envelope};
use crate::{Compilation, Diagnostic, IniLayer};

#[derive(Clone, Debug, Eq, PartialEq)]
enum Part {
    Text(String),
    Private(u32),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Record {
    kind: String,
    name: Vec<Part>,
    public_name: bool,
    fields: Vec<(Vec<Part>, Vec<Part>)>,
}

/// Parsed library with anonymous identifiers and without source locations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PresetPack {
    records: Vec<Record>,
}

/// Parse and normalize an authored library before either mounting or exporting it.
pub fn compile_preset_library(layers: &[IniLayer<'_>]) -> Result<PresetPack, Vec<Diagnostic>> {
    normalize::compile(layers)
}

fn fingerprint(payload: &[u8]) -> u64 {
    b"VRULES-PRESET"
        .iter()
        .chain(payload)
        .fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        })
}

/// Encode an anonymous library as an integrity-checked container.
pub fn export_preset_pack(pack: &PresetPack) -> Result<Vec<u8>, PackError> {
    let payload = codec::encode(pack)?;
    encode_envelope(
        PackKind::PresetPack,
        StripMode::Bindings,
        fingerprint(&payload),
        &payload,
    )
}

/// Read and validate an anonymous library from an untrusted container.
pub fn read_preset_pack(bytes: &[u8]) -> Result<PresetPack, PackError> {
    let (mode, expected, payload) = decode_envelope(bytes, PackKind::PresetPack)?;
    if mode != StripMode::Bindings {
        return Err(PackError::InvalidPayload("invalid preset strip mode"));
    }
    if fingerprint(payload) != expected {
        return Err(PackError::FingerprintMismatch);
    }
    let pack = codec::decode(payload)?;
    let text = materialize(&pack, 0);
    let (sections, mut errors) = crate::rule_compiler::load_sections(&[IniLayer {
        name: "<preset pack>",
        text: &text,
    }]);
    crate::rule_compiler::preset::validate_library(&sections, &mut errors);
    if !errors.is_empty() {
        return Err(PackError::InvalidPayload("invalid preset definitions"));
    }
    Ok(pack)
}

fn materialize(pack: &PresetPack, namespace: usize) -> String {
    let mut text = String::new();
    for record in &pack.records {
        if matches!(
            record.kind.as_str(),
            "Pathfinding" | "EntityDefaults" | "ElevationModel" | "FogOfWar"
        ) {
            text.push_str(&format!("[{}]\n", record.kind));
        } else {
            text.push_str(&format!(
                "[{}:{}]\n",
                record.kind,
                render(&record.name, namespace)
            ));
        }
        for (key, value) in &record.fields {
            text.push_str(&render(key, namespace));
            text.push('=');
            text.push_str(&render(value, namespace));
            text.push('\n');
        }
    }
    text
}

fn render(parts: &[Part], namespace: usize) -> String {
    let mut value = String::new();
    for part in parts {
        match part {
            Part::Text(text) => value.push_str(text),
            Part::Private(id) => value.push_str(&format!("__Vrp{namespace}_{id:010}")),
        }
    }
    value
}

/// Mount libraries in order beneath normal authored rule layers.
pub fn compile_with_preset_packs(
    packs: &[PresetPack],
    layers: &[IniLayer<'_>],
) -> Result<Compilation, Vec<Diagnostic>> {
    // This namespace is created only by the anonymous IR, never by authored layers.
    let (authored, _) = crate::rule_compiler::load_sections(layers);
    let reserved: Vec<_> = authored
        .values()
        .filter(|section| section.name.starts_with("__Vrp"))
        .map(|section| Diagnostic {
            source: section.location.source.clone(),
            section: section.location.section.clone(),
            line: section.location.line,
            message: "section name uses the reserved preset-pack namespace".into(),
        })
        .collect();
    if !reserved.is_empty() {
        return Err(reserved);
    }
    let texts: Vec<String> = packs
        .iter()
        .enumerate()
        .map(|(namespace, pack)| materialize(pack, namespace))
        .collect();
    let pack_layers = texts.iter().map(|text| IniLayer {
        name: "<preset pack>",
        text,
    });
    let all: Vec<_> = pack_layers.chain(layers.iter().copied()).collect();
    let private_templates = packs
        .iter()
        .enumerate()
        .flat_map(|(namespace, pack)| {
            pack.records
                .iter()
                .filter(|record| record.kind == "PresetSection")
                .map(move |record| (render(&record.name, namespace), record.public_name))
        })
        .collect();
    let mut compilation =
        crate::rule_compiler::compile_layers_with_private_templates(&all, &private_templates)?;
    for symbol in &mut compilation.symbols.entries {
        if (0..packs.len()).any(|namespace| symbol.name.starts_with(&format!("__Vrp{namespace}_")))
        {
            symbol.externally_bindable = false;
            symbol.private_to_preset_pack = true;
        }
    }
    Ok(compilation)
}

#[test]
fn packed_alias_cannot_reintroduce_a_retired_field() {
    let mut pack = compile_preset_library(&[IniLayer{
        name: "test.ini",
        text: "[Preset:Move]\nHostKinds=Locomotor\nArguments=Rate\nType.Rate=Int\n[PresetCompat:Alias]\nPreset=Move\nHostKinds=Locomotor\nMap.Rate=Drive.Rate\n"
    }]).unwrap();
    assert_eq!(
        read_preset_pack(&export_preset_pack(&pack).unwrap()).unwrap(),
        pack
    );
    let record = pack
        .records
        .iter_mut()
        .find(|record| record.kind == "PresetCompat")
        .unwrap();
    let (_, alias) = record
        .fields
        .iter_mut()
        .find(|(_, value)| value == &[Part::Text("Drive.Rate".into())])
        .unwrap();
    *alias = vec![Part::Text("Speed".into())];
    let bytes = export_preset_pack(&pack).unwrap();
    assert!(matches!(
        read_preset_pack(&bytes),
        Err(PackError::InvalidPayload("invalid preset definitions"))
    ));
}
