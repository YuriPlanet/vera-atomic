// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile event subjects once, including a bounded bit position per observed tag.
use super::*;

impl Trigger {
    pub(crate) fn subject_kind(self) -> RuleKind {
        match self {
            Self::WeaponFired => RuleKind::Ability,
            Self::TagEntered | Self::Notice => RuleKind::Tag,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    Source,
    Aim,
    Port(u32),
}

impl Origin {
    pub(super) fn read(
        source: &str,
        section: &mut ini::Section,
        symbols: &Symbols,
        trigger: Trigger,
        follow: bool,
        by_facing: bool,
    ) -> Result<Self, IniError> {
        let Some((line, value)) = section.fields.remove("Origin") else {
            return Ok(Self::Source);
        };
        if trigger == Trigger::Notice {
            let id = value
                .strip_prefix("Port(")
                .and_then(|rest| rest.strip_suffix(')'))
                .and_then(|name| symbols.ability(name.trim()))
                .ok_or_else(|| {
                    error(
                        source,
                        &section.name,
                        line,
                        "Notice origin requires Port(known ability)",
                    )
                })?;
            return Ok(Self::Port(id.0));
        }
        if value == "Aim" && trigger == Trigger::WeaponFired && !follow && !by_facing {
            return Ok(Self::Aim);
        }
        Err(error(
            source,
            &section.name,
            line,
            "Origin=Aim requires WeaponFired without Follow or Selection=Facing",
        ))
    }
}

impl Binding {
    #[cfg(any(test, feature = "window"))]
    pub(crate) fn at_aim(&self) -> bool {
        self.origin == Origin::Aim
    }

    pub(crate) fn notice_port(&self) -> Option<u32> {
        match self.origin {
            Origin::Port(id) => Some(id),
            _ => None,
        }
    }
}

impl Animations {
    // An event can be shared between templates. Only the templates with the
    // requested port participate, and at least one must actually declare it.
    pub(crate) fn validate_notice_ports(
        &self,
        defs: &[Option<VisualDef>],
        symbols: &Symbols,
    ) -> Result<(), IniError> {
        let mut unused: std::collections::BTreeSet<_> = self
            .bindings
            .iter()
            .filter_map(Binding::notice_port)
            .collect();
        if unused.is_empty() {
            return Ok(());
        }
        for def in defs.iter().flatten() {
            for port in def.fire_flh.keys() {
                unused.remove(port);
            }
        }
        if let Some(missing) = symbols
            .iter()
            .find(|s| s.kind == RuleKind::Ability && unused.contains(&s.id))
        {
            return Err(error(
                &missing.location.source,
                &missing.location.section,
                missing.location.line,
                format!(
                    "Notice Origin=Port({}) requires FireFLH.{} on a Visual",
                    missing.name, missing.name
                ),
            ));
        }
        Ok(())
    }
}
