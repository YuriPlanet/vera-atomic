// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Part, PresetPack, Record};
use crate::vrules::{MAX_VRULES_PAYLOAD_BYTES, PackError};
use std::collections::{BTreeMap, BTreeSet};

const BAD: PackError = PackError::InvalidPayload("invalid preset record");
const MAX_ITEMS: usize = 262_144;

fn number(out: &mut Vec<u8>, value: usize) -> Result<(), PackError> {
    append(
        out,
        &u32::try_from(value)
            .map_err(|_| PackError::TooLarge)?
            .to_le_bytes(),
    )
}

fn append(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), PackError> {
    if out
        .len()
        .checked_add(bytes.len())
        .is_none_or(|size| size > MAX_VRULES_PAYLOAD_BYTES)
    {
        return Err(PackError::TooLarge);
    }
    out.try_reserve(bytes.len())
        .map_err(|_| PackError::TooLarge)?;
    out.extend_from_slice(bytes);
    Ok(())
}

fn string(out: &mut Vec<u8>, value: &str) -> Result<(), PackError> {
    number(out, value.len())?;
    append(out, value.as_bytes())
}

fn parts(out: &mut Vec<u8>, value: &[Part]) -> Result<(), PackError> {
    number(out, value.len())?;
    for part in value {
        match part {
            Part::Text(text) => {
                append(out, &[0])?;
                string(out, text)?;
            }
            Part::Private(id) => {
                append(out, &[1])?;
                append(out, &id.to_le_bytes())?;
            }
        }
    }
    Ok(())
}

pub(super) fn encode(pack: &PresetPack) -> Result<Vec<u8>, PackError> {
    validate(pack)?;
    let mut out = Vec::new();
    number(&mut out, pack.records.len())?;
    for record in &pack.records {
        string(&mut out, &record.kind)?;
        parts(&mut out, &record.name)?;
        append(&mut out, &[u8::from(record.public_name)])?;
        number(&mut out, record.fields.len())?;
        for (key, value) in &record.fields {
            parts(&mut out, key)?;
            parts(&mut out, value)?;
        }
        if out.len() > MAX_VRULES_PAYLOAD_BYTES {
            return Err(PackError::TooLarge);
        }
    }
    Ok(out)
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
    remaining_items: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], PackError> {
        let end = self.offset.checked_add(len).ok_or(BAD)?;
        let value = self.bytes.get(self.offset..end).ok_or(BAD)?;
        self.offset = end;
        Ok(value)
    }
    fn u32(&mut self) -> Result<u32, PackError> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| BAD)?,
        ))
    }
    fn count(&mut self, min_bytes: usize) -> Result<usize, PackError> {
        let n = self.u32()? as usize;
        if n > self.bytes.len().saturating_sub(self.offset) / min_bytes || n > self.remaining_items
        {
            return Err(BAD);
        }
        self.remaining_items -= n;
        Ok(n)
    }
    fn string(&mut self) -> Result<String, PackError> {
        let n = self.u32()? as usize;
        let value = std::str::from_utf8(self.take(n)?).map_err(|_| BAD)?;
        if value.contains(['\r', '\n', '\0']) {
            return Err(BAD);
        }
        let mut result = String::new();
        result
            .try_reserve_exact(n)
            .map_err(|_| PackError::TooLarge)?;
        result.push_str(value);
        Ok(result)
    }
    fn parts(&mut self) -> Result<Vec<Part>, PackError> {
        let count = self.count(5)?;
        let mut parts = Vec::new();
        parts
            .try_reserve_exact(count)
            .map_err(|_| PackError::TooLarge)?;
        for _ in 0..count {
            match self.take(1)?[0] {
                0 => parts.push(Part::Text(self.string()?)),
                1 => parts.push(Part::Private(self.u32()?)),
                _ => return Err(BAD),
            }
        }
        Ok(parts)
    }
}

pub(super) fn decode(bytes: &[u8]) -> Result<PresetPack, PackError> {
    let mut reader = Reader {
        bytes,
        offset: 0,
        remaining_items: MAX_ITEMS,
    };
    let count = reader.count(12)?;
    let mut records = Vec::new();
    records
        .try_reserve_exact(count)
        .map_err(|_| PackError::TooLarge)?;
    for _ in 0..count {
        let kind = reader.string()?;
        if kind.is_empty() || !kind.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(BAD);
        }
        let name = reader.parts()?;
        let public_name = match reader.take(1)?[0] {
            0 => false,
            1 => true,
            _ => return Err(BAD),
        };
        let count = reader.count(8)?;
        let mut fields = Vec::new();
        fields
            .try_reserve_exact(count)
            .map_err(|_| PackError::TooLarge)?;
        for _ in 0..count {
            fields.push((reader.parts()?, reader.parts()?));
        }
        records.push(Record {
            kind,
            name,
            public_name,
            fields,
        });
    }
    if reader.offset != bytes.len() {
        return Err(BAD);
    }
    let pack = PresetPack { records };
    validate(&pack)?;
    Ok(pack)
}

fn validate(pack: &PresetPack) -> Result<(), PackError> {
    let mut items = pack.records.len();
    let mut names = BTreeSet::new();
    let mut definitions = Vec::new();
    for record in &pack.records {
        if record.public_name && record.kind != "PresetSection" {
            return Err(BAD);
        }
        if !(crate::rule_compiler::valid_rule_kind(&record.kind)
            || matches!(
                record.kind.as_str(),
                "Preset" | "PresetCompat" | "PresetBinding" | "PresetSection"
            ))
        {
            return Err(BAD);
        }
        let name = super::render(&record.name, 0);
        items = items
            .checked_add(record.name.len())
            .and_then(|n| n.checked_add(record.fields.len()))
            .ok_or(PackError::TooLarge)?;
        if !crate::named(&name) || !names.insert((record.kind.clone(), name)) {
            return Err(BAD);
        }
        let mut fields = BTreeMap::new();
        for (key, value) in &record.fields {
            items = items
                .checked_add(key.len())
                .and_then(|n| n.checked_add(value.len()))
                .ok_or(PackError::TooLarge)?;
            if items > MAX_ITEMS {
                return Err(PackError::TooLarge);
            }
            let key = super::render(key, 0);
            let value = super::render(value, 0);
            if key.is_empty()
                || key.contains(['=', '[', ']', ';', '\r', '\n', '\0'])
                || value.contains([';', '\r', '\n', '\0'])
                || fields.insert(key, value).is_some()
            {
                return Err(BAD);
            }
        }
        if record.public_name
            && !(fields.get("Ensure").is_some_and(|v| v == "yes")
                && fields
                    .get("Kind")
                    .is_some_and(|v| matches!(v.as_str(), "Tag" | "UiSlot")))
        {
            return Err(BAD);
        }
        if record.kind == "Preset" {
            definitions.push(fields);
        }
    }
    if items > MAX_ITEMS {
        return Err(PackError::TooLarge);
    }
    for fields in definitions {
        for (field, kind) in [
            ("Templates", "PresetSection"),
            ("Bindings", "PresetBinding"),
        ] {
            let Some(value) = fields.get(field) else {
                continue;
            };
            if value.trim().is_empty() {
                continue;
            }
            for name in value.split(',').map(str::trim) {
                if name.is_empty() || !names.contains(&(kind.to_owned(), name.to_owned())) {
                    return Err(BAD);
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{fingerprint, read_preset_pack};
    use super::{Part, number, parts, string};
    use crate::vrules::{PackError, PackKind, StripMode, encode_envelope};

    #[test]
    fn authenticated_small_payload_cannot_claim_huge_record_count() {
        let mut payload = u32::MAX.to_le_bytes().to_vec();
        payload.extend_from_slice(&[0; 12]);
        let envelope = encode_envelope(
            PackKind::PresetPack,
            StripMode::Bindings,
            fingerprint(&payload),
            &payload,
        )
        .unwrap();
        assert!(matches!(
            read_preset_pack(&envelope),
            Err(PackError::InvalidPayload(_))
        ));
    }

    #[test]
    fn authenticated_payload_rejects_unknown_kind_and_duplicate_sections() {
        let build = |kind: &str, count: usize| {
            let mut payload = Vec::new();
            number(&mut payload, count).unwrap();
            for _ in 0..count {
                string(&mut payload, kind).unwrap();
                parts(&mut payload, &[Part::Text("Public".into())]).unwrap();
                payload.push(0);
                number(&mut payload, 0).unwrap();
            }
            encode_envelope(
                PackKind::PresetPack,
                StripMode::Bindings,
                fingerprint(&payload),
                &payload,
            )
            .unwrap()
        };
        for bytes in [build("Imaginary", 1), build("Preset", 2)] {
            assert!(matches!(
                read_preset_pack(&bytes),
                Err(PackError::InvalidPayload(_))
            ));
        }
    }

    #[test]
    fn authenticated_payload_rejects_duplicate_fields_and_missing_binding() {
        let build = |duplicate: bool| {
            let mut payload = Vec::new();
            number(&mut payload, 1).unwrap();
            string(&mut payload, "Preset").unwrap();
            parts(&mut payload, &[Part::Text("Public".into())]).unwrap();
            payload.push(0);
            number(&mut payload, if duplicate { 2 } else { 1 }).unwrap();
            for _ in 0..if duplicate { 2 } else { 1 } {
                parts(&mut payload, &[Part::Text("Bindings".into())]).unwrap();
                parts(&mut payload, &[Part::Private(42)]).unwrap();
            }
            encode_envelope(
                PackKind::PresetPack,
                StripMode::Bindings,
                fingerprint(&payload),
                &payload,
            )
            .unwrap()
        };
        for bytes in [build(true), build(false)] {
            assert!(matches!(
                read_preset_pack(&bytes),
                Err(PackError::InvalidPayload(_))
            ));
        }
    }
}
