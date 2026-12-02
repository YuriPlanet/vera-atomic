// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation string lookup with an optional UTF-8 layer above a CSF table.
use crate::ini::{self, IniError, diagnostic};
use engine_assets::csf_file::CsfFile;
use std::{collections::BTreeMap, sync::Arc};

pub const MAX_STRING_INI_BYTES: usize = 1024 * 1024;
const MAX_ENTRIES: usize = 8_192;
pub(super) const MAX_UI_CHARACTERS: usize = 128;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StringTable {
    base: Option<Arc<CsfFile>>,
    overlay: Option<Arc<BTreeMap<String, String>>>,
}

pub(super) fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_UI_CHARACTERS
        && !key.chars().any(|ch| ch.is_control() || ch.is_whitespace())
}

impl StringTable {
    /// Construct a candidate without changing the current screen or its labels.
    pub fn compile(
        base: Option<Arc<CsfFile>>,
        overlay: Option<(&str, &str)>,
    ) -> Result<Self, IniError> {
        let Some((source, text)) = overlay else {
            return Ok(Self {
                base,
                overlay: None,
            });
        };
        if text.len() > MAX_STRING_INI_BYTES {
            return Err(diagnostic(
                source,
                "Strings",
                0,
                "string table exceeds size limit",
            ));
        }
        let mut declared = false;
        let mut entries = BTreeMap::new();
        for line in ini::lines(text) {
            if line.content.starts_with('[') {
                if declared || line.section() != Some("Strings") {
                    return Err(diagnostic(
                        source,
                        "Strings",
                        line.number,
                        "expected one [Strings] section",
                    ));
                }
                declared = true;
                continue;
            }
            let Some((key, value)) = line.pair().filter(|_| declared) else {
                return Err(diagnostic(
                    source,
                    "Strings",
                    line.number,
                    "expected key=value in [Strings]",
                ));
            };
            let key = key.trim();
            if !valid_key(key) {
                return Err(diagnostic(
                    source,
                    "Strings",
                    line.number,
                    "invalid string key",
                ));
            }
            if entries.len() >= MAX_ENTRIES {
                return Err(diagnostic(
                    source,
                    "Strings",
                    line.number,
                    "string table entry limit exceeded",
                ));
            }
            if entries
                .insert(key.to_ascii_uppercase(), value.trim().to_owned())
                .is_some()
            {
                return Err(diagnostic(
                    source,
                    "Strings",
                    line.number,
                    format!("duplicate string key {key}"),
                ));
            }
        }
        if !declared {
            return Err(diagnostic(
                source,
                "Strings",
                0,
                "missing [Strings] section",
            ));
        }
        Ok(Self {
            base,
            overlay: Some(Arc::new(entries)),
        })
    }

    /// Resolve text suitable for a single UI line, falling through empty,
    /// overlong or control-bearing entries to the next source.
    pub fn text<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        let usable = |value: &&str| {
            !value.is_empty()
                && value.chars().take(MAX_UI_CHARACTERS + 1).count() <= MAX_UI_CHARACTERS
                && !value.chars().any(char::is_control)
        };
        self.overlay
            .as_deref()
            .and_then(|entries| {
                entries.get(key).or_else(|| {
                    key.bytes()
                        .any(|byte| byte.is_ascii_lowercase())
                        .then(|| entries.get(&key.to_ascii_uppercase()))
                        .flatten()
                })
            })
            .map(String::as_str)
            .filter(usable)
            .or_else(|| self.base.as_ref()?.get(key).filter(usable))
            .unwrap_or(fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Arc<CsfFile> {
        let key = b"NAME:UNIT";
        let text = "Base";
        let mut bytes = b" FSC".to_vec();
        for field in [3_u32, 1, 1, 0, 0] {
            bytes.extend(field.to_le_bytes());
        }
        bytes.extend(b" LBL");
        bytes.extend(1u32.to_le_bytes());
        bytes.extend((key.len() as u32).to_le_bytes());
        bytes.extend(key);
        bytes.extend(b" RTS");
        bytes.extend((text.encode_utf16().count() as u32).to_le_bytes());
        bytes.extend(text.encode_utf16().flat_map(|unit| (!unit).to_le_bytes()));
        Arc::new(CsfFile::from_bytes(&bytes).unwrap())
    }

    #[test]
    fn utf8_overrides_csf_then_uses_safe_fallbacks() {
        let base = base();
        let overlay = "\u{feff}[Strings]\r\nname:unit=矿车 🚀\r\n";
        let table =
            StringTable::compile(Some(Arc::clone(&base)), Some(("strings.ini", overlay))).unwrap();
        assert_eq!(table.text("Name:Unit", "Fallback"), "矿车 🚀");
        assert_eq!(table.text("Missing", "Fallback"), "Fallback");

        for wrong in ["".to_owned(), "Control\0byte".to_owned(), "x".repeat(129)] {
            let overlay = format!("[Strings]\nName:Unit={wrong}\n");
            let table =
                StringTable::compile(Some(Arc::clone(&base)), Some(("strings.ini", &overlay)))
                    .unwrap();
            assert_eq!(table.text("NAME:UNIT", "Fallback"), "Base");
        }
    }

    #[test]
    fn folded_duplicates_report_the_later_origin() {
        let result = StringTable::compile(
            None,
            Some((
                "strings.ini",
                "[Strings]\nui:ready=First\n; note\nUI:Ready=Second",
            )),
        );
        let error = result.unwrap_err();
        assert_eq!(
            (error.source.as_str(), error.section.as_str(), error.line),
            ("strings.ini", "Strings", 4)
        );
    }
}
