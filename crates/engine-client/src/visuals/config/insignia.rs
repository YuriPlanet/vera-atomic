// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolved, presentation-only badge and cargo bindings.
use super::{
    OverlayArt,
    effects::{bounded, flag},
};
use crate::ini::{self, IniError, Section, diagnostic};
use engine_schema::{CounterId, Rules, Symbols, TagId};
mod digits;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Badge {
    pub tag: TagId,
    pub rank: Option<u8>,
    pub art: OverlayArt,
    pub frame: u16,
    pub offset: [i16; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CycleBadge {
    pub status: engine_schema::StatusId,
    pub art: OverlayArt,
    pub offset: [i16; 2],
    pub center: bool,
    pub stages: u16,
    pub frames: u16,
    pub ticks: u64,
}
#[cfg(any(feature = "window", test))]
impl CycleBadge {
    pub fn index(&self, frame: u64, (remaining, total): (u64, u64)) -> u16 {
        let elapsed = total.saturating_sub(remaining);
        let stage = (u128::from(elapsed) * u128::from(self.stages) / u128::from(total.max(1)))
            .min(u128::from(self.stages - 1)) as u16;
        stage * self.frames + ((frame / self.ticks) % u64::from(self.frames)) as u16
    }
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
    pub show_on_hover: bool,
    pub include_allies: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PipSource {
    OwnerLinks {
        filled: u16,
        excess: Option<u16>,
    },
    Counters(Vec<(CounterId, i64, i64, u16)>),
    Passengers {
        fallback: u16,
        frames: BTreeMap<u32, u16>,
    },
}

// The body height is already in world units. Resolve once at load time,
// including when one bar is shared between templates of different heights.
// See builtype.cpp:1265,1449 and techno.cpp:1149-1172.
#[derive(Clone, Copy)]
enum BracketHeight {
    Levels(i16),
    Collider,
}

impl BracketHeight {
    const MAX: i16 = 64;

    fn pixels(self, height: i64) -> Option<i16> {
        let level = engine_math::TERRAIN_LEVEL_Q32;
        let step = crate::HEIGHT_STEP as i16;
        match self {
            Self::Levels(levels) => Some(levels * step),
            Self::Collider if (level..=i64::from(Self::MAX) * level).contains(&height) => {
                i16::try_from((height * i64::from(step) + level / 2) / level).ok()
            }
            Self::Collider => None,
        }
    }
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
    /// Extents of the footprint in the local ground plane, projected once
    /// when resolving each template. Corners are back, right, left, front.
    pub bracket: Option<[[i16; 2]; 4]>,
    pub rise: i16,
    pub shift: i16,
    pub group_offset: Option<[i16; 2]>,
    pub badge_anchor: Option<[i16; 2]>,
}
impl HealthBar {
    fn project_bounds(&mut self, cells: &[(i32, i32)], edge: bool) -> Option<()> {
        let (mut west, mut north) = *cells.first()?;
        let (mut east, mut south) = (west, north);
        for &(x, y) in cells {
            west = west.min(x);
            north = north.min(y);
            east = east.max(x);
            south = south.max(y);
        }
        let mut ground = [[0i16; 2]; 4];
        for (i, p) in ground.iter_mut().enumerate() {
            let x = if i & 1 == 0 {
                west as f32 - 0.5
            } else {
                east as f32 + 0.5
            };
            let y = if i & 2 == 0 {
                north as f32 - 0.5
            } else {
                south as f32 + 0.5
            };
            let point = crate::project(x, y, 0.);
            if point.iter().any(|n| n.abs() > 4096.) {
                return None;
            }
            *p = point.map(|n| n as i16);
        }
        if edge {
            let span = ground[2][1] - ground[0][1];
            let [sx, sy] = self.spacing;
            if sx >= 0
                || sy <= 0
                || i32::from(sx) * crate::HALF_HEIGHT as i32
                    != -i32::from(sy) * crate::HALF_WIDTH as i32
            {
                return None;
            }
            let slots = span / sy;
            if !(1..=96).contains(&slots) {
                return None;
            }
            self.slots = slots as u8;
            for (i, base) in [ground[2][0], ground[2][1] - self.rise]
                .into_iter()
                .enumerate()
            {
                self.offset[i] = base
                    .checked_sub(self.spacing[i].checked_mul(slots)?)?
                    .checked_add(self.offset[i])?;
            }
        }
        self.bracket = Some(ground);
        Some(())
    }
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
    pub digits: Option<digits::Digits>,
    pub owner_marks: [Option<OwnerMark>; 2],
    pub health: BTreeMap<u32, HealthBar>,
    pub badges: Vec<Badge>,
    pub cycles: Vec<CycleBadge>,
    pub pips: BTreeMap<u32, Pips>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OwnerMark {
    pub height: i16,
    pub art: OverlayArt,
    pub offset: [i16; 2],
    pub frames: u16,
    pub ticks: u64,
}
impl Insignia {
    pub(super) fn frames(&self) -> Vec<(&OverlayArt, u16)> {
        let mut result: Vec<_> = self.badges.iter().map(|b| (&b.art, b.frame)).collect();
        if let Some(d) = &self.digits {
            for (start, slash) in d.glyphs {
                result.extend((start..=start + 9).chain([slash]).map(|i| (&d.art, i)));
            }
        }
        for b in &self.cycles {
            result.extend((0..b.stages * b.frames).map(|i| (&b.art, i)));
        }
        for m in self.owner_marks.iter().flatten() {
            result.extend((0..m.frames).map(|i| (&m.art, i)));
        }
        for b in self.health.values() {
            result.extend(b.frames.into_iter().chain(b.empty).map(|i| (&b.art, i)));
            if let Some((art, index, _)) = &b.board {
                result.push((art, *index));
            }
        }
        for p in self.pips.values() {
            result.extend(p.empty.map(|frame| (&p.art, frame)));
            match &p.source {
                PipSource::OwnerLinks { filled, excess } => {
                    result.push((&p.art, *filled));
                    result.extend(excess.map(|v| (&p.art, v)));
                }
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
        if entry.name == "HealthDigits" {
            self.digits = Some(digits::Digits::read(source, entry)?);
            return Ok(());
        }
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
            let height = match fields.get("BracketLevels") {
                None => None,
                Some((_, value)) if value == "Collider" => {
                    fields.remove("BracketLevels");
                    Some(BracketHeight::Collider)
                }
                Some(_) => Some(BracketHeight::Levels(bounded(
                    fields,
                    source,
                    section,
                    "BracketLevels",
                    1i16,
                    1..=BracketHeight::MAX,
                )?)),
            };
            let shift = bounded(fields, source, section, "ShiftY", 0i16, -512..=512)?;
            let edge = fields.get("Slots").is_some_and(|(_, v)| v == "Edge");
            let slots = if edge {
                fields.remove("Slots");
                if height.is_none() {
                    return Err(error("Slots=Edge requires BracketLevels"));
                }
                1
            } else {
                bounded(fields, source, section, "Slots", 8u8, 1..=96)?
            };
            let yellow = bounded(fields, source, section, "Yellow", 50u8, 1..=99)?;
            let red = bounded(fields, source, section, "Red", 25u8, 0..=yellow - 1)?;
            if spacing == [0, 0] {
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
                        opacity: 255,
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
                bracket: None,
                rise: 0,
                shift,
                group_offset: fields
                    .remove("GroupOffset")
                    .map(|(_, s)| point(s))
                    .transpose()?,
                badge_anchor: fields
                    .remove("BadgeAnchor")
                    .map(|(_, raw)| point(raw))
                    .transpose()?,
            };
            for name in templates.split(',') {
                let id = symbols
                    .template(name.trim())
                    .ok_or_else(|| error("unknown health template"))?;
                let mut style = bar.clone();
                if let Some(height) = height {
                    let def = &rules.templates()[id.0 as usize];
                    style.rise = height.pixels(def.collision_height).ok_or_else(|| {
                        diagnostic(source, section, line, format!(
                            "BracketLevels=Collider requires Collider.Height in 1..=64 terrain levels for {}",
                            name.trim()
                        ))
                    })?;
                    style
                        .project_bounds(&def.footprint, edge)
                        .ok_or_else(|| error("invalid bracket footprint or edge spacing"))?;
                }
                if self.health.insert(id.0, style).is_some() {
                    return Err(error("duplicate health template"));
                }
            }
        } else if kind == "Badge" && fields.contains_key("When.Binding") {
            let index = match ini::required(fields, source, section, line, "When.Binding")?.as_str()
            {
                "Temporary" => 0,
                "Permanent" => 1,
                _ => return Err(error("expected Temporary or Permanent")),
            };
            let frames = bounded(fields, source, section, "Frames", 1u16, 1..=256)?;
            let ticks = bounded(fields, source, section, "Ticks", 1u64, 1..=3600)?;
            if self.owner_marks[index]
                .replace(OwnerMark {
                    height: bounded(fields, source, section, "Height", 0i16, -4096..=4096)?,
                    art,
                    offset,
                    frames,
                    ticks,
                })
                .is_some()
            {
                return Err(error("duplicate binding mark"));
            }
        } else if kind == "Badge" && fields.contains_key("When.Status") {
            let name = ini::required(fields, source, section, line, "When.Status")?;
            let status = symbols
                .iter()
                .find(|s| s.kind == engine_schema::RuleKind::Status && s.name == name)
                .map(|s| engine_schema::StatusId(s.id))
                .ok_or_else(|| error("unknown When.Status"))?;
            let period = rules.statuses[status.0 as usize]
                .period
                .ok_or_else(|| error("When.Status requires a periodic status"))?;
            let stages = bounded(fields, source, section, "Stages", 1u16, 1..=256)?;
            let frames = bounded(fields, source, section, "Frames", 1u16, 1..=256)?;
            let ticks = bounded(fields, source, section, "Ticks", 1u64, 1..=3600)?;
            let center = match fields.remove("Anchor").as_ref().map(|(_, v)| v.as_str()) {
                None | Some("Origin") => false,
                Some("FootprintCenter") => true,
                _ => return Err(error("Anchor must be Origin or FootprintCenter")),
            };
            if self.cycles.len() >= 32
                || self.cycles.iter().any(|b| b.status == status)
                || u64::from(stages) > period
                || u32::from(stages) * u32::from(frames) > 256
            {
                return Err(error(
                    "expected unique timed badge, up to 32 bindings, one tick per stage and at most 256 total frames",
                ));
            }
            self.cycles.push(CycleBadge {
                art,
                status,
                offset,
                stages,
                frames,
                ticks,
                center,
            });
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
            let rank = fields
                .remove("Rank")
                .map(|(_, v)| {
                    v.parse::<u8>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or_else(|| error("Rank must be 1..255"))
                })
                .transpose()?;
            self.badges.push(Badge {
                rank,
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
            let show_on_hover = flag(fields, source, section, "ShowOnHover")?;
            let include_allies = flag(fields, source, section, "IncludeAllies")?;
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
            let data = if let Some((_, value)) = fields.remove("OwnerLinkFrame") {
                if passengers.is_some() {
                    return Err(error("conflicting Pip sources"));
                }
                let filled = value.parse().map_err(|_| error("invalid OwnerLinkFrame"))?;
                let excess = fields
                    .remove("ExcessFrame")
                    .map(|(_, v)| v.parse().map_err(|_| error("invalid ExcessFrame")))
                    .transpose()?;
                PipSource::OwnerLinks { filled, excess }
            } else if let Some((_, value)) = passengers {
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
                    show_on_hover,
                    include_allies,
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
fn period_badge_follows_six_stages_and_does_not_select_a_rank() {
    let rules=engine_schema::compile_ini("r","[Entity:A]\n[Status:Cycle]\nPeriod=450\nPulse=Tick\n[Event:Tick]\nEvent=OnCustomSignal(Tick)\nEffect=Eff_DestroyEntity(Self)\n[Status:Other]\nDuration=450\n").unwrap();
    let parse =
        |src: &str| crate::visuals::VisualConfig::compile("v", src, &rules.rules, &rules.symbols);
    let input = "[Badge:Time]\nWhen.Status=Cycle\nImage=x.shp\nPalette=p.pal\nOffset=0,0\nAnchor=FootprintCenter\nStages=6\nFrames=2\nTicks=8\n";
    let config = parse(input).unwrap();
    let layout = &config.insignia;
    assert!(layout.badges.is_empty());
    assert_eq!(layout.frames().len(), 12);
    let style = &layout.cycles[0];
    for t in 0..450 {
        assert_eq!(
            style.index(13 + t, (450 - t, 450)),
            ((t / 75) * 2 + (13 + t) / 8 % 2) as u16
        );
    }
    assert_eq!(style.index(450, (0, 450)), 10);
    for (old, bad) in [
        ("Cycle", "Other"),
        ("Cycle", "Missing"),
        ("Ticks=8", "Ticks=0"),
        ("Stages=6", "Stages=129"),
        ("FootprintCenter", "Unsupported"),
        ("Frames=2", "Frames=0"),
    ] {
        assert!(parse(&input.replace(old, bad)).is_err(), "{bad}");
    }
}

#[test]
fn projected_bar_uses_template_bounds_and_checks_geometry() {
    let rules = engine_schema::compile_ini(
        "r",
        "[Entity:A]\nFootprint=Rect(5,3)\n[Entity:B]\nFootprint=Rect(1,1)\n[Entity:C]\n",
    )
    .unwrap();
    let parse =
        |src: &str| crate::visuals::VisualConfig::compile("v", src, &rules.rules, &rules.symbols);
    let ini = "[HealthBar:Box]\nTemplates=A,B\nImage=p.shp\nPalette=p.pal\nSlots=Edge\nOffset=3,4\nSpacing=-4,2\nGroupOffset=0,7\nBracketLevels=4\nGreenFrame=1\nYellowFrame=2\nRedFrame=4\n";
    let cfg = parse(ini).unwrap();
    let bar = |s: &str| &cfg.insignia.health[&rules.symbols.template(s).unwrap().0];
    assert_eq!(
        bar("A").bracket,
        Some([[0, -15], [150, 60], [-90, 30], [60, 105]])
    );
    assert_eq!((bar("A").slots, bar("B").slots), (22, 7));
    for (old, new) in [
        ("A,B", "C"),
        ("-4,2", "0,0"),
        ("-4,2", "1,2"),
        ("BracketLevels=4", "BracketLevels=0"),
        ("BracketLevels=4", "Bracket=40,30"),
        ("BracketLevels=4", "ShiftY=0"),
        ("GroupOffset=0,7", "ShiftY=513"),
    ] {
        assert!(parse(&ini.replace(old, new)).is_err(), "{new}");
    }
}

#[test]
fn bracket_height_uses_each_templates_collider_or_an_explicit_visual_override() {
    let rules = engine_schema::compile_ini(
        "r",
        "[Entity:A]\nFootprint=Rect(2,2)\nCollider.Height=0.8125\n\
         [Entity:B]\nFootprint=Rect(2,2)\nCollider.Height=2.03125\n\
         [Entity:C]\nFootprint=Rect(2,2)\nCollider.Height=1\n\
         [Entity:D]\nFootprint=Rect(2,2)\n\
         [Entity:E]\nFootprint=Rect(2,2)\nCollider.Height=26.1\n\
         [Entity:F]\nFootprint=Rect(2,2)\nCollider.Height=26\n\
         [Entity:G]\nFootprint=Rect(2,2)\nCollider.Height=0.40625\n",
    )
    .unwrap();
    let input = "[HealthBar:Box]\nTemplates=A,B,C,F,G\nImage=p.shp\nPalette=p.pal\nSlots=Edge\n\
                 Offset=3,4\nSpacing=-4,2\nBracketLevels=Collider\nGreenFrame=1\nYellowFrame=2\nRedFrame=4\n";
    let parse =
        |s: &str| crate::visuals::VisualConfig::compile("v", s, &rules.rules, &rules.symbols);
    let config = parse(input).unwrap();
    for (name, rise) in [("A", 30), ("B", 75), ("C", 37), ("F", 960), ("G", 15)] {
        let style = &config.insignia.health[&rules.symbols.template(name).unwrap().0];
        assert_eq!(style.rise, rise);
        assert_eq!(style.slots, 15);
    }
    for name in ["D", "E"] {
        let bad = input.replace("A,B,C,F,G", &format!("A,{name}"));
        let err = parse(&bad).unwrap_err();
        assert!(err.message.contains("Collider.Height") && err.message.ends_with(name));
        let explicit = parse(&bad.replace("BracketLevels=Collider", "BracketLevels=3")).unwrap();
        assert!(
            explicit
                .insignia
                .health
                .values()
                .all(|style| style.rise == 45)
        );
    }
}

#[test]
fn segmented_health_uses_inclusive_thresholds_and_floor() {
    let rules = engine_schema::compile_ini("r", "[Entity:A]\n").unwrap();
    let input = "[HealthBar:a]\nImage=p.shp\nPalette=p.pal\nTemplates=A\nOffset=0,0\nSpacing=2,0\nSlots=8\nGreenFrame=16\nYellowFrame=17\nRedFrame=18\n";
    let parse =
        |src: &str| crate::visuals::VisualConfig::compile("v", src, &rules.rules, &rules.symbols);
    let cfg = parse(input).unwrap();
    let shifted = parse(&format!("{input}BadgeAnchor=-3,6\n")).unwrap();
    assert_eq!(
        shifted
            .insignia
            .health
            .values()
            .next()
            .unwrap()
            .badge_anchor,
        Some([-3, 6])
    );
    for bad in ["", "2", "1,1,3", "-99999,0"] {
        assert!(
            parse(&format!("{input}BadgeAnchor={bad}\n")).is_err(),
            "{bad}"
        );
    }
    let bar = cfg.insignia.health.values().next().unwrap();
    assert!(bar.badge_anchor.is_none());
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
