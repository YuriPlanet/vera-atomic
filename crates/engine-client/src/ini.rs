// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded INI reading and source diagnostics for application configuration.

mod audio;

use engine_schema::ini_text::{self, Line};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
    io::{self, Read},
    path::Path,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IniError {
    pub source: String,
    pub section: String,
    pub line: usize,
    pub message: String,
}

pub fn diagnostic(
    source: &str,
    section: &str,
    line: usize,
    message: impl Into<String>,
) -> IniError {
    IniError {
        source: source.into(),
        section: section.into(),
        line,
        message: message.into(),
    }
}

impl fmt::Display for IniError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{} [{}]: {}",
            self.source, self.line, self.section, self.message
        )
    }
}

impl Error for IniError {}

impl From<IniError> for io::Error {
    fn from(error: IniError) -> Self {
        Self::new(io::ErrorKind::InvalidData, error)
    }
}

pub fn read(path: &Path, max_bytes: usize) -> io::Result<String> {
    let source = path.to_string_lossy();
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| {
            file.take((max_bytes as u64).saturating_add(1))
                .read_to_end(&mut bytes)
        })
        .map_err(|error| io::Error::new(error.kind(), format!("{source}: {error}")))?;
    if bytes.len() > max_bytes {
        return Err(diagnostic(&source, "", 0, format!("INI exceeds {max_bytes} bytes")).into());
    }
    String::from_utf8(bytes).map_err(|error| diagnostic(&source, "", 0, error.to_string()).into())
}

/// Read an authored pack entry and its relative [#include] graph in declaration order.
/// Keep the single-file reader for settings, protocol files and user overrides.
pub fn read_bundle(path: &Path, max_bytes: usize) -> io::Result<String> {
    read_bundle_with_sources(path, max_bytes).map(|(text, _)| text)
}

/// Preserve file boundaries without duplicating the text of the included INIs.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct BundleSources(Vec<(usize, String)>);

impl BundleSources {
    pub fn location<'a>(&'a self, entry: &'a str, line: usize) -> (&'a str, usize) {
        let end = self.0.partition_point(|(start, _)| *start <= line);
        match self.0[..end].last() {
            Some((start, name)) => (name, line - start + 1),
            None => (entry, line),
        }
    }
}

pub fn read_bundle_with_sources(
    path: &Path,
    max_bytes: usize,
) -> io::Result<(String, BundleSources)> {
    let files = engine_schema::RuleSources::read(path).map_err(|errors| {
        let first = &errors[0];
        diagnostic(&first.source, &first.section, first.line, &first.message)
    })?;
    let mut text = String::new();
    let mut sources = BundleSources::default();
    let mut first = 1;
    for layer in files.layers() {
        if text.len() + layer.text.len() + usize::from(!text.is_empty()) > max_bytes {
            return Err(
                diagnostic(layer.name, "", 0, format!("INI exceeds {max_bytes} bytes")).into(),
            );
        }
        if !text.is_empty() {
            text.push('\n');
            first += 1;
        }
        sources.0.push((first, layer.name.to_owned()));
        first += layer.text.bytes().filter(|&c| c == b'\n').count();
        text.push_str(layer.text);
    }
    Ok((text, sources))
}

pub fn lines(text: &str) -> impl Iterator<Item = Line<'_>> {
    ini_text::lines(text.trim_start_matches('\u{feff}')).filter(|line| !line.content.is_empty())
}

pub type Fields = BTreeMap<String, (usize, String)>;

#[derive(Clone)]
pub struct Section {
    pub name: String,
    pub line: usize,
    pub fields: Fields,
}

/// Read strict sections in declaration order. Consumers resolve field semantics.
pub fn sections(source: &str, text: &str, max_sections: usize) -> Result<Vec<Section>, IniError> {
    let mut sections: Vec<Section> = Vec::new();
    let mut names = BTreeSet::new();
    for line in lines(text) {
        let at = line.number;
        if line.content.starts_with('[') {
            let name = line
                .section()
                .ok_or_else(|| diagnostic(source, "", at, "invalid section"))?
                .trim();
            if !names.insert(name) {
                return Err(diagnostic(source, name, at, "duplicate section"));
            }
            if sections.len() >= max_sections {
                return Err(diagnostic(source, name, at, "section limit exceeded"));
            }
            sections.push(Section {
                name: name.into(),
                line: at,
                fields: Fields::new(),
            });
        } else {
            let section = sections
                .last_mut()
                .ok_or_else(|| diagnostic(source, "", at, "field outside section"))?;
            let (key, value) = line
                .pair()
                .ok_or_else(|| diagnostic(source, &section.name, at, "expected key=value"))?;
            let key = key.trim();
            if key.is_empty()
                || section
                    .fields
                    .insert(key.into(), (at, value.trim().into()))
                    .is_some()
            {
                return Err(diagnostic(
                    source,
                    &section.name,
                    at,
                    format!("empty or duplicate field {key}"),
                ));
            }
        }
    }
    Ok(sections)
}

pub fn required(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    key: &str,
) -> Result<String, IniError> {
    let (at, value) = fields
        .remove(key)
        .ok_or_else(|| diagnostic(source, section, line, format!("missing {key}")))?;
    if value.is_empty() {
        return Err(diagnostic(source, section, at, format!("empty {key}")));
    }
    Ok(value)
}

pub(crate) fn number<T: std::str::FromStr>(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
    default: T,
) -> Result<T, IniError> {
    match fields.remove(key) {
        None => Ok(default),
        Some((line, value)) => value
            .parse()
            .map_err(|_| diagnostic(source, section, line, format!("invalid {key}"))),
    }
}

impl crate::presentation::RemovalFilter {
    pub(crate) fn parse(
        fields: &mut Fields,
        source: &str,
        section: &str,
        symbols: &engine_schema::Symbols,
    ) -> Result<Self, IniError> {
        let Some((line, names)) = fields.remove("IgnoreDestroyedBy") else {
            return Ok(Self::default());
        };
        let mut ids = Vec::new();
        for name in names.split(',').map(str::trim) {
            let id = symbols.ability(name).ok_or_else(|| {
                diagnostic(
                    source,
                    section,
                    line,
                    format!("unknown ability in IgnoreDestroyedBy: {name}"),
                )
            })?;
            ids.push(id.0);
        }
        Self::from_ids(ids).ok_or_else(|| {
            diagnostic(
                source,
                section,
                line,
                "duplicate ability in IgnoreDestroyedBy",
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_order_and_source_lines_survive_bom_comments_and_crlf() {
        let text = "\u{feff}[Z]\r\n; comment\r\nKey=1 ; comment\r\n\r\n[A]\r\n";
        let parsed = sections("config.ini", text, 2).unwrap();
        assert_eq!(parsed[0].name, "Z");
        let (line, value) = &parsed[0].fields["Key"];
        assert_eq!((*line, value.as_str()), (3, "1"));
        assert_eq!((parsed[1].name.as_str(), parsed[1].line), ("A", 5));

        let duplicate = format!("{text}Key=2\r\nKey=3\r\n");
        let Err(error) = sections("config.ini", &duplicate, 2) else {
            panic!("duplicate field accepted");
        };
        assert_eq!(
            error.to_string(),
            "config.ini:7 [A]: empty or duplicate field Key"
        );
    }
}
