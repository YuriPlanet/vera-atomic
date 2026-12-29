// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Player settings and pack defaults share one parser. Never modify the launcher INI.
use super::{Fields, IniError, boolean, fail, field, finish, integer, tuple};
use crate::ui_canvas::DisplayPreferences;

impl DisplayPreferences {
    pub(super) fn parse(
        mut self,
        source: &str,
        section: &str,
        fields: &mut Fields,
    ) -> Result<Self, IniError> {
        if let Some((line, mode)) = field(fields, "WindowMode") {
            self.borderless = match mode.as_str() {
                "Windowed" => false,
                "Borderless" => true,
                _ => return Err(fail(source, section, line, "invalid WindowMode")),
            };
        }
        if let Some((line, size)) = field(fields, "WindowSize") {
            self.window_size = if size == "Auto" {
                None
            } else {
                let [w, h] = tuple(&size, source, section, line, "WindowSize")?;
                if !(320..=16384).contains(&w) || !(200..=16384).contains(&h) {
                    return Err(fail(source, section, line, "invalid WindowSize"));
                }
                Some([w, h])
            };
        }
        for (key, target) in [
            ("UiScale", &mut self.ui),
            ("FontScale", &mut self.font),
            ("PointerScale", &mut self.pointer),
        ] {
            if let Some((line, raw)) = field(fields, key) {
                *target = if raw == "Auto" {
                    100
                } else {
                    raw.parse::<u16>()
                        .ok()
                        .filter(|n| (50..=200).contains(n))
                        .ok_or_else(|| {
                            fail(
                                source,
                                section,
                                line,
                                format!("invalid {key}, expected Auto or 50..=200"),
                            )
                        })?
                };
            }
        }
        if let Some((line, raw)) = field(fields, "FastForwardViewPercent") {
            self.fast_forward_view_percent = raw
                .parse::<u8>()
                .ok()
                .filter(|v| (1..=100).contains(v))
                .ok_or_else(|| {
                    fail(
                        source,
                        section,
                        line,
                        "FastForwardViewPercent must be in 1..=100",
                    )
                })?;
        }
        self.action_lines = boolean(fields, source, section, "ActionLines", self.action_lines)?;
        self.tooltips = boolean(fields, source, section, "Tooltips", self.tooltips)?;
        self.background_recording = boolean(
            fields,
            source,
            section,
            "BackgroundRecording",
            self.background_recording,
        )?;
        self.vxl_fxaa = boolean(fields, source, section, "VxlFXAA", self.vxl_fxaa)?;
        Ok(self)
    }

    pub fn with_overrides(self, source: &str, text: &str) -> Result<Self, IniError> {
        if text.len() > 4096 {
            return Err(fail(source, "Display", 0, "preference file too large"));
        }
        let Some(section) = crate::ini::sections(source, text, 1)?
            .pop()
            .filter(|s| s.name == "Display")
        else {
            return Err(fail(source, "Display", 0, "expected [Display]"));
        };
        let mut fields = section.fields;
        let result = self.parse(source, "Display", &mut fields)?;
        finish(fields, source, "Display")?;
        Ok(result)
    }

    pub fn encode(&self) -> String {
        let mode = if self.borderless {
            "Borderless"
        } else {
            "Windowed"
        };
        let size = self
            .window_size
            .map_or_else(|| "Auto".to_owned(), |[w, h]| format!("{w},{h}"));
        let aa = if self.vxl_fxaa { "yes" } else { "no" };
        format!(
            "[Display]\nWindowMode={mode}\nWindowSize={size}\nUiScale={}\nFontScale={}\nPointerScale={}\nVxlFXAA={aa}\nFastForwardViewPercent={}\nBackgroundRecording={}\nActionLines={}\nTooltips={}\n",
            self.ui,
            self.font,
            self.pointer,
            self.fast_forward_view_percent,
            if self.background_recording {
                "yes"
            } else {
                "no"
            },
            self.action_lines,
            self.tooltips
        )
    }
}

pub(super) fn world_height(
    fields: &mut Fields,
    source: &str,
    section: &str,
    at: usize,
) -> Result<u16, IniError> {
    let n = integer(fields, source, section, "WorldHeight", 720u16)?;
    if !(200..=8192).contains(&n) {
        return Err(fail(
            source,
            section,
            at,
            "WorldHeight must be in 200..=8192",
        ));
    }
    Ok(n)
}

pub(super) fn parse_outcome(
    fields: &mut Fields,
    images: &super::BTreeMap<String, crate::ui_canvas::ImageSpec>,
    source: &str,
    section: &str,
    line: usize,
) -> Result<Option<crate::ui_canvas::MatchEnd>, IniError> {
    let victory = super::images::image_ref(fields, "VictoryImage", images, source, section)?;
    let defeat = super::images::image_ref(fields, "DefeatImage", images, source, section)?;
    if victory.is_none() && defeat.is_none() {
        return Ok(None);
    }
    let (Some(victory), Some(defeat)) = (victory, defeat) else {
        return Err(fail(
            source,
            section,
            line,
            "VictoryImage and DefeatImage must be supplied together",
        ));
    };
    let ticks = integer(fields, source, section, "EndDelayTicks", 90u32)?;
    if !(1..=9000).contains(&ticks) {
        return Err(fail(source, section, line, "invalid EndDelayTicks"));
    }
    let victory_label = super::value(fields, "VictoryLabel", "Victory");
    let defeat_label = super::value(fields, "DefeatLabel", "Defeat");
    if victory_label.is_empty() || defeat_label.is_empty() {
        return Err(fail(source, section, line, "empty match result label"));
    }
    Ok(Some(crate::ui_canvas::MatchEnd {
        victory,
        defeat,
        ticks,
        victory_label,
        defeat_label,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn personal_display_roundtrips_without_replacing_unrelated_defaults() {
        let base = DisplayPreferences::default();
        let first = base
            .with_overrides(
                "p",
                "[Display]\nWindowMode=Borderless\nWindowSize=1920,1080\nFontScale=160\nVxlFXAA=yes\nBackgroundRecording=no",
            )
            .unwrap();
        assert_eq!(first.window_size, Some([1920, 1080]));
        assert!(base.background_recording && !first.background_recording);
        assert!(first.borderless && first.vxl_fxaa && !base.vxl_fxaa);
        assert_eq!([first.ui, first.font, first.pointer], [100, 160, 100]);
        assert_eq!(base.with_overrides("p", &first.encode()).unwrap(), first);
        let next = first
            .with_overrides(
                "p",
                "[Display]\nPointerScale=200\nFontScale=Auto\nWindowMode=Windowed",
            )
            .unwrap();
        assert_eq!([next.ui, next.font, next.pointer], [100, 100, 200]);
        assert_eq!(next.window_size, first.window_size);
        for invalid in [
            "WindowSize=1280,0",
            "WindowSize=20000,400",
            "UiScale=0",
            "PointerScale=201",
            "FontScale=-50",
            "WindowMode=Exclusive",
            "VxlFXAA=maybe",
            "BackgroundRecording=maybe",
            "WorldHeight=720",
        ] {
            assert!(
                base.with_overrides("p", &format!("[Display]\n{invalid}"))
                    .is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn fast_forward_view_share_is_checked_and_round_trips() {
        let base = DisplayPreferences::default();
        assert_eq!(base.fast_forward_view_percent, 100);
        for value in [0, 1, 20, 100, 101, 256] {
            let result = base.with_overrides(
                "test",
                &format!("[Display]\nFastForwardViewPercent={value}"),
            );
            assert_eq!(result.is_ok(), (1..=100).contains(&value));
            if let Ok(config) = result {
                assert_eq!(config.fast_forward_view_percent as i32, value);
                assert_eq!(
                    base.with_overrides("encoded", &config.encode()).unwrap(),
                    config
                );
            }
        }
    }
}
