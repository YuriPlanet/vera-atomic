// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Health numbers reuse the bar's thresholds, visibility and projection.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Digits {
    pub art: OverlayArt,
    // (first numeral, separator) indexed by HealthBar::category.
    pub glyphs: [(u16, u16); 3],
    pub offset: [i16; 2],
    pub spacing: [i16; 2],
    pub edge_spacing: [i16; 2],
}

impl Digits {
    pub(super) fn read(source: &str, mut entry: Section) -> Result<Self, IniError> {
        let art = OverlayArt::read(source, &mut entry)?;
        let section = &entry.name;
        let error = |msg: &str| diagnostic(source, section, entry.line, msg);
        let mut pair = |key: &str| {
            let raw = ini::required(&mut entry.fields, source, section, entry.line, key)?;
            let Some((a, b)) = raw.split_once(',') else {
                return Err(error(&format!("{key} expects a pair")));
            };
            let value = |s: &str| {
                s.trim()
                    .parse::<i16>()
                    .map_err(|_| error(&format!("invalid {key}")))
            };
            Ok([value(a)?, value(b)?])
        };
        let offset = pair("Offset")?;
        let spacing = pair("Spacing")?;
        let edge_spacing = pair("EdgeSpacing")?;
        if [spacing, edge_spacing].contains(&[0, 0]) {
            return Err(error("health numbers require nonzero spacing"));
        }
        let mut glyphs = [(0, 0); 3];
        for (dst, key) in glyphs.iter_mut().zip(["Red", "Yellow", "Green"]) {
            let [start, slash] = pair(key)?;
            if start < 0 || slash < 0 || (start..=start.saturating_add(9)).contains(&slash) {
                return Err(error(&format!(
                    "{key} expects first digit and distinct slash frames"
                )));
            }
            *dst = (start as u16, slash as u16);
        }
        if let Some((key, (at, _))) = entry.fields.into_iter().next() {
            return Err(diagnostic(
                source,
                section,
                at,
                format!("unknown field {key}"),
            ));
        }
        Ok(Self {
            art,
            glyphs,
            offset,
            spacing,
            edge_spacing,
        })
    }

    #[cfg(any(feature = "window", test))]
    pub fn layout(
        &self,
        b: &HealthBar,
        hp: i64,
        maximum: i64,
        position: [f32; 2],
    ) -> impl Iterator<Item = (u16, [f32; 2])> {
        let (first, slash) = self.glyphs[HealthBar::category(Some(b), hp, maximum)];
        let (xy, step) = if let Some(corners) = b.bracket {
            (
                [
                    f32::from(corners[0][0]),
                    f32::from(corners[0][1]) - f32::from(b.rise),
                ],
                self.edge_spacing,
            )
        } else {
            (
                std::array::from_fn(|k| {
                    f32::from(b.offset[k]) + f32::from(b.spacing[k]) * f32::from(b.slots - 1)
                }),
                self.spacing,
            )
        };
        // Compose right to left without formatting strings in a selection loop.
        let number = move |mut n: i64| {
            std::iter::from_fn(move || {
                if n < 0 {
                    return None;
                }
                let glyph = first + (n % 10) as u16;
                n = if n < 10 { -1 } else { n / 10 };
                Some(glyph)
            })
        };
        number(maximum)
            .chain([slash])
            .chain(number(hp.clamp(0, maximum)))
            .enumerate()
            .map(move |(i, index)| {
                (
                    index,
                    std::array::from_fn(|k| {
                        position[k] + xy[k] + f32::from(self.offset[k])
                            - i as f32 * f32::from(step[k])
                    }),
                )
            })
    }
}

#[test]
fn health_numbers_follow_bar_thresholds_edges_and_checked_data() {
    let compiled = engine_schema::compile_ini("rules.ini", "[Entity:Actor]\n").unwrap();
    let compile = |input: &str| {
        crate::visuals::VisualConfig::compile(
            "visuals.ini",
            input,
            &compiled.rules,
            &compiled.symbols,
        )
    };
    let input = "[HealthDigits]\nImage=n.shp\nPalette=p.pal\nOffset=0,-8\nSpacing=4,0\nEdgeSpacing=4,-2\nGreen=0,30\nYellow=10,32\nRed=20,34\n[HealthBar:Test]\nTemplates=Actor\nImage=board.shp\nPalette=p.pal\nOffset=0,0\nSpacing=2,0\nSlots=8\nGreenFrame=16\nYellowFrame=17\nRedFrame=18\n";
    let compiled = compile(input).unwrap();
    let digits = compiled.insignia.digits.unwrap();
    let mut bar = compiled.insignia.health.into_values().next().unwrap();
    for (hp, expected) in [
        (51, vec![0, 0, 1, 30, 1, 5]),
        (50, vec![10, 10, 11, 32, 10, 15]),
        (25, vec![20, 20, 21, 34, 25, 22]),
        (0, vec![20, 20, 21, 34, 20]),
    ] {
        assert_eq!(
            digits
                .layout(&bar, hp, 100, [0.; 2])
                .map(|(i, _)| i)
                .collect::<Vec<_>>(),
            expected
        );
    }
    assert_eq!(digits.layout(&bar, i64::MAX, i64::MAX, [0.; 2]).count(), 39);
    bar.bracket = Some([[0, -14]; 4]);
    bar.rise = 30;
    assert_eq!(
        digits.layout(&bar, 1, 7, [5., 80.]).nth(1),
        Some((34, [1., 30.]))
    );
    for (field, bad) in [
        ("4,0", "0,0"),
        ("20,34", "20,26"),
        ("10,32", "-10,32"),
        ("Offset", "Unknown"),
    ] {
        assert!(compile(&input.replace(field, bad)).is_err(), "{field}");
    }
}
