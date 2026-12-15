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
    pub empty: Option<u16>,
    pub slots: u8,
    pub columns: u8,
    pub source: PipSource,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PipSource {
    Counters(Vec<(CounterId, i64, i64, u16)>),
    Passengers {
        fallback: u16,
        frames: BTreeMap<u32, u16>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HealthBar {
    pub art: OverlayArt,
    pub board: Option<(OverlayArt, u16, [i16; 2])>,
    pub frames: [u16; 3],
    pub empty: Option<u16>,
    pub thresholds: [u8; 2],
    pub offset: [i16; 2],
    pub spacing: [i16; 2],
    pub slots: u8,
    pub bracket: [i16; 2],
}
#[cfg(any(feature = "window", test))]
impl HealthBar {
    pub fn category(bar: Option<&Self>, hp: i64, max: i64) -> usize {
        let thresholds = bar.map_or([50, 25], |b| b.thresholds);
        thresholds
            .into_iter()
            .filter(|&t| i128::from(hp) * 100 > i128::from(max) * i128::from(t))
            .count()
    }
    pub fn fill(&self, hp: i64, max: i64) -> (u8, u16) {
        let index = 2 - Self::category(Some(self), hp, max);
        let hp = i128::from(hp.clamp(0, max));
        let max = i128::from(max);

        let slots = hp * i128::from(self.slots) / max;
        ((slots as u8).max(u8::from(hp > 0)), self.frames[index])
    }
}

#[derive(Default, Clone, Debug, PartialEq)]
pub(crate) struct Insignia {
    pub health: BTreeMap<u32, HealthBar>,
    pub badges: Vec<Badge>,
    pub pips: BTreeMap<u32, Pips>,
}

impl Insignia {
    pub(super) fn frames(&self) -> Vec<(&OverlayArt, u16)> {
        let mut result: Vec<_> = self.badges.iter().map(|b| (&b.art, b.frame)).collect();
        for b in self.health.values() {
            result.extend(b.frames.into_iter().chain(b.empty).map(|i| (&b.art, i)));
            if let Some((art, index, _)) = &b.board {
                result.push((art, *index));
            }
        }
        for p in self.pips.values() {
            result.extend(p.empty.map(|frame| (&p.art, frame)));
            match &p.source {
                PipSource::Counters(counters) => {
                    result.extend(counters.iter().map(|c| (&p.art, c.3)))
                }
                PipSource::Passengers { fallback, frames } => {
                    result.push((&p.art, *fallback));
                    result.extend(frames.values().map(|&frame| (&p.art, frame)));
                }
            }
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
        if kind == "HealthBar" {
            let templates = ini::required(fields, source, section, line, "Templates")?;
            let spacing = point(ini::required(fields, source, section, line, "Spacing")?)?;
            let bracket = point(ini::required(fields, source, section, line, "Bracket")?)?;
            let slots = bounded(fields, source, section, "Slots", 8u8, 1..=96)?;
            let yellow = bounded(fields, source, section, "Yellow", 50u8, 1..=99)?;
            let red = bounded(fields, source, section, "Red", 25u8, 0..=yellow - 1)?;
            if spacing == [0, 0] || bracket.iter().any(|&x| !(1..=1024).contains(&x)) {
                return Err(error("invalid health geometry"));
            }
            let mut frame = |key| {
                ini::required(fields, source, section, line, key)?
                    .parse::<u16>()
                    .map_err(|_| error("invalid health frame"))
            };
            let frames = [
                frame("GreenFrame")?,
                frame("YellowFrame")?,
                frame("RedFrame")?,
            ];
            let empty = fields
                .remove("EmptyFrame")
                .map(|(_, v)| v.parse().map_err(|_| error("invalid EmptyFrame")))
                .transpose()?;
            let board = if let Some((_, image)) = fields.remove("Board") {
                let pos = point(ini::required(fields, source, section, line, "BoardOffset")?)?;
                let index = bounded(fields, source, section, "BoardFrame", 0u16, 0..=65535)?;
                Some((
                    OverlayArt {
                        image: image.to_ascii_lowercase(),
                        palette: art.palette.clone(),
                    },
                    index,
                    pos,
                ))
            } else {
                None
            };
            let bar = HealthBar {
                art,
                board,
                frames,
                empty,
                thresholds: [yellow, red],
                offset,
                spacing,
                slots,
                bracket,
            };
            for name in templates.split(',') {
                let id = symbols
                    .template(name.trim())
                    .ok_or_else(|| error("unknown health template"))?;
                if self.health.insert(id.0, bar.clone()).is_some() {
                    return Err(error("duplicate health template"));
                }
            }
        } else if kind == "Badge" {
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
            let passengers = fields.remove("PassengerFrame");
            let slots = if passengers.is_some() {
                def.container_capacity
                    .filter(|n| (1..=64).contains(n))
                    .ok_or_else(|| error("PassengerFrame requires Container.Capacity in 1..64"))?
                    as u8
            } else {
                bounded(fields, source, section, "Slots", 5u8, 1..=64)?
            };
            let columns = bounded(fields, source, section, "Columns", slots, 1..=slots)?;
            let step = point(ini::required(fields, source, section, line, "Spacing")?)?;
            if step[0] <= 0 || step[1] <= 0 {
                return Err(error("Spacing must be positive"));
            }
            let empty = match fields.remove("EmptyFrame") {
                Some((_, v)) if v == "None" => None,
                Some((_, v)) => Some(v.parse().map_err(|_| error("invalid EmptyFrame"))?),
                None => Some(0),
            };
            let data = if let Some((_, value)) = passengers {
                let fallback = value.parse().map_err(|_| error("invalid PassengerFrame"))?;
                let mut frames = BTreeMap::new();
                for (key, (at, value)) in std::mem::take(fields) {
                    let id = key
                        .strip_prefix("PassengerFrame.")
                        .and_then(|n| symbols.template(n))
                        .ok_or_else(|| {
                            diagnostic(
                                source,
                                section,
                                at,
                                format!("unexpected passenger binding {key}"),
                            )
                        })?;
                    let frame = value
                        .parse()
                        .map_err(|_| diagnostic(source, section, at, "invalid passenger frame"))?;
                    frames.insert(id.0, frame);
                }
                PipSource::Passengers { fallback, frames }
            } else {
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
                PipSource::Counters(counters)
            };
            self.pips.insert(
                template.0,
                Pips {
                    art,
                    offset,
                    step,
                    slots,
                    columns,
                    empty,
                    source: data,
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

#[test]
fn segmented_health_uses_inclusive_thresholds_and_floor() {
    let rules = engine_schema::compile_ini("r", "[Entity:A]\n").unwrap();
    let cfg=crate::visuals::VisualConfig::compile("v","[HealthBar:a]\nImage=p.shp\nPalette=p.pal\nTemplates=A\nOffset=0,0\nSpacing=2,0\nBracket=10,15\nSlots=8\nGreenFrame=16\nYellowFrame=17\nRedFrame=18\n",&rules.rules,&rules.symbols).unwrap();
    let bar = cfg.insignia.health.values().next().unwrap();
    for (hp, n, i) in [
        (100, 8, 16),
        (51, 4, 16),
        (50, 4, 17),
        (26, 2, 17),
        (25, 2, 18),
        (1, 1, 18),
        (0, 0, 18),
        (100, 8, 16),
    ] {
        assert_eq!(bar.fill(hp, 100), (n, i))
    }
}
