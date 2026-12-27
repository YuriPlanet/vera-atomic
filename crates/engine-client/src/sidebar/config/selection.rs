// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Input grouping only. Eligibility and commands still come from the bound
//! buttons; these keys never grant an ability or inspect another player's crew.

use super::*;
use engine_schema::{ConditionId, TemplateId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectionPreferences {
    pub ignore_box_priority: bool,
    pub ignore_modes: bool,
    pub show_flash: bool,
    pub health_numbers: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionPredicate {
    Temporary,
    Permanent,
    Condition(ConditionId),
}

#[derive(Clone, Debug)]
pub struct ScreenSelector {
    pub predicate: SelectionPredicate,
    pub messages: Option<[String; 2]>,
}

pub(crate) const MAX_SELECTORS: usize = 16;

#[derive(Clone, Debug, Default)]
pub struct SelectionRules {
    selectors: BTreeMap<ToolName, ScreenSelector>,
    /// Rank admitted producers only. The same condition labels the owned selection.
    pub(crate) preferred_producer: Option<(ConditionId, String)>,
    // Groups use their first template as representative. Never compare names
    // or read a render layer to infer whether the weapon mode has changed.
    groups: BTreeMap<TemplateId, TemplateId>,
    modes: BTreeMap<TemplateId, Vec<ConditionId>>,
    box_low: BTreeSet<TemplateId>,
    deploy_low: BTreeSet<TemplateId>,
    paired: BTreeMap<TemplateId, bool>,
}

impl SelectionRules {
    pub fn selector(&self, name: ToolName) -> Option<&ScreenSelector> {
        self.selectors.get(&name)
    }
    pub fn group(&self, id: TemplateId) -> TemplateId {
        self.groups.get(&id).copied().unwrap_or(id)
    }
    pub fn modes(&self, id: TemplateId) -> &[ConditionId] {
        self.modes.get(&id).map_or(&[], Vec::as_slice)
    }
    pub fn low_box(&self, id: TemplateId) -> bool {
        self.box_low.contains(&id)
    }
    pub fn low_deploy(&self, id: TemplateId) -> bool {
        self.deploy_low.contains(&id)
    }
    pub fn deployed(&self, id: TemplateId) -> Option<bool> {
        self.paired.get(&id).copied()
    }

    pub(super) fn read(
        section_fields: Option<(usize, Fields)>,
        source: &str,
        symbols: &Symbols,
        rules: &Rules,
        buttons: &[Button],
        strings: &StringTable,
    ) -> Result<Self, SidebarError> {
        let mut out = Self::default();
        let section = "Selection";
        let Some((_, fields)) = section_fields else {
            return Ok(out);
        };
        let mut names = BTreeSet::new();
        let mut bound = BTreeSet::new();
        for button in buttons {
            if button.tactical_action == Some(TacticalAbility::Deploy)
                && let Some(ability) = button.ability()
            {
                bound.insert(ability);
            }
        }
        for (key, (line, value)) in fields {
            let error = |why: &str| err(source, section, line, format!("{key}: {why}"));
            let template = |name: &str| {
                symbols
                    .template(name)
                    .ok_or_else(|| error(&format!("unknown template {name}")))
            };
            let list: Vec<_> = value.split(',').map(str::trim).collect();
            if list.len() > MAX_ITEMS || list.contains(&"") {
                return Err(error("expected 1..256 non-empty names"));
            }
            if key == "PreferredProducer" {
                let [condition, label_key, fallback] = list.as_slice() else {
                    return Err(error("expected condition, label key and fallback"));
                };
                if !valid_key(label_key) || fallback.chars().count() > 64 {
                    return Err(error("invalid preferred producer label"));
                }
                let id = ConditionId(resolve(
                    symbols,
                    RuleKind::Condition,
                    condition,
                    source,
                    section,
                    line,
                )?);
                out.preferred_producer = Some((id, strings.text(label_key, fallback).to_owned()));
                continue;
            }
            if let Some(name) = key.strip_prefix("Select.") {
                let name = ToolName::new(name).ok_or_else(|| error("invalid selector name"))?;
                if out.selectors.len() >= MAX_SELECTORS {
                    return Err(error("too many screen selectors"));
                }
                let predicate = match list[0] {
                    "Binding.Temporary" => SelectionPredicate::Temporary,
                    "Binding.Permanent" => SelectionPredicate::Permanent,
                    field => {
                        let condition = field.strip_prefix("Condition.").ok_or_else(|| {
                            error(
                                "expected Binding.Temporary, Binding.Permanent or Condition.<name>",
                            )
                        })?;
                        SelectionPredicate::Condition(ConditionId(resolve(
                            symbols,
                            RuleKind::Condition,
                            condition,
                            source,
                            section,
                            line,
                        )?))
                    }
                };
                let messages = match &list[1..] {
                    [] => None,
                    [hit, miss] if valid_key(hit) && valid_key(miss) => Some([
                        strings.text(hit, "Units selected").to_owned(),
                        strings.text(miss, "Nothing selected").to_owned(),
                    ]),
                    _ => return Err(error("expected success and empty message keys together")),
                };
                out.selectors.insert(
                    name,
                    ScreenSelector {
                        predicate,
                        messages,
                    },
                );
                continue;
            }
            if let Some(name) = key.strip_prefix("Modes.") {
                let mut modes = Vec::new();
                for condition in list {
                    let id = ConditionId(resolve(
                        symbols,
                        RuleKind::Condition,
                        condition,
                        source,
                        section,
                        line,
                    )?);
                    if modes.contains(&id) {
                        return Err(error("duplicate mode condition"));
                    }
                    modes.push(id);
                }
                out.modes.insert(template(name)?, modes);
                continue;
            }
            let pair = key.strip_prefix("Stances.");
            let group = pair.or_else(|| key.strip_prefix("GroupAs."));
            if let Some(name) = group {
                if name.is_empty()
                    || !names.insert(name.to_owned())
                    || list.len() < 2
                    || (pair.is_some() && list.len() != 2)
                {
                    return Err(error(
                        "expected a unique group with at least two members or a mobile/deployed pair",
                    ));
                }
            } else if !matches!(key.as_str(), "LowBoxPriority" | "LowDeployPriority") {
                return Err(error("unknown selection rule"));
            }
            let first = template(list[0])?;
            for (i, name) in list.iter().enumerate() {
                let id = template(name)?;
                if (key == "LowDeployPriority" || pair.is_some())
                    && !rules.templates()[id.0 as usize]
                        .abilities
                        .iter()
                        .any(|a| bound.contains(a))
                {
                    return Err(error(&format!("{name} requires a mounted Deploy action")));
                }
                let unique = if group.is_some() {
                    if pair.is_some() {
                        out.paired.insert(id, i != 0);
                    }
                    out.groups.insert(id, first).is_none()
                } else if key == "LowBoxPriority" {
                    out.box_low.insert(id)
                } else {
                    out.deploy_low.insert(id)
                };
                if !unique {
                    return Err(error(&format!("duplicate member {name}")));
                }
            }
        }
        Ok(out)
    }
}
