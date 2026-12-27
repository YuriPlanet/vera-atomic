// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sort only ordinary icons within a rule priority. Localized strings never
//! decide between different untranslated names. Ordered shortcut grids already
//! have a projection and must keep their own physical slot indices.
use super::*;

#[cfg(feature = "window")]
#[derive(Clone, Debug)]
pub(in crate::sidebar) struct PriceIndex {
    pub index: usize,
    pub ability: AbilityId,
    pub quoted_for: Option<(u64, u32)>,
}

pub(super) fn safe_image(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.contains(['\\', ':'])
        && !name.chars().any(char::is_control)
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

#[derive(Clone, Debug)]
pub(in crate::sidebar) struct Cameos {
    pub missing: Option<String>,
    pub by_name: bool,
    origins: BTreeMap<u32, ToolName>,
}

#[derive(Clone, Debug, Default)]
pub(in crate::sidebar) struct Rank {
    class: u16,
    level: i16,
    origin: Option<ToolName>,
    name: String,
}

impl Cameos {
    pub(super) fn read(settings: &mut Fields, source: &str) -> Result<Self, SidebarError> {
        let error = |line, reason: &str| err(source, "Sidebar", line, reason);
        let missing = settings
            .remove("MissingCameo")
            .map(|(line, name)| {
                if !safe_image(&name)
                    || !name.rsplit_once('.').is_some_and(|(_, ext)| {
                        ext.eq_ignore_ascii_case("shp") || ext.eq_ignore_ascii_case("pcx")
                    })
                {
                    return Err(error(
                        line,
                        "MissingCameo expects a relative SHP or PCX filename",
                    ));
                }
                Ok(name)
            })
            .transpose()?;
        let by_name = match settings.remove("SortByName") {
            None => false,
            Some((_, value)) if value == "yes" => true,
            Some((_, value)) if value == "no" => false,
            Some((line, _)) => return Err(error(line, "SortByName expects yes or no")),
        };
        let mut origins = BTreeMap::new();
        for (field, (line, list)) in settings.extract_if(.., |k, _| k.starts_with("SortOrigin.")) {
            let bad = || {
                error(
                    line,
                    "SortOrigin requires SortByName, a valid group and distinct side IDs",
                )
            };
            let name = ToolName::new(&field["SortOrigin.".len()..])
                .filter(|_| by_name)
                .ok_or_else(bad)?;
            for number in list.split(',') {
                let side = number.trim().parse::<u32>().map_err(|_| bad())?;
                if origins.insert(side, name).is_some() || origins.len() > MAX_ITEMS {
                    return Err(bad());
                }
            }
        }
        Ok(Self {
            missing,
            by_name,
            origins,
        })
    }

    pub(super) fn rank(
        &self,
        fields: &mut Fields,
        source: &str,
        section: &str,
    ) -> Result<Rank, SidebarError> {
        let error = |line, reason: &str| err(source, section, line, reason);
        let mut rank = Rank::default();
        if let Some((line, value)) = fields.remove("SortOrder") {
            let bad = || {
                error(
                    line,
                    "SortOrder requires SortByName and class,level[,origin]",
                )
            };
            let mut parts = value.split(',').map(str::trim);
            rank.class = parts.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
            rank.level = parts.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
            if let Some(origin) = parts.next() {
                rank.origin = Some(
                    ToolName::new(origin)
                        .filter(|o| self.origins.values().any(|s| s == o))
                        .ok_or_else(bad)?,
                );
            }
            if !self.by_name || parts.next().is_some() {
                return Err(bad());
            }
        }
        if let Some((line, name)) = fields.remove("SortName") {
            if !self.by_name
                || name.is_empty()
                || name.chars().count() > MAX_UI_CHARACTERS
                || name.chars().any(char::is_control)
            {
                return Err(error(
                    line,
                    "SortName requires SortByName and a 1..128 character name",
                ));
            }
            rank.name = name;
        } else if self.by_name
            && let Some((_, name)) = fields.get("Label").or_else(|| fields.get("LabelKey"))
        {
            rank.name = name.clone();
        }
        Ok(rank)
    }

    pub(in crate::sidebar) fn compare(
        &self,
        a: &Button,
        b: &Button,
        side: Option<u32>,
        counter: Option<CounterId>,
    ) -> std::cmp::Ordering {
        let group = side.and_then(|side| self.origins.get(&side)).copied();
        let off_side = |button: &Button| group.is_none() || group != button.rank.origin;
        let cost = |button: &Button| {
            button
                .costs
                .iter()
                .find(|(c, ..)| Some(*c) == counter)
                .map_or(0, |(_, _, amount)| *amount)
        };
        off_side(a)
            .cmp(&off_side(b))
            .then_with(|| a.rank.class.cmp(&b.rank.class))
            .then_with(|| a.rank.level.cmp(&b.rank.level))
            .then_with(|| cost(a).cmp(&cost(b)))
            .then_with(|| a.rank.name.cmp(&b.rank.name))
            .then_with(|| a.label.cmp(&b.label))
            .then_with(|| a.rule_button.cmp(&b.rule_button))
    }
}
