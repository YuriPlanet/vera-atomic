// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Native, presentation-only composable entity state effects.
use crate::ini::{IniError, Section, diagnostic};
use engine_schema::{CounterId, RuleKind, Rules, StatusId, Symbols, TagId};

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(feature = "window"), allow(dead_code))]
pub(crate) struct StateStyle {
    pub tag: Option<TagId>,
    pub status: Option<StatusId>,
    pub owner_compare: Option<(CounterId, CounterId, bool)>,
    pub tint: [f32; 3],
    pub brightness: f32,
    pub brightness_offset: f32,
    pub pause_opacity: Option<f32>,
    pub envelope: Option<std::sync::Arc<Envelope>>,
    pub pulse: Option<(u16, u16)>,
}

pub(super) fn status_gate(
    fields: &mut crate::ini::Fields,
    source: &str,
    section: &str,
    symbols: &Symbols,
) -> Result<Option<StatusId>, IniError> {
    fields
        .remove("When.Status")
        .map(|(at, name)| {
            symbols
                .iter()
                .find(|item| item.kind == RuleKind::Status && item.name == name)
                .map(|item| StatusId(item.id))
                .ok_or_else(|| diagnostic(source, section, at, "unknown When.Status"))
        })
        .transpose()
}

pub(super) fn compile(
    source: &str,
    sections: Vec<Section>,
    rules: &Rules,
    symbols: &Symbols,
) -> Result<Vec<Vec<StateStyle>>, IniError> {
    let mut result = vec![Vec::new(); rules.templates().len()];
    for mut entry in sections {
        let section = entry.name.as_str();
        let (template, _name) = section
            .strip_prefix("StateTint:")
            .and_then(|s| s.split_once(':'))
            .filter(|(template, name)| {
                !template.is_empty() && !name.is_empty() && !name.contains(':')
            })
            .ok_or_else(|| {
                diagnostic(
                    source,
                    section,
                    entry.line,
                    "StateTint requires template and name",
                )
            })?;
        let scope = if template == "*" {
            0..rules.templates().len()
        } else {
            let id = symbols
                .template(template)
                .ok_or_else(|| {
                    diagnostic(source, section, entry.line, "unknown StateTint template")
                })?
                .0 as usize;
            id..id + 1
        };
        let fields = &mut entry.fields;
        let tag = fields
            .remove("When.Tag")
            .map(|(at, name)| {
                symbols
                    .tag(&name)
                    .ok_or_else(|| diagnostic(source, section, at, "unknown When.Tag"))
            })
            .transpose()?;
        let status = status_gate(fields, source, section, symbols)?;
        let owner_compare = super::building::comparison(
            fields, source, section, entry.line, rules, symbols, "When",
        )?;
        if tag.is_none() && status.is_none() && owner_compare.is_none() {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "StateTint requires a condition",
            ));
        }
        let tint = if let Some((at, text)) = fields.remove("Color") {
            super::effects::rgb_hex(&text)
                .ok_or_else(|| diagnostic(source, section, at, "Color requires RGB hex"))?
                .map(|c| f32::from(c) / 255.0)
        } else {
            [1.0; 3]
        };
        let brightness =
            super::effects::bounded(fields, source, section, "Brightness", 1., 0.0..=2.0)?;
        let brightness_offset =
            super::effects::bounded(fields, source, section, "BrightnessOffset", 0., -2.0..=2.0)?;
        let parse_tick = |item: Option<(usize, String)>,
                          key: &str|
         -> Result<Option<u16>, IniError> {
            item.map(|(at, text)| {
                text.parse::<u16>()
                    .ok()
                    .filter(|n| (1..=600).contains(n))
                    .ok_or_else(|| diagnostic(source, section, at, format!("{key} must be 1..600")))
            })
            .transpose()
        };
        let period = parse_tick(fields.remove("Pulse.Period"), "Pulse.Period")?;
        let on = parse_tick(fields.remove("Pulse.On"), "Pulse.On")?;
        let pulse = match (period, on) {
            (None, None) => None,
            (Some(period), Some(on)) if on < period => Some((period, on)),
            _ => {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "Pulse.Period and Pulse.On required; On must be less than Period",
                ));
            }
        };
        if template == "*" && status.is_none() {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "wildcard StateTint requires When.Status",
            ));
        }
        let paused = super::effects::flag(fields, source, section, "PauseAnimations")?;
        if paused && (status.is_none() || pulse.is_some()) {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "PauseAnimations requires When.Status without Pulse",
            ));
        }
        let pause_opacity = paused
            .then(|| {
                super::effects::bounded(fields, source, section, "PauseOpacity", 1., 0.0..=1.0)
            })
            .transpose()?;
        let mut curve = |key| read_curve(fields, source, section, key);
        let envelope = match (
            curve("Brightness.Start")?,
            curve("Brightness.Loop")?,
            curve("Brightness.End")?,
        ) {
            (None, None, None) => None,
            (start, Some(repeat), end)
                if status.is_some_and(|id| rules.statuses[id.0 as usize].duration.is_some())
                    && pulse.is_none() =>
            {
                Some(std::sync::Arc::new(Envelope { start, repeat, end }))
            }
            _ => {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "brightness animation needs a finite When.Status and Brightness.Loop without Pulse",
                ));
            }
        };
        if let Some((key, (at, _))) = fields.iter().next() {
            return Err(diagnostic(
                source,
                section,
                *at,
                format!("unknown field {key}"),
            ));
        }
        for styles in &mut result[scope] {
            if styles.len() >= 16 {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "maximum 16 state tints per template",
                ));
            }
            styles.push(StateStyle {
                tag,
                status,
                owner_compare,
                tint,
                brightness,
                brightness_offset,
                pause_opacity,
                envelope: envelope.clone(),
                pulse,
            });
        }
    }
    Ok(result)
}

fn read_curve(
    fields: &mut crate::ini::Fields,
    source: &str,
    section: &str,
    key: &str,
) -> Result<Option<Curve>, IniError> {
    fields
        .remove(key)
        .map(|(at, v)| {
            Curve::parse(&v).ok_or_else(|| {
                diagnostic(
                    source,
                    section,
                    at,
                    format!(
                        "{key} needs 2..32 ordered tick:brightness keys starting at zero in 0..2"
                    ),
                )
            })
        })
        .transpose()
}

/// A target connection has an observed start and no predicted end.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TargetTint {
    pub mask: [u8; 3],
    pub envelope: Option<Envelope>,
}
impl TargetTint {
    pub(super) fn compile(
        fields: &mut crate::ini::Fields,
        source: &str,
        section: &str,
        line: usize,
        output: &mut Vec<Self>,
    ) -> Result<Option<std::num::NonZeroU16>, IniError> {
        let color = fields.contains_key("TargetMask");
        let mask = super::effects::color(fields, source, section, "TargetMask", [0; 3])?;
        let start = read_curve(fields, source, section, "TargetBrightness.Start")?;
        let repeat = read_curve(fields, source, section, "TargetBrightness.Loop")?;
        if !color && start.is_none() && repeat.is_none() {
            return Ok(None);
        }
        if start.is_some() && repeat.is_none() {
            return Err(diagnostic(
                source,
                section,
                line,
                "TargetBrightness.Start requires TargetBrightness.Loop",
            ));
        }
        let index = u16::try_from(output.len() + 1)
            .map_err(|_| diagnostic(source, section, line, "too many target tints"))?;
        output.push(Self {
            mask,
            envelope: repeat.map(|repeat| Envelope {
                start,
                repeat,
                end: None,
            }),
        });
        Ok(std::num::NonZeroU16::new(index))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Envelope {
    start: Option<Curve>,
    repeat: Curve,
    end: Option<Curve>,
}
#[cfg(any(test, feature = "window"))]
impl Envelope {
    pub fn sample(&self, left: u64, total: u64) -> f32 {
        self.sample_at_age(left, total.saturating_sub(left))
    }

    pub fn sample_at_age(&self, left: u64, age: u64) -> f32 {
        if let Some(end) = &self.end
            && left <= end.duration()
        {
            return end.sample(end.duration() - left);
        }
        self.at_age(age)
    }

    pub fn at_age(&self, mut age: u64) -> f32 {
        if let Some(start) = &self.start {
            if age < start.duration() {
                return start.sample(age);
            }
            age -= start.duration();
        }
        self.repeat.sample(age % self.repeat.duration())
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Curve(Vec<(u16, f32)>);
impl Curve {
    fn parse(input: &str) -> Option<Self> {
        let mut keys = Vec::new();
        for item in input.split(',') {
            let (t, b) = item.split_once(':')?;
            let tick = t.trim().parse::<u16>().ok()?;
            let brightness = b.trim().parse::<f32>().ok()?;
            if keys.len() >= 32
                || !(0.0..=2.0).contains(&brightness)
                || keys.last().map_or(tick != 0, |(last, _)| tick <= *last)
            {
                return None;
            }
            keys.push((tick, brightness));
        }
        (keys.len() >= 2).then_some(Self(keys))
    }
    #[cfg(any(test, feature = "window"))]
    fn duration(&self) -> u64 {
        u64::from(self.0[self.0.len() - 1].0)
    }
    #[cfg(any(test, feature = "window"))]
    fn sample(&self, t: u64) -> f32 {
        let i = self
            .0
            .partition_point(|(tick, _)| u64::from(*tick) < t)
            .max(1);
        let (a, x) = self.0[i - 1];
        let (b, y) = self.0[i];
        x + (y - x) * (t - u64::from(a)) as f32 / f32::from(b - a)
    }
}

#[test]
fn envelope_uses_the_observed_status_age_and_last_ticks() {
    for bad in ["", "0:1", "0:0,0:2", "1:1,2:2", "0:1,3:NaN", "0:1,2:3"] {
        assert!(Curve::parse(bad).is_none());
    }
    let e = Envelope {
        start: Curve::parse("0:1,6:2"),
        repeat: Curve::parse("0:2,4:0,8:2").unwrap(),
        end: Curve::parse("0:0,4:1"),
    };
    for (age, value) in [
        (0, 1.),
        (3, 1.5),
        (6, 2.),
        (10, 0.),
        (14, 2.),
        (96, 0.),
        (98, 0.5),
        (100, 1.),
    ] {
        assert_eq!(e.sample(100 - age, 100), value);
    }
}
