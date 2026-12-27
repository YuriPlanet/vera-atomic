// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The presentation manifest is intentionally not part of the map input.
use crate::ini::{self, IniError, diagnostic};
use engine_assets::archive_source::{is_link, validate_name};
use std::{collections::BTreeSet, fs, io, path::Path};

const FILE: &str = "assets.ini";
const MAX_BYTES: usize = 64 * 1024;
const MAX_MOUNTS: usize = 32;
const MAX_DEPTH: usize = 4;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Root {
    Pack,
    Install,
}

#[derive(Debug)]
pub(super) struct Mount {
    pub name: String,
    pub line: usize,
    pub root: Root,
    /// Root-relative MIX name, then one name per inner MIX.
    pub path: Vec<String>,
    pub required: bool,
}

pub(super) fn read(pack: &Path) -> Result<Vec<Mount>, io::Error> {
    let path = pack.join(FILE);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
        Ok(m) if !m.is_file() || is_link(&m) => {
            return Err(io::Error::other("assets.ini must be a regular file"));
        }
        Ok(_) => {}
    }
    Ok(parse(&ini::read(&path, MAX_BYTES)?)?)
}

fn parse(text: &str) -> Result<Vec<Mount>, IniError> {
    let mut names = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let mut list = Vec::new();
    for mut s in ini::sections(FILE, text, MAX_MOUNTS)? {
        let error = |line, why| diagnostic(FILE, &s.name, line, why);
        let name = s
            .name
            .strip_prefix("Mix:")
            .filter(|id| {
                (1..=64).contains(&id.len())
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            })
            .ok_or_else(|| error(s.line, "expected [Mix:identifier]"))?;
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(error(s.line, "duplicate MIX identifier"));
        }
        let root = match s.fields.remove("Root") {
            None => Root::Pack,
            Some((_, v)) if v == "Pack" => Root::Pack,
            Some((_, v)) if v == "Install" => Root::Install,
            Some((at, _)) => return Err(error(at, "Root must be Pack or Install")),
        };
        let required = match s.fields.remove("Required") {
            None => true,
            Some((_, v)) if v.eq_ignore_ascii_case("yes") => true,
            Some((_, v)) if v.eq_ignore_ascii_case("no") => false,
            Some((at, _)) => return Err(error(at, "Required must be yes or no")),
        };
        let (line, file) = s
            .fields
            .remove("File")
            .ok_or_else(|| error(s.line, "missing File"))?;
        if let Some((key, (at, _))) = s.fields.first_key_value() {
            return Err(diagnostic(
                FILE,
                &s.name,
                *at,
                format!("unknown field {key}"),
            ));
        }
        let path = mix_path(&file)
            .ok_or_else(|| error(line, "invalid relative MIX path or nesting depth"))?;
        if !paths.insert((root, file.to_ascii_lowercase())) {
            return Err(error(line, "duplicate MIX source"));
        }
        list.push(Mount {
            name: name.to_owned(),
            line,
            root,
            path,
            required,
        });
    }
    Ok(list)
}

// A slash after a .mix component enters that archive. MIX member names
// are flat, so subdirectories may occur only before the outer archive.
fn mix_path(file: &str) -> Option<Vec<String>> {
    if file.len() > 512 || file.contains([',', '*', '?', '<', '>', '"', '|']) {
        return None;
    }
    validate_name(file).ok()?;
    let mut path = Vec::new();
    let mut start = 0;
    for part in file.split('/') {
        if part.trim() != part || part.ends_with('.') || part.chars().any(char::is_control) {
            return None;
        }
        if part.to_ascii_lowercase().ends_with(".mix") {
            if part.len() == 4 || path.len() == MAX_DEPTH {
                return None;
            }
            path.push(if path.is_empty() {
                file[..start + part.len()].to_owned()
            } else {
                part.to_owned()
            });
        } else if !path.is_empty() {
            return None;
        }
        start += part.len() + 1;
    }
    (!path.is_empty()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sections_are_ordered_bounded_and_checked_before_open() {
        let items=parse("\u{feff}[Mix:Z]\r\nRoot=Install\nFile=mods/Foo.MIX/b.Mix\nRequired=no\n[Mix:a]\nFile=q.mix").unwrap();
        assert_eq!(items[0].path, ["mods/Foo.MIX", "b.Mix"]);
        assert_eq!(items[0].root, Root::Install);
        assert!(!items[0].required);
        assert_eq!(items[1].root, Root::Pack);
        assert!(items[1].required);
        for file in [
            "",
            "../x.mix",
            "a/./a.mix",
            "\\x.mix",
            "C:x.mix",
            "/x.mix",
            "a//b.mix",
            "a.mix/../b.mix",
            "a.mix/b",
            "foo.mix/b.ini",
            "foo.mix/dir/b.mix",
            "a.mix/b.mix/c.mix/d.mix/e.mix",
        ] {
            assert!(
                parse(&format!("[Mix:A]\nRequired=no\nFile={file}")).is_err(),
                "{file}"
            );
        }
        for extra in [
            "Root=Other",
            "Required=1",
            "Bogus=1",
            "[Mix:a]\nFile=b.mix",
            "[Mix:b]\nFile=A.MIX",
            "[Mix:bad/name]\nFile=y.mix",
            "[#include]\na=b.ini",
        ] {
            assert!(
                parse(&format!("[Mix:A]\nFile=a.mix\n{extra}")).is_err(),
                "{extra}"
            );
        }
        let many = (0..=MAX_MOUNTS)
            .map(|n| format!("[Mix:m{n}]\nFile={n}.mix\n"))
            .collect::<String>();
        assert!(parse(&many).is_err());
    }
}
