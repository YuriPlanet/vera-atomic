// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl ConfigFiles {
    #[cfg(test)]
    pub fn visual_config(
        &self,
        rules: &Rules,
        symbols: &Symbols,
    ) -> Result<Option<VisualConfig>, crate::ini::IniError> {
        self.visuals
            .as_ref()
            .map(|file| VisualConfig::compile(&file.name, &file.text, rules, symbols))
            .transpose()
    }

    pub fn visual_config_for_theater(
        &self,
        rules: &Rules,
        symbols: &Symbols,
        theater: Option<&str>,
        sidebar: Option<&WindowSidebar>,
    ) -> Result<Option<VisualConfig>, crate::ini::IniError> {
        self.visual_config_for_map(rules, symbols, theater, None, sidebar)
    }
    pub fn visual_config_for_map(
        &self,
        rules: &Rules,
        symbols: &Symbols,
        theater: Option<&str>,
        biomes: Option<&engine_map::theater::Biomes>,
        sidebar: Option<&WindowSidebar>,
    ) -> Result<Option<VisualConfig>, crate::ini::IniError> {
        self.visuals
            .as_ref()
            .map(|file| {
                let mut config = if let Some((name, zones)) = theater.zip(biomes) {
                    VisualConfig::compile_for_map(
                        &file.name, &file.text, rules, symbols, name, zones,
                    )
                } else {
                    VisualConfig::compile_for_theater(
                        &file.name, &file.text, rules, symbols, theater,
                    )
                }
                .map_err(|error| self.locate_asset_error(error, theater))?;
                config.validate_bodies(symbols)?;
                if let Some(style) = &mut config.tactical {
                    style.localize(&self.string_table()?);
                    if let Some(sidebar) = sidebar {
                        style.inherit_products(sidebar.product_labels());
                    }
                }
                Ok(config)
            })
            .transpose()
    }
}

#[test]
fn tactical_names_inherit_localized_production_labels_unless_overridden() {
    let compiled = engine_schema::compile_ini(
        "rules",
        r"
[Entity:Factory]
Abilities=Create
[Entity:Clone]
[QueueManager:Q]
ExitOffsets=Offset(1,0)
[Ability:Create]
TriggerMode=Active
QueueManager=Q
ChargeTime=1
ProduceEntity=Clone
[UiButton:Create]
",
    )
    .unwrap();
    let file = |text: &str| {
        Some(IniFile {
            name: "fixture".into(),
            text: text.into(),
        })
    };
    let mut files = ConfigFiles {
        sidebar: file(
            "[Sidebar]\n[Panel:P]\nContext=Entity\nLabel=Production\n[Button:B]\nPanel=P\nRuleButton=Create\nAbility=Create\nAction=RequestAbility\nLabel=Heavy Grizzly\n",
        ),
        visuals: file("[TacticalFeedback]\nMessage.Ready=Ready\nMessage.Lost=Lost\n"),
        ..Default::default()
    };
    let check = |files: &ConfigFiles, expected: &str| {
        let sidebar = files
            .sidebar(&compiled.rules, &compiled.symbols, None)
            .unwrap();
        let config = files
            .visual_config_for_theater(&compiled.rules, &compiled.symbols, None, sidebar.as_ref())
            .unwrap()
            .unwrap();
        let id = compiled.symbols.template("Clone").unwrap().0;
        assert_eq!(config.tactical.unwrap().label(id), Some(expected));
    };
    check(&files, "Heavy Grizzly");
    files
        .sidebar
        .as_mut()
        .unwrap()
        .text
        .push_str("LabelKey=Name:Clone\n");
    files.strings = file("[Strings]\nName:Clone=Localized\n");
    check(&files, "Localized");
    files
        .visuals
        .as_mut()
        .unwrap()
        .text
        .push_str("Name.Clone=Override\n");
    check(&files, "Override");
}
