// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolved, presentation-only badge and cargo bindings.
use super::{OverlayArt, effects::bounded};
use crate::ini::{self, IniError, Section, diagnostic};
use engine_schema::{CounterId, Rules, Symbols, TagId};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Badge {
    pub tag: TagId,
    pub art: OverlayArt,
    pub frame: u16,
    pub offset: [i16; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pips {
    pub art: OverlayArt,
    pub offset: [i16; 2],
    pub step: [i16; 2],
    pub empty: u16,
    pub slots: u8,
    pub columns: u8,
    pub counters: Vec<(CounterId, i64, i64, u16)>,
}

#[derive(Default, Clone, Debug, PartialEq)]
pub(crate) struct Insignia {
    pub badges: Vec<Badge>,
    pub pips: BTreeMap<u32, Pips>,
}

impl Insignia {
    pub(super) fn frames(&self) -> Vec<(&OverlayArt, u16)> {
        let mut result: Vec<_> = self.badges.iter().map(|b| (&b.art, b.frame)).collect();
        for p in self.pips.values() {
            result.push((&p.art, p.empty));
            result.extend(p.counters.iter().map(|c| (&p.art, c.3)));
        }
        result
    }

    pub(super) fn parse(
        &mut self,
        source: &str,
        mut entry: Section,
        rules: &Rules,
        symbols: &Symbols,
    ) -> Result<(), IniError> {
        let art = OverlayArt::read(source, &mut entry)?;
        let section = entry.name.as_str();
        let line = entry.line;
        let error = |msg| diagnostic(source, section, line, msg);
        let fields = &mut entry.fields;
        let point = |s: String| {
            let (x, y) = s.split_once(',').ok_or_else(|| error("expected x,y"))?;
            let parse = |s: &str| {
                s.trim()
                    .parse::<i16>()
                    .map_err(|_| error("invalid pixel offset"))
            };
            Ok::<_, IniError>([parse(x)?, parse(y)?])
        };
        let offset = point(ini::required(fields, source, section, line, "Offset")?)?;
        let (kind, name) = section
            .split_once(':')
            .filter(|(_, v)| !v.is_empty() && !v.contains(':'))
            .ok_or_else(|| error("expected a single name"))?;
        if kind == "Badge" {
            let name = ini::required(fields, source, section, line, "When.Tag")?;
            let tag = symbols
                .tag(&name)
                .ok_or_else(|| error("unknown When.Tag"))?;
            if self.badges.len() >= 32 || self.badges.iter().any(|b| b.tag == tag) {
                return Err(error("expected at most 32 distinct badge tags"));
            }
            let frame = ini::required(fields, source, section, line, "Frame")?
                .parse()
                .map_err(|_| error("invalid Frame"))?;
            self.badges.push(Badge {
                art,
                tag,
                frame,
                offset,
            });
        } else {
            let template = symbols
                .template(name)
                .ok_or_else(|| error("unknown Pips template"))?;
            let def = &rules.templates()[template.0 as usize];
            let slots = bounded(fields, source, section, "Slots", 5u8, 1..=64)?;
            let columns = bounded(fields, source, section, "Columns", slots, 1..=slots)?;
            let step = point(ini::required(fields, source, section, line, "Spacing")?)?;
            if step[0] <= 0 || step[1] <= 0 {
                return Err(error("Spacing must be positive"));
            }
            let empty = ini::number(fields, source, section, "EmptyFrame", 0u16)?;
            let list = ini::required(fields, source, section, line, "FullFrames")?;
            // The route already owns the ordered cargo channels, including in stripped rules.
            let ids = if let Some((_, name)) = fields.remove("Counter") {
                vec![
                    symbols
                        .counter(&name)
                        .filter(|id| def.counters.contains(id))
                        .ok_or_else(|| error("expected a mounted entity counter"))?,
                ]
            } else {
                def.route_cycle
                    .as_ref()
                    .ok_or_else(|| error("expected RouteCycle or Counter"))?
                    .counters
                    .clone()
            };
            let frames = list
                .split(',')
                .map(|v| {
                    v.trim()
                        .parse::<u16>()
                        .map_err(|_| error("invalid FullFrames"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if ids.is_empty() || ids.len() != frames.len() || ids.len() > 64 {
                return Err(error(
                    "FullFrames requires one frame per cargo counter (1..64)",
                ));
            }
            let mut counters = Vec::new();
            for (id, frame) in ids.into_iter().zip(frames) {
                let c = &rules.counters()[id.0 as usize];
                if c.max <= c.min || c.scope != engine_schema::Scope::Entity {
                    return Err(error("expected a non-empty entity counter range"));
                }
                counters.push((id, c.min, c.max, frame));
            }
            self.pips.insert(
                template.0,
                Pips {
                    art,
                    offset,
                    step,
                    slots,
                    columns,
                    empty,
                    counters,
                },
            );
        }
        if let Some((key, (at, _))) = entry.fields.into_iter().next() {
            return Err(diagnostic(
                source,
                section,
                at,
                format!("unknown field {key}"),
            ));
        }
        Ok(())
    }
}
