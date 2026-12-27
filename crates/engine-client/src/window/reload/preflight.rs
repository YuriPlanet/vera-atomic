// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Startup and reload share the immutable source snapshot and the same decode pass.
use super::*;
use std::fmt::Write;

impl ConfigFiles {
    pub(in crate::window) fn load_visuals(
        &self,
        config: VisualConfig,
        source: &impl ArchiveSource,
        bounds: Option<engine_map::CellBounds>,
        theater: Option<&str>,
    ) -> Result<SceneVisuals, VisualError> {
        SceneVisuals::load(config, source, bounds)
            .map_err(|error| self.locate_asset_error(error, theater))
    }

    pub(in crate::window) fn locate_asset_error(
        &self,
        mut issue: VisualError,
        theater: Option<&str>,
    ) -> VisualError {
        let Some(file) = &self.visuals else {
            return issue;
        };
        if issue.line > 0 && issue.source == file.name {
            let (name, line) = self.visual_sources.location(&file.name, issue.line);
            issue.source = name.to_owned();
            issue.line = line;
        } else if issue.line == 0 && issue.section == "visual asset" {
            issue = self.describe_dependency(file, issue, theater);
        }
        if let Some(theater) = theater {
            let _ = write!(issue.message, " (theater {theater})");
        }
        issue
    }

    // Expanding on the error path avoids retaining a second, large asset catalog.
    fn describe_dependency(
        &self,
        file: &IniFile,
        issue: VisualError,
        theater: Option<&str>,
    ) -> VisualError {
        let Ok((_, entries)) = VisualConfig::expanded_entries(&file.name, &file.text, theater)
        else {
            return issue;
        };
        let Ok(authored) = ini::sections(&file.name, &file.text, usize::MAX) else {
            return issue;
        };
        let location = |line| self.visual_sources.location(&file.name, line);
        let mut first: Option<VisualError> = None;
        let mut uses = 0;
        for entry in &entries {
            let Some((key, (line, _))) = entry.fields.iter().find(|(key, (_, value))| {
                let dependency = matches!(
                    key.as_str(),
                    "Image"
                        | "Images"
                        | "SlopeImages"
                        | "Palette"
                        | "PaletteFallback"
                        | "VPL"
                        | "HVA"
                        | "ShadowImage"
                        | "AlphaImage"
                        | "ResourcePalette"
                );
                dependency
                    && value
                        .split([',', '|'])
                        .any(|v| v.trim().eq_ignore_ascii_case(&issue.source))
            }) else {
                continue;
            };
            uses += 1;
            // A common palette can have thousands of consumers. Bound the text, not the scan.
            if uses > 16 {
                continue;
            }
            let (source, at) = location(*line);
            let detail = first.get_or_insert_with(|| {
                ini::diagnostic(
                    source,
                    &entry.name,
                    at,
                    format!("{key}={}: {}", issue.source, issue.message),
                )
            });
            if uses > 1 {
                let _ = write!(detail.message, "\n  {source}:{at} [{}] {key}", entry.name);
            }
            if let Some(call) = authored.iter().find(|s| s.line == entry.line)
                && let Some((_, names)) = call
                    .fields
                    .get("@Preset")
                    .or_else(|| call.fields.get("Presets"))
                && !call.fields.contains_key(key)
            {
                for name in names.split(',').map(str::trim) {
                    let Some(declaration) = authored
                        .iter()
                        .find(|s| s.name.strip_prefix("VisualPreset:") == Some(name))
                    else {
                        continue;
                    };
                    if let Some((pos, _)) = declaration.fields.get(key) {
                        let (path, n) = location(*pos);
                        let _ = write!(
                            detail.message,
                            " via {path}:{n} [{}] {key}",
                            declaration.name
                        );
                    }
                }
            }
            if let Some(clip) = entry.name.strip_prefix("Animation:") {
                for binding in entries
                    .iter()
                    .filter(|s| s.name.starts_with("AnimationBinding:"))
                {
                    if let Some((row, list)) = binding.fields.get("AnimList")
                        && list.split(',').any(|item| item.trim() == clip)
                    {
                        let (path, n) = location(*row);
                        let _ = write!(detail.message, "\n  {path}:{n} [{}]", binding.name);
                        for field in ["Trigger", "Subject", "When.Status", "Warhead"] {
                            if let Some((_, value)) = binding.fields.get(field) {
                                let _ = write!(detail.message, " {field}={value}");
                            }
                        }
                    }
                }
            }
        }
        if let Some(mut diagnostic) = first {
            if uses > 16 {
                let _ = write!(diagnostic.message, "\n  {} more references", uses - 16);
            }
            diagnostic
        } else {
            issue
        }
    }
}
