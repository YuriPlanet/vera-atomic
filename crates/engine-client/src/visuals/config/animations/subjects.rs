// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile event subjects once, including a bounded bit position per observed tag.
use super::*;

impl Trigger {
    pub(super) fn subject_kind(self) -> RuleKind {
        match self {
            Self::WeaponFired => RuleKind::Ability,
            Self::TagEntered => RuleKind::Tag,
            _ => RuleKind::Entity,
        }
    }
}

impl Animations {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn bind_subjects<'a>(
        &mut self,
        source: &str,
        section: &ini::Section,
        symbols: &Symbols,
        trigger: Trigger,
        first: Option<u32>,
        others: impl Iterator<Item = &'a str>,
        warhead: Option<u32>,
    ) -> Result<(), IniError> {
        let fail = |message| error(source, &section.name, section.line, message);
        let index = self.bindings.len();
        let mut bind = |id| {
            let ids = self.by_key.entry((trigger, id)).or_default();
            if ids.last() == Some(&index) {
                return Err(fail("repeated animation subject"));
            }
            if trigger == Trigger::TagEntered && ids.is_empty() {
                if self.watched_tags.len() >= 64 {
                    return Err(fail("at most 64 animation tags"));
                }
                self.watched_tags.push(id);
            }
            ids.push(index);
            Ok(())
        };
        if let Some(id) = first {
            bind(id)?;
        } else {
            let id = warhead.ok_or_else(|| fail("Subject=* requires Warhead"))?;
            self.by_damage_warhead.entry(id).or_default().push(index);
        }
        for name in others {
            if !matches!(
                trigger,
                Trigger::Attached | Trigger::ProjectileArrived | Trigger::TagEntered
            ) {
                return Err(fail(
                    "subject list requires Attached, ProjectileArrived or TagEntered",
                ));
            }
            let id = match trigger {
                Trigger::TagEntered => symbols.tag(name.trim()).map(|v| v.0),
                _ => symbols.template(name.trim()).map(|v| v.0),
            }
            .ok_or_else(|| fail("unknown animation subject"))?;
            bind(id)?;
        }
        Ok(())
    }
}
