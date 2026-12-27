// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-only pointer sequences. Assets are resolved once at scene load.
use super::effects::bounded;
use crate::ini::{self, IniError, Section, diagnostic};
use engine_schema::Symbols;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct OverlayArt {
    pub image: String,
    pub palette: String,
    pub(crate) opacity: u8,
}
impl OverlayArt {
    pub(super) fn read(source: &str, entry: &mut Section) -> Result<Self, IniError> {
        let mut name = |key| {
            ini::required(&mut entry.fields, source, &entry.name, entry.line, key)
                .map(|v| v.to_ascii_lowercase())
        };
        Ok(Self {
            image: name("Image")?,
            palette: name("Palette")?,
            opacity: 255,
        })
    }
}

macro_rules! cursor_states {
    ($($name:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
        pub enum CursorState { $($name),+, Bound(u16) }
        impl CursorState {
            fn from_name(name: &str) -> Option<Self> {
                match name {
                    $(stringify!($name) => Some(Self::$name),)+
                    _ => None,
                }
            }
        }
    };
}
cursor_states! {
    Default, Select, Move, NoMove, Attack, ForceAttack, AttackMove, Guard, Deploy, NoDeploy,
    Enter, Capture, Repair, NoRepair, Sell, NoSell, Gather, Rally, Beacon,
    ScrollN, ScrollNE, ScrollE, ScrollSE, ScrollS, ScrollSW, ScrollW, ScrollNW,BlockedN,BlockedNE,BlockedE,BlockedSE,BlockedS,BlockedSW,BlockedW,BlockedNW,MiniDefault,MiniMove,MiniAttack,MiniGuard,MiniEnter,MiniBlocked,AttackFar,FogMove,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Axis {
    Center,
    Far,
    Pixels(u16),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CursorClip {
    pub art: OverlayArt,
    pub start: u16,
    pub frames: u16,
    ticks: u16,
    hotspot: [Axis; 2],
}

impl CursorClip {
    #[cfg(any(feature = "window", test))]
    pub(crate) fn frame(&self, elapsed: std::time::Duration) -> u16 {
        let step = elapsed.as_millis() / (16 * u128::from(self.ticks));
        self.start + (step % u128::from(self.frames)) as u16
    }
    #[cfg(any(feature = "window", test))]
    pub(crate) fn hotspot(&self, size: [u32; 2]) -> Option<[f32; 2]> {
        let mut offset = [0.; 2];
        for (i, axis) in self.hotspot.iter().enumerate() {
            let px = match *axis {
                Axis::Center => size[i] / 2,
                Axis::Far => size[i],
                Axis::Pixels(n) => u32::from(n),
            };
            if px > size[i] {
                return None;
            }
            offset[i] = px as f32;
        }
        Some(offset)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Cursors {
    pub clips: BTreeMap<CursorState, CursorClip>,
    pub abilities: BTreeMap<u32, CursorState>,
    pub denied: BTreeMap<u32, CursorState>,
    pub radar: BTreeMap<CursorState, CursorState>,
}

fn check_fields(source: &str, entry: Section) -> Result<(), IniError> {
    if let Some((key, (line, _))) = entry.fields.into_iter().next() {
        return Err(diagnostic(
            source,
            &entry.name,
            line,
            format!("unknown field {key}"),
        ));
    }
    Ok(())
}

pub(super) fn compile(
    source: &str,
    mut entries: Vec<Section>,
    symbols: &Symbols,
) -> Result<Cursors, IniError> {
    let mut out = Cursors::default();
    let defaults = if let Some(i) = entries.iter().position(|e| e.name == "CursorAssets") {
        let mut entry = entries.swap_remove(i);
        let art = OverlayArt::read(source, &mut entry)?;
        check_fields(source, entry)?;
        Some(art)
    } else {
        None
    };
    for mut entry in entries {
        let art = if entry.fields.contains_key("Image") || entry.fields.contains_key("Palette") {
            OverlayArt::read(source, &mut entry)?
        } else {
            defaults.clone().ok_or_else(|| {
                diagnostic(
                    source,
                    &entry.name,
                    entry.line,
                    "missing CursorAssets or Image and Palette",
                )
            })?
        };
        let section = entry.name.as_str();
        let error = |msg| diagnostic(source, section, entry.line, msg);
        let name = section
            .strip_prefix("Cursor:")
            .ok_or_else(|| error("expected Cursor:<state>"))?;
        let state = if let Some(label) = name.strip_prefix("Ability.") {
            if label.is_empty()
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                || !["Abilities", "DeniedAbilities"]
                    .iter()
                    .any(|k| entry.fields.contains_key(*k))
            {
                return Err(error(
                    "a named ability cursor requires a label and an ability binding",
                ));
            }
            CursorState::Bound(
                u16::try_from(out.clips.len()).map_err(|_| error("too many cursor clips"))?,
            )
        } else {
            CursorState::from_name(name).ok_or_else(|| error("unknown cursor state"))?
        };
        let fields = &mut entry.fields;
        let start = ini::required(fields, source, section, entry.line, "Start")?
            .parse::<u16>()
            .map_err(|_| error("invalid Start"))?;
        let frames = bounded(fields, source, section, "Frames", 1u16, 1..=256)?;
        start
            .checked_add(frames - 1)
            .ok_or_else(|| error("cursor frame range overflow"))?;
        let ticks = bounded(fields, source, section, "Ticks", 1u16, 1..=u16::MAX)?;
        let hotspot = ini::required(fields, source, section, entry.line, "Hotspot")?;
        let axis = |s: &str| match s.trim() {
            "Center" => Ok(Axis::Center),
            "Far" => Ok(Axis::Far),
            v => v
                .parse()
                .map(Axis::Pixels)
                .map_err(|_| error("expected Center, Far or a pixel offset")),
        };
        let (x, y) = hotspot
            .split_once(',')
            .ok_or_else(|| error("Hotspot requires x,y"))?;
        let hotspot = [axis(x)?, axis(y)?];
        for (key, bindings) in [
            ("Abilities", &mut out.abilities),
            ("DeniedAbilities", &mut out.denied),
        ] {
            if let Some((at, abilities)) = fields.remove(key) {
                for name in abilities.split(',').map(str::trim) {
                    let id = symbols.ability(name).ok_or_else(|| {
                        diagnostic(source, section, at, format!("unknown ability {name}"))
                    })?;
                    if bindings.insert(id.0, state).is_some() {
                        return Err(error("duplicate cursor ability"));
                    }
                }
            }
        }
        let alternate = if fields.contains_key("MiniStart") {
            let index = ini::required(fields, source, section, entry.line, "MiniStart")?
                .parse::<u16>()
                .map_err(|_| error("invalid MiniStart"))?;
            let length = bounded(fields, source, section, "MiniFrames", 1u16, 1..=256)?;
            index
                .checked_add(length - 1)
                .ok_or_else(|| error("minimap frame range overflow"))?;
            Some((index, length))
        } else {
            None
        };
        let clip = CursorClip {
            art,
            start,
            frames,
            ticks,
            hotspot,
        };
        check_fields(source, entry)?;
        out.clips.insert(state, clip.clone());
        if let Some((start, frames)) = alternate {
            let key = CursorState::Bound(
                u16::try_from(out.clips.len())
                    .map_err(|_| diagnostic(source, "Cursor", 0, "too many cursor clips"))?,
            );
            out.radar.insert(state, key);
            out.clips.insert(
                key,
                CursorClip {
                    start,
                    frames,
                    ..clip
                },
            );
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visuals::VisualConfig;
    #[test]
    fn pointer_clip_rate_hotspot_and_diagnostics() {
        let rules = engine_schema::compile_ini("r", "[Entity:Unit]\n").unwrap();
        let parse = |s: &str| VisualConfig::compile("v", s, &rules.rules, &rules.symbols);
        let ini = "[Cursor:Enter]\nStart=89\nFrames=10\nTicks=4\nHotspot=Center,Far\n[CursorAssets]\nImage=MOUSE.SHA\nPalette=mousepal.pal\n";
        let config = parse(ini).unwrap();
        let clip = &config.cursors.clips[&CursorState::Enter];
        assert_eq!(clip.hotspot([7, 9]), Some([3., 9.]));
        assert_eq!(
            [0, 63, 64, 639, 640].map(|t| clip.frame(std::time::Duration::from_millis(t))),
            [89, 89, 90, 98, 89]
        );
        for (from, to) in [
            ("Enter", "Unknown"),
            ("89", "65535"),
            ("Frames=10", "Frames=0"),
            ("Ticks=4", "Ticks=0"),
            ("Ticks=4", "MiniFrames=2"),
            ("Ticks=4", "MiniStart=65535\nMiniFrames=2"),
            ("Ticks=4", "MiniStart=1\nMiniFrames=0"),
            ("Center,Far", "-1,1"),
            ("Center,Far", "1,2,3"),
            ("Start", "Strat"),
            ("Start", "Abilities=Missing\nStart"),
        ] {
            assert!(parse(&ini.replace(from, to)).is_err(), "{to}");
        }
    }
    #[test]
    fn named_cursor_requires_an_unambiguous_ability_per_outcome() {
        let rules =
            engine_schema::compile_ini("r", "[Entity:Unit]\nAbilities=Mark\n[Ability:Mark]\n")
                .unwrap();
        let ini = "[CursorAssets]\nImage=a.shp\nPalette=b.pal\n[Cursor:Ability.A]\nStart=0\nHotspot=0,0\nAbilities=Mark\n[Cursor:Ability.B]\nStart=1\nHotspot=0,0\nDeniedAbilities=Mark\n";
        let parse = |s: &str| VisualConfig::compile("v", s, &rules.rules, &rules.symbols);
        let cfg = parse(ini).unwrap();
        let id = rules.symbols.ability("Mark").unwrap().0;
        assert_ne!(cfg.cursors.abilities[&id], cfg.cursors.denied[&id]);
        for bad in [
            ini.replace("DeniedAbilities", "Abilities"),
            ini.replace("DeniedAbilities=Mark", ""),
            ini.replace("Ability.B", "Ability."),
            ini.replace("DeniedAbilities=Mark", "DeniedAbilities=Missing"),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }
}
