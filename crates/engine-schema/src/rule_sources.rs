// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit rule-file includes. Every file remains a separate compiler layer.
use crate::{Diagnostic, IniLayer, ini_text};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 64;
const MAX_REFERENCES: usize = 256;
const MAX_FILE_BYTES: usize = 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 4 * MAX_FILE_BYTES;

#[derive(Debug, PartialEq, Eq)]
struct Layer {
    name: String,
    text: String,
}

/// Sources are read once and ordered by their last depth-first occurrence.
#[derive(Debug, PartialEq, Eq)]
pub struct RuleSources(Vec<Layer>);

impl RuleSources {
    pub fn read(entry: &Path) -> Result<Self, Vec<Diagnostic>> {
        let name = entry.to_string_lossy().into_owned();
        let canonical = fs::canonicalize(entry)
            .map_err(|err| vec![diagnostic(&name, 1, "", err.to_string())])?;
        let root = canonical.parent().unwrap_or(&canonical).to_path_buf();
        let mut nodes = vec![Node::new(canonical.clone(), name)];
        let mut by_path = BTreeMap::from([(canonical, 0)]);
        let mut budget = MAX_TOTAL_BYTES;
        let mut references = 0;
        let mut errors = Vec::new();
        let mut index = 0;
        while index < nodes.len() {
            let node = &mut nodes[index];
            let path = node.path.clone();
            let name = node.layer.name.clone();
            match read_text(&path, budget) {
                Ok(text) => {
                    budget -= text.len();
                    let includes = extract(&name, &text, &mut node.layer.text, &mut errors);
                    for (line, relative) in includes {
                        references += 1;
                        if references > MAX_REFERENCES {
                            errors.push(diagnostic(
                                &name,
                                line,
                                "#include",
                                format!("at most {MAX_REFERENCES} include entries are allowed"),
                            ));
                            return Err(errors);
                        }
                        let target = match resolve(&root, &path, relative) {
                            Ok(target) => target,
                            Err(message) => {
                                errors.push(diagnostic(&name, line, "#include", message));
                                continue;
                            }
                        };
                        let to = if let Some(&existing) = by_path.get(&target) {
                            existing
                        } else {
                            if nodes.len() == MAX_FILES {
                                errors.push(diagnostic(
                                    &name,
                                    line,
                                    "#include",
                                    format!("at most {MAX_FILES} rule files are allowed"),
                                ));
                                return Err(errors);
                            }
                            let to = nodes.len();
                            let label = target
                                .strip_prefix(&root)
                                .expect("checked include root")
                                .to_string_lossy()
                                .replace('\\', "/");
                            nodes.push(Node::new(target.clone(), label));
                            by_path.insert(target, to);
                            to
                        };
                        nodes[index].edges.push(Edge { to, line });
                    }
                }
                Err(err) => errors.push(diagnostic(&name, 1, "", err.to_string())),
            }
            index += 1;
        }
        find_cycles(&nodes, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut order = Vec::with_capacity(nodes.len());
        let mut visited = 0;
        include_order(&nodes, 0, &mut visited, &mut order);
        order.reverse();
        Ok(Self(
            order
                .into_iter()
                .map(|node| {
                    let layer = &mut nodes[node].layer;
                    Layer {
                        name: std::mem::take(&mut layer.name),
                        text: std::mem::take(&mut layer.text),
                    }
                })
                .collect(),
        ))
    }

    pub fn inline(name: String, text: String) -> Self {
        Self(vec![Layer { name, text }])
    }

    pub fn layers(&self) -> impl Iterator<Item = IniLayer<'_>> {
        self.0.iter().map(|layer| IniLayer {
            name: &layer.name,
            text: &layer.text,
        })
    }
}

#[derive(Clone, Copy)]
struct Edge {
    to: usize,
    line: usize,
}

struct Node {
    path: PathBuf,
    layer: Layer,
    edges: Vec<Edge>,
}

impl Node {
    fn new(path: PathBuf, name: String) -> Self {
        Self {
            path,
            layer: Layer {
                name,
                text: String::new(),
            },
            edges: Vec::new(),
        }
    }
}

fn read_text(path: &Path, remaining: usize) -> io::Result<String> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("expected a regular rule file"));
    }
    let file = File::open(path)?;
    let limit = remaining.min(MAX_FILE_BYTES);
    let mut text = String::new();
    file.take((limit + 1) as u64).read_to_string(&mut text)?;
    if text.len() > limit {
        return Err(io::Error::other(
            "rule file or include package exceeds the byte limit",
        ));
    }
    Ok(text)
}

fn extract<'a>(
    name: &str,
    text: &'a str,
    body: &mut String,
    errors: &mut Vec<Diagnostic>,
) -> Vec<(usize, &'a str)> {
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    let mut inside = false;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    body.reserve(text.len());
    for line in ini_text::lines(text) {
        if line.content.starts_with('[') {
            inside = line.section() == Some("#include");
            if !inside {
                body.push_str(line.raw);
            }
        } else if !inside {
            body.push_str(line.raw);
        } else if !line.content.is_empty() {
            match line.pair().map(|(key, path)| (key.trim(), path.trim())) {
                Some((key, path)) if !key.is_empty() && !path.is_empty() && seen.insert(key) => {
                    entries.push((line.number, path));
                }
                _ => errors.push(diagnostic(
                    name,
                    line.number,
                    "#include",
                    "expected a unique label and relative file (label=path)",
                )),
            }
        }
        body.push('\n');
    }
    entries
}

fn resolve(root: &Path, source: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative
        .chars()
        .any(|c| c.is_control() || c == '\\' || c == ':')
        || relative.split('/').any(|part| {
            part.is_empty() || part == "." || part == ".." || part.ends_with(['.', ' '])
        })
    {
        return Err(format!("invalid relative include path: {relative}"));
    }
    let base = source.parent().expect("regular rule file");
    let target = fs::canonicalize(base.join(relative))
        .map_err(|err| format!("cannot include {relative}: {err}"))?;
    if !target.starts_with(root) {
        return Err(format!("include escapes the rule directory: {relative}"));
    }
    Ok(target)
}

fn find_cycles(nodes: &[Node], errors: &mut Vec<Diagnostic>) {
    let mut reachable = [0u64; MAX_FILES];
    for (node, source) in nodes.iter().enumerate() {
        for edge in &source.edges {
            reachable[node] |= 1 << edge.to;
        }
    }
    for intermediate in 0..nodes.len() {
        let transitive = reachable[intermediate];
        for row in &mut reachable[..nodes.len()] {
            if *row & (1 << intermediate) != 0 {
                *row |= transitive;
            }
        }
    }
    let mut reported = 0;
    for first in 0..nodes.len() {
        let first_bit = 1 << first;
        if reported & first_bit != 0 || reachable[first] & first_bit == 0 {
            continue;
        }
        let mut component = 0;
        for (node, row) in reachable[..nodes.len()].iter().enumerate() {
            if row & first_bit != 0 && reachable[first] & (1 << node) != 0 {
                component |= 1 << node;
            }
        }
        reported |= component;
        let mut internal = nodes
            .iter()
            .enumerate()
            .filter(|(index, _)| component & (1 << index) != 0)
            .flat_map(|(_, node)| {
                node.edges
                    .iter()
                    .filter(move |edge| component & (1 << edge.to) != 0)
                    .map(move |edge| (&node.layer.name, edge))
            });
        if let Some((name, first_edge)) = internal.next() {
            let references = std::iter::once((name, first_edge))
                .chain(internal)
                .map(|(from, edge)| {
                    format!("{from}:{} -> {}", edge.line, nodes[edge.to].layer.name)
                })
                .collect::<Vec<_>>()
                .join(", ");
            errors.push(diagnostic(
                name,
                first_edge.line,
                "#include",
                format!("include cycle: {references}"),
            ));
        }
    }
}

fn include_order(nodes: &[Node], index: usize, visited: &mut u64, order: &mut Vec<usize>) {
    let flag = 1 << index;
    if *visited & flag != 0 {
        return;
    }
    *visited |= flag;
    // Traverse the reverse of the expanded depth-first walk. Visiting each node
    // once keeps its last forward occurrence without expanding shared subgraphs.
    for edge in nodes[index].edges.iter().rev() {
        include_order(nodes, edge.to, visited, order);
    }
    order.push(index);
}

fn diagnostic(source: &str, line: usize, section: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        source: source.into(),
        line,
        section: section.into(),
        message: message.into(),
    }
}
