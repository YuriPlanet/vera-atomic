// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! An input mode only selects the caster. Rules remain the owner of all
//! admission, payment, targets, cancellation and effects.
use super::{
    Sidebar, SidebarError,
    config::{Action, PanelContext},
};
use crate::ini::{Fields, diagnostic};
use engine_schema::{AbilityId, Rules};

/// Checked, allocation-free action name shared by canvas, keys and picking.
/// This local presentation identifier never appears on the simulation wire.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ToolName([u8; 32]);

impl ToolName {
    pub fn new(s: &str) -> Option<Self> {
        let mut name = [0; 32];
        if s.is_empty()
            || s.len() > name.len()
            || !s
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return None;
        }
        name[..s.len()].copy_from_slice(s.as_bytes());
        Some(Self(name))
    }
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0)
            .expect("checked ASCII")
            .trim_end_matches('\0')
    }
}

/// ClickSelf overrides the selected-object click while Deploy remains the
/// explicit deployment order and the default self-click. PickSelf is
/// explicitly armed and points at a caster, independent of selection.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TacticalAbility {
    Deploy,
    ClickSelf,
    PickSelf(ToolName),
}

impl TacticalAbility {
    pub fn pick(button: &str) -> Option<Self> {
        ToolName::new(button).map(Self::PickSelf)
    }

    pub(super) fn read(
        fields: &mut Fields,
        source: &str,
        section: &str,
        context: PanelContext,
        action: &Action,
        rules: &Rules,
    ) -> Result<Option<Self>, SidebarError> {
        let Some((line, value)) = fields.remove("TacticalAction") else {
            return Ok(None);
        };
        let error = |s| diagnostic(source, section, line, s);
        let (PanelContext::Entity, Action::RequestAbility(id)) = (context, action) else {
            return Err(error(
                "TacticalAction requires Entity context and RequestAbility",
            ));
        };
        Ok(Some(match value.as_str() {
            "Deploy" => Self::Deploy,
            "PickSelf" | "ClickSelf" => {
                if rules.abilities[id.0 as usize]
                    .cast_steps
                    .iter()
                    .any(|step| {
                        rules
                            .cast_steps
                            .get(step.0 as usize)
                            .is_none_or(|s| s.input.is_some())
                    })
                {
                    return Err(error(
                        "self targeting requires a skill without additional cast targets",
                    ));
                }
                if value == "ClickSelf" {
                    return Ok(Some(Self::ClickSelf));
                }
                section.strip_prefix("Button:").and_then(Self::pick)
                    .ok_or_else(||error("PickSelf needs a 1..32 character ASCII button name (letters, digits, _ or -)"))?
            }
            _ => return Err(error("invalid TacticalAction")),
        }))
    }
}

impl Sidebar {
    pub fn tool(&self, name: ToolName) -> Option<(AbilityId, &str)> {
        let index = self.config.tools.get(&name)?;
        let button = &self.config.buttons[*index];
        Some((button.ability()?, &button.label))
    }
}
