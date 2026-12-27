// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) struct TipLabels {
    pub enabled: bool,
    pub currency: Option<(usize, String)>,
    delta: Option<String>,
    time: Option<String>,
}

impl TipLabels {
    pub fn read(settings: &mut Fields, source: &str) -> Result<Self, SidebarError> {
        let extended_tips = match settings.remove("ExtendedTips") {
            None => false,
            Some((_, v)) if v == "yes" => true,
            Some((_, v)) if v == "no" => false,
            Some((line, _)) => {
                return Err(err(
                    source,
                    "Sidebar",
                    line,
                    "ExtendedTips expects yes or no",
                ));
            }
        };
        let price_counter = settings.remove("PriceCounter");
        let mut heading = |key| -> Result<Option<String>, SidebarError> {
            let Some((line, label)) = settings.remove(key) else {
                return Ok(None);
            };
            if !extended_tips
                || label.is_empty()
                || label.chars().count() > 32
                || label.chars().any(char::is_control)
            {
                return Err(err(
                    source,
                    "Sidebar",
                    line,
                    "tip heading needs ExtendedTips and 1..32 printable characters",
                ));
            }
            Ok(Some(label))
        };
        let delta_label = heading("DeltaLabel")?;
        let time_label = heading("TimeLabel")?;

        Ok(Self {
            enabled: extended_tips,
            currency: price_counter,
            delta: delta_label,
            time: time_label,
        })
    }

    pub fn details(
        &self,
        source: &str,
        section: &str,
        delta: Option<(usize, String)>,
        output: Option<u32>,
        ticks: Option<i64>,
    ) -> Result<Option<String>, SidebarError> {
        let mut stats = Vec::new();
        if let Some((line, value)) = delta {
            let (Some(label), Some(_), Ok(amount)) = (&self.delta, output, value.parse::<i32>())
            else {
                return Err(err(
                    source,
                    section,
                    line,
                    "DisplayDelta needs a production ability, DeltaLabel and a signed amount",
                ));
            };
            stats.push(format!("{label} {amount:+}"));
        }
        if let Some(label) = &self.time
            && let Some(ticks) = ticks
            && ticks > 0
        {
            let seconds = (ticks as u64).div_ceil(15);
            stats.push(format!("{label} {}:{:02}", seconds / 60, seconds % 60));
        }
        Ok((!stats.is_empty()).then(|| stats.join("  ")))
    }
}
