// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ordered native source graph and source-located, case-insensitive YR differences.
use crate::Result;
use engine_schema::{RuleSources, ini_text};
use serde_json::{Value, json};
use std::{fmt::Write, fs, path::Path};

#[derive(Clone, Default)]
pub struct Section {
    pub name: String,
    pub fields: Vec<(String, String)>,
    file: String,
}
impl Section {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
    pub fn require(&self, key: &str) -> Result<&str> {
        self.get(key)
            .ok_or_else(|| format!("missing [{}] {key}", self.name).into())
    }
    pub fn set(&mut self, key: &str, value: impl ToString) {
        if let Some((_, v)) = self.fields.iter_mut().find(|(k, _)| k == key) {
            *v = value.to_string()
        } else {
            self.fields.push((key.into(), value.to_string()))
        }
    }
    pub fn list(&mut self, key: &str, id: &str, include: bool) {
        let mut values: Vec<_> = self
            .get(key)
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if values.contains(&id) == include {
            return;
        }
        if include {
            values.push(id)
        } else {
            values.retain(|s| *s != id)
        }
        let joined = values.join(",");
        if joined.is_empty() {
            self.fields.retain(|(k, _)| k != key)
        } else {
            self.set(key, joined)
        }
    }
}

#[derive(Clone, Default)]
pub struct Doc {
    pub sections: Vec<Section>,
    pub files: Vec<String>,
}
fn read(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8(bytes)
        .map_err(|e| format!("{}: expected UTF-8 or UTF-8 BOM ({e})", path.display()))?;
    if text.contains(['\0', '\u{fffd}']) {
        return Err(format!("{}: invalid text", path.display()).into());
    }
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

impl Doc {
    pub fn load(root: &Path, entry: &str) -> Result<Self> {
        let mut doc = Self::default();
        let graph = RuleSources::read(&root.join(entry)).map_err(|e| format!("{e:?}"))?;
        doc.files = graph.layers().map(|l| l.name.to_string()).collect();
        *doc.files.first_mut().ok_or("empty graph")? = entry.into();
        for file in &doc.files {
            if !Path::new(file)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                return Err(format!("unsafe pack path {file}").into());
            }
            let text = read(&root.join(file))?;
            doc.sections.extend(parse(file, &text)?);
        }
        Ok(doc)
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        for file in &self.files {
            let mut out = String::new();
            for s in self.sections.iter().filter(|s| s.file == *file) {
                if !s.name.is_empty() {
                    writeln!(out, "[{}]", s.name)?
                }
                for (k, v) in &s.fields {
                    if k.is_empty() {
                        writeln!(out, "{v}")?
                    } else {
                        writeln!(out, "{k}={v}")?
                    }
                }
            }
            let path = root.join(file);
            fs::create_dir_all(path.parent().ok_or("invalid source path")?)?;
            fs::write(path, out)?;
        }
        Ok(())
    }
    pub fn find(&self, name: &str) -> Option<&Section> {
        self.sections
            .iter()
            .rev()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }
    pub fn section(&self, name: &str) -> Result<&Section> {
        self.find(name)
            .ok_or_else(|| format!("missing [{name}]").into())
    }
    pub fn edit(&mut self, name: &str) -> Result<&mut Section> {
        self.sections
            .iter_mut()
            .rev()
            .find(|s| s.name == name)
            .ok_or_else(|| format!("missing [{name}]").into())
    }
    pub fn insert(&mut self, name: &str, mut s: Section) -> Result<&mut Section> {
        if self.find(name).is_some() {
            return Err(format!("name conflict [{name}]").into());
        }
        s.name = name.into();
        s.file = self.files.first().ok_or("missing entry file")?.clone();
        s.fields.retain(|(k, _)| !k.is_empty());
        self.sections.push(s);
        Ok(self.sections.last_mut().unwrap())
    }
    pub fn ensure(&mut self, name: &str) -> Result<&mut Section> {
        if self.sections.iter().any(|s| s.name == name) {
            self.edit(name)
        } else {
            self.insert(name, Section::default())
        }
    }
    pub fn patch(&mut self, root: &Path, report: &mut Report) -> Result<()> {
        let file = format!("atomic/{}", self.files.first().unwrap());
        let path = root.join(&file);
        if !path.try_exists()? {
            return Ok(());
        }
        let text = read(&path)?;
        let mut seen = std::collections::BTreeSet::new();
        let mut section = String::new();
        for line in ini_text::lines(&text) {
            if line.content.is_empty() {
                continue;
            }
            if let Some(name) = line.section() {
                if name.is_empty()
                    || name.eq_ignore_ascii_case("#include")
                    || !seen.insert((name.to_string(), ""))
                {
                    return Err(format!(
                        "{file}:{} invalid or duplicate section [{name}]",
                        line.number
                    )
                    .into());
                }
                section = name.into();
                self.ensure(name)?;
            } else {
                let (k, v) = pair(&file, &section, &line)?;
                if !seen.insert((section.clone(), k)) {
                    return Err(format!("{file}:{} duplicate {k}", line.number).into());
                }
                let s = self.edit(&section)?;
                let field = Field::new(&file, &section, line.number, k, v);
                report.record(
                    &field,
                    if s.get(k).is_some() {
                        "override"
                    } else {
                        "mapped"
                    },
                    format!("[{section}] {k}"),
                );
                s.set(k, v);
            }
        }
        Ok(())
    }
}

fn pair<'a>(file: &str, section: &str, line: &ini_text::Line<'a>) -> Result<(&'a str, &'a str)> {
    line.pair()
        .map(|(k, v)| (k.trim(), v.trim()))
        .filter(|(k, _)| !section.is_empty() && !k.is_empty())
        .ok_or_else(|| format!("{file}:{} expected [section] or key=value", line.number).into())
}
pub fn parse(file: &str, text: &str) -> Result<Vec<Section>> {
    let mut sections = vec![Section {
        file: file.into(),
        ..Default::default()
    }];
    for line in ini_text::lines(text) {
        if let Some(name) = line.section() {
            sections.push(Section {
                name: name.into(),
                file: file.into(),
                fields: Vec::new(),
            })
        } else {
            let s = sections.last_mut().unwrap();
            let (k, v) = if line.content.is_empty() {
                ("", line.raw)
            } else {
                pair(file, &s.name, &line)?
            };
            s.fields.push((k.into(), v.into()));
        }
    }
    Ok(sections)
}

pub struct Field {
    pub file: String,
    pub section: String,
    pub key: String,
    pub value: String,
    pub line: usize,
}
impl Field {
    fn new(file: &str, section: &str, line: usize, key: &str, value: &str) -> Self {
        Self {
            file: file.into(),
            section: section.into(),
            line,
            key: key.into(),
            value: value.into(),
        }
    }
    pub fn at(&self) -> String {
        format!(
            "{}:{} [{}] {}={}",
            self.file, self.line, self.section, self.key, self.value
        )
    }
}
pub fn differences(root: &Path, file: &str, report: &mut Report) -> Result<Vec<Field>> {
    scoped_differences(root, file, report, |_| true)
}

pub fn scoped_differences(
    root: &Path,
    file: &str,
    report: &mut Report,
    accept: impl Fn(&str) -> bool,
) -> Result<Vec<Field>> {
    let path = root.join(file);
    if !path.try_exists()? {
        return Ok(vec![]);
    }
    let text = read(&path)?;
    let mut section = "";
    let mut fields: Vec<Field> = Vec::new();
    let mut seen = std::collections::BTreeMap::new();
    for line in ini_text::lines(&text) {
        if line.content.is_empty() || line.content.starts_with("//") {
            continue;
        }
        if let Some(name) = line.section() {
            section = name.trim();
            continue;
        }
        if !accept(section) {
            continue;
        }
        let (key, value) = pair(file, section, &line)?;
        let f = Field::new(file, section, line.number, key, value);
        let id = (section.to_ascii_uppercase(), key.to_ascii_uppercase());
        if key != "+"
            && let Some(i) = seen.insert(id, fields.len())
        {
            report.record(
                &fields[i],
                "overridden",
                format!("{}:{}", file, line.number),
            );
        }
        fields.push(f)
    }
    Ok(fields
        .into_iter()
        .enumerate()
        .filter_map(|(i, f)| {
            (f.key == "+"
                || seen[&(f.section.to_ascii_uppercase(), f.key.to_ascii_uppercase())] == i)
                .then_some(f)
        })
        .collect())
}

#[derive(Default)]
pub struct Report {
    rows: Vec<Value>,
    pub warnings: usize,
    md: String,
}
impl Report {
    pub fn record(&mut self, f: &Field, status: &str, target: impl AsRef<str>) {
        let target = target.as_ref();
        if status == "warning" || status == "approximate" {
            self.warnings += 1;
            eprintln!("{status}: {} -> {target}", f.at());
        }
        self.rows.push(json!({"file":f.file,"section":f.section,"key":f.key,"value":f.value,"line":f.line,"status":status,"target":target}));
        let clean = |v: &str| {
            v.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('|', "&#124;")
                .replace('`', "&#96;")
        };
        writeln!(
            self.md,
            "| `{}` | {status} | `{}` |",
            clean(&f.at()),
            clean(target)
        )
        .unwrap();
    }
    pub fn warn(&mut self, f: &Field, why: &str) {
        self.record(f, "warning", why)
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        fs::write(
            root.join("report.json"),
            serde_json::to_vec_pretty(&json!({"warnings":self.warnings,"entries":self.rows}))?,
        )?;
        fs::write(
            root.join("report.md"),
            format!(
                "# vera-yr\n\n{} warnings\n\n| Source | Result | Target |\n|---|---|---|\n{}",
                self.warnings, self.md
            ),
        )?;
        Ok(())
    }
}
