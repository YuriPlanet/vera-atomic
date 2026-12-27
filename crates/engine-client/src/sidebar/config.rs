// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bind a presentation-only layout to explicitly named compiled rule IDs.
mod cameos;
mod condition;
mod selection;
mod tips;
use super::UiPanelId;
use super::strings::{MAX_UI_CHARACTERS, StringTable, valid_key};
pub use crate::ini::IniError as SidebarError;
use crate::ini::{self, Fields, Section, diagnostic as err, number, required};
use engine_schema::{
    AbilityId, CounterId, QueueManagerId, RuleKind, Rules, Scope, StatusId, Symbols, UiButtonId,
};
#[cfg(feature = "window")]
pub(crate) use selection::MAX_SELECTORS;
pub use selection::{SelectionPredicate, SelectionPreferences, SelectionRules};
use std::collections::{BTreeMap, BTreeSet};

const MAX_TEXT: usize = 1024 * 1024;
const MAX_ITEMS: usize = 256;

pub(super) fn runtime_error(message: &str) -> SidebarError {
    err("sidebar", "", 0, message)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PanelContext {
    House,
    Entity,
}
use super::{TacticalAbility, ToolName};
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TacticalTab {
    Structure,
    Defense,
    Infantry,
    Unit,
}
#[derive(Clone, Debug)]
pub(super) struct Panel {
    pub id: UiPanelId,
    pub name: String,
    pub context: PanelContext,
    pub label: String,
    pub tactical_tab: Option<TacticalTab>,
    pub require_items: bool,
}
#[derive(Clone, Copy, Debug)]
pub(super) enum Action {
    Unavailable,
    RequestAbility(AbilityId),
    PreviewBlueprint(Option<AbilityId>),
}
#[derive(Clone, Debug)]
pub(super) struct Button {
    pub panel: usize,
    pub rule_button: UiButtonId,
    pub rank: cameos::Rank,
    pub label: String,
    pub cameo: Option<String>,
    pub alt_cameo: Option<(String, StatusId)>,
    pub action: Action,
    pub manager: Option<(QueueManagerId, Scope)>,
    pub tactical_action: Option<TacticalAbility>,
    pub output: Option<u32>,
    pub costs: Vec<(CounterId, String, i64)>,
    pub production_stats: Option<String>,
    pub conditions: Vec<String>,
    pub note: Option<String>,
    pub timer_status: Option<StatusId>,
}
impl Button {
    pub fn ability(&self) -> Option<AbilityId> {
        match self.action {
            Action::Unavailable => None,
            Action::RequestAbility(id) => Some(id),
            Action::PreviewBlueprint(id) => id,
        }
    }
    pub fn house_manager(&self) -> Option<QueueManagerId> {
        self.manager
            .and_then(|(id, scope)| (scope == Scope::House).then_some(id))
    }
}
#[derive(Clone, Debug)]
pub(super) struct Resource {
    pub counter: CounterId,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct SidebarConfig {
    pub(super) cameos: cameos::Cameos,
    #[cfg(feature = "window")]
    pub(super) variable_prices: BTreeMap<UiButtonId, cameos::PriceIndex>,
    pub(super) selection: SelectionRules,
    pub(super) strings: StringTable,
    pub(super) font: Option<std::path::PathBuf>,
    pub(super) extended_tips: bool,
    pub(super) price_counter: Option<CounterId>,
    pub(super) width: u32,
    pub(super) tab_height: u32,
    pub(super) columns: u32,
    pub(super) gap: u32,
    pub(super) row_height: u32,
    pub(super) panels: Vec<Panel>,
    pub(super) buttons: Vec<Button>,
    pub(super) resources: Vec<Resource>,
    pub(super) power_meter: Option<super::power_meter::PowerMeterConfig>,
    pub(super) blueprint: Vec<bool>,
    pub(super) mounted_abilities: Vec<Vec<AbilityId>>,
    pub(super) tools: BTreeMap<ToolName, usize>,
    /// Indices into buttons, filtered once per template at compile/reload time.
    #[cfg(feature = "window")]
    pub(super) tactical_buttons: Vec<Vec<usize>>,
}

type Sections = BTreeMap<String, (usize, Fields)>;

// Follow only same-bucket references and Set children. Sequence runs later.
fn has_immediate_placement(rules: &Rules, effects: &[engine_schema::EffectOp]) -> bool {
    use engine_schema::{ActorSelector, DestinationSelector, EffectOp};
    let mut stack = effects.to_vec();
    let mut seen = vec![false; rules.effects.len()];
    while let Some(op) = stack.pop() {
        match op {
            EffectOp::PlaceBlueprintAt(
                ActorSelector::Self_ | ActorSelector::Source,
                DestinationSelector::TargetCell,
            ) => {
                return true;
            }
            EffectOp::Ref(id) => {
                let Some(visited) = seen.get_mut(id.0 as usize) else {
                    continue;
                };
                if *visited {
                    continue;
                }
                *visited = true;
                let Some(def) = rules.effects.get(id.0 as usize) else {
                    continue;
                };
                if !def.sequence.is_empty() {
                    continue;
                }
                if let Some(op) = def.op {
                    stack.push(op);
                }
                stack.extend(def.set.iter().copied().map(EffectOp::Ref));
            }
            _ => {}
        }
    }
    false
}
fn label(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    strings: &StringTable,
) -> Result<String, SidebarError> {
    let fallback = fields
        .remove("Label")
        .map(|(at, value)| {
            if value.is_empty() {
                Err(err(source, section, at, "empty Label"))
            } else if value.chars().count() > MAX_UI_CHARACTERS
                || value.chars().any(char::is_control)
            {
                Err(err(
                    source,
                    section,
                    at,
                    "Label must be one line of at most 128 characters",
                ))
            } else {
                Ok(value)
            }
        })
        .transpose()?;
    if let Some((at, key)) = fields.remove("LabelKey") {
        if !valid_key(&key) {
            return Err(err(source, section, at, "invalid LabelKey"));
        }
        return Ok(strings
            .text(&key, fallback.as_deref().unwrap_or(&key))
            .to_owned());
    }
    fallback.ok_or_else(|| err(source, section, line, "missing Label or LabelKey"))
}
fn resolve(
    symbols: &Symbols,
    kind: RuleKind,
    name: &str,
    source: &str,
    section: &str,
    line: usize,
) -> Result<u32, SidebarError> {
    symbols
        .iter()
        .find(|symbol| symbol.kind == kind && symbol.name == name)
        .map(|symbol| symbol.id)
        .ok_or_else(|| err(source, section, line, format!("unknown {kind:?} {name}")))
}
fn no_fields(fields: Fields, source: &str, section: &str) -> Result<(), SidebarError> {
    if let Some((key, (line, _))) = fields.into_iter().next() {
        Err(err(source, section, line, format!("unknown field {key}")))
    } else {
        Ok(())
    }
}

impl SidebarConfig {
    pub fn compile(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
    ) -> Result<Self, SidebarError> {
        Self::compile_with_strings(source, text, rules, symbols, &StringTable::default())
    }

    pub fn compile_with_strings(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
        strings: &StringTable,
    ) -> Result<Self, SidebarError> {
        if text.len() > MAX_TEXT {
            return Err(err(source, "", 0, "sidebar INI exceeds size limit"));
        }
        let mut sections: Sections = ini::sections(source, text, usize::MAX)?
            .into_iter()
            .map(|Section { name, line, fields }| (name, (line, fields)))
            .collect();
        let (at, mut settings) = sections
            .remove("Sidebar")
            .ok_or_else(|| err(source, "Sidebar", 0, "missing Sidebar section"))?;
        let cameos = cameos::Cameos::read(&mut settings, source)?;
        let tips = tips::TipLabels::read(&mut settings, source)?;
        let width = number(&mut settings, source, "Sidebar", "Width", 240)?;
        let tab_height = number(&mut settings, source, "Sidebar", "TabHeight", 28)?;
        let columns = number(&mut settings, source, "Sidebar", "Columns", 2)?;
        let gap = number(&mut settings, source, "Sidebar", "Gap", 4)?;
        let row_height = number(&mut settings, source, "Sidebar", "RowHeight", 40)?;
        let font = settings
            .remove("Font")
            .map(|(line, value)| {
                let path = std::path::Path::new(&value);
                if value.is_empty()
                    || path
                        .components()
                        .any(|part| !matches!(part, std::path::Component::Normal(_)))
                {
                    return Err(err(
                        source,
                        "Sidebar",
                        line,
                        "Font must be a relative path without parent components",
                    ));
                }
                Ok(std::path::Path::new(source)
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new(""))
                    .join(path))
            })
            .transpose()?;
        no_fields(settings, source, "Sidebar")?;
        let power_meter = sections
            .remove("PowerMeter")
            .map(|(line, mut fields)| {
                let has_offline = fields.contains_key("OfflineCounter");
                let mut counter = |key| -> Result<CounterId, SidebarError> {
                    let name = required(&mut fields, source, "PowerMeter", line, key)?;
                    let id = symbols.counter(&name).ok_or_else(|| {
                        err(
                            source,
                            "PowerMeter",
                            line,
                            format!("unknown Counter {name}"),
                        )
                    })?;
                    if rules
                        .counters()
                        .get(id.0 as usize)
                        .is_none_or(|def| def.scope != Scope::House)
                    {
                        return Err(err(
                            source,
                            "PowerMeter",
                            line,
                            format!("{key} must use House scope"),
                        ));
                    }
                    Ok(id)
                };
                let supply = counter("SupplyCounter")?;
                let demand = counter("DemandCounter")?;
                let offline = has_offline.then(|| counter("OfflineCounter")).transpose()?;
                no_fields(fields, source, "PowerMeter")?;
                Ok(super::power_meter::PowerMeterConfig {
                    supply,
                    demand,
                    offline,
                })
            })
            .transpose()?;
        if !(100..=1024).contains(&width)
            || !(16..=128).contains(&tab_height)
            || !(1..=8).contains(&columns)
            || gap > 32
            || !(24..=128).contains(&row_height)
            || gap * (columns + 1) >= width
        {
            return Err(err(source, "Sidebar", at, "invalid layout dimensions"));
        }
        let mut panels_raw: Vec<_> = sections
            .iter()
            .filter(|(name, _)| name.starts_with("Panel:"))
            .map(|(name, (line, _))| (*line, name.clone()))
            .collect();
        panels_raw.sort_unstable();
        if panels_raw.is_empty() || panels_raw.len() > MAX_ITEMS {
            return Err(err(source, "Sidebar", at, "expected 1..=256 panels"));
        }
        let mut panels = Vec::with_capacity(panels_raw.len());
        let mut panel_names = BTreeMap::new();
        let mut sorted_names: Vec<_> = panels_raw.iter().map(|(_, name)| name.clone()).collect();
        sorted_names.sort_unstable();
        let mut tactical_tabs = BTreeSet::new();
        for (_, section) in panels_raw {
            let (line, mut fields) = sections.remove(&section).expect("indexed panel");
            let local = section.strip_prefix("Panel:").unwrap();
            if local.is_empty() {
                return Err(err(source, &section, line, "empty panel name"));
            }
            let id = UiPanelId(sorted_names.binary_search(&section).expect("indexed panel") as u32);
            let context = match required(&mut fields, source, &section, line, "Context")?.as_str() {
                "House" => PanelContext::House,
                "Entity" => PanelContext::Entity,
                _ => {
                    return Err(err(
                        source,
                        &section,
                        line,
                        "Context must be House or Entity",
                    ));
                }
            };
            let tactical_tab = fields
                .remove("TacticalTab")
                .map(|(at, value)| {
                    let tab = match value.as_str() {
                        "Structure" => TacticalTab::Structure,
                        "Defense" => TacticalTab::Defense,
                        "Infantry" => TacticalTab::Infantry,
                        "Unit" => TacticalTab::Unit,
                        _ => {
                            return Err(err(source, &section, at, "invalid TacticalTab"));
                        }
                    };
                    if !tactical_tabs.insert(tab) {
                        return Err(err(source, &section, at, "duplicate TacticalTab"));
                    }
                    Ok(tab)
                })
                .transpose()?;
            let require_items = match fields.remove("RequireItems") {
                None => false,
                Some((_, value))
                    if value.eq_ignore_ascii_case("yes")
                        || value.eq_ignore_ascii_case("true")
                        || value == "1" =>
                {
                    true
                }
                Some((_, value))
                    if value.eq_ignore_ascii_case("no")
                        || value.eq_ignore_ascii_case("false")
                        || value == "0" =>
                {
                    false
                }
                Some((at, _)) => {
                    return Err(err(source, &section, at, "RequireItems must be yes or no"));
                }
            };
            if require_items && (context != PanelContext::House || tactical_tab.is_none()) {
                return Err(err(
                    source,
                    &section,
                    line,
                    "RequireItems requires House context and TacticalTab",
                ));
            }
            let label = label(&mut fields, source, &section, line, strings)?;
            no_fields(fields, source, &section)?;
            panel_names.insert(local.to_owned(), panels.len());
            panels.push(Panel {
                id,
                name: local.to_owned(),
                context,
                label,
                tactical_tab,
                require_items,
            });
        }
        let selection = sections.remove("Selection");
        let mut buttons = Vec::new();
        let mut tools = BTreeMap::new();
        let mut resources = Vec::new();
        let mut seen_buttons = BTreeSet::new();
        let mut seen_counters = BTreeSet::new();
        for (section, (line, mut fields)) in sections {
            if section.starts_with("Button:") {
                let panel_name = required(&mut fields, source, &section, line, "Panel")?;
                let panel = *panel_names.get(&panel_name).ok_or_else(|| {
                    err(
                        source,
                        &section,
                        line,
                        format!("unknown panel {panel_name}"),
                    )
                })?;
                let rule_name = required(&mut fields, source, &section, line, "RuleButton")?;
                let rule_button = UiButtonId(resolve(
                    symbols,
                    RuleKind::UiButton,
                    &rule_name,
                    source,
                    &section,
                    line,
                )?);
                if !seen_buttons.insert(rule_button) {
                    return Err(err(source, &section, line, "duplicate RuleButton"));
                }
                let rule_def = rules
                    .ui_buttons
                    .get(rule_button.0 as usize)
                    .ok_or_else(|| err(source, &section, line, "invalid RuleButton ID"))?;
                let action_name = required(&mut fields, source, &section, line, "Action")?;
                let (action, manager) = match action_name.as_str() {
                    "Unavailable" => {
                        if !fields.contains_key("Note") && !fields.contains_key("NoteKey") {
                            return Err(err(
                                source,
                                &section,
                                line,
                                "Unavailable requires Note or NoteKey",
                            ));
                        }
                        (Action::Unavailable, None)
                    }
                    "RequestAbility" => {
                        let name = required(&mut fields, source, &section, line, "Ability")?;
                        let id = symbols.ability(&name).ok_or_else(|| {
                            err(source, &section, line, format!("unknown Ability {name}"))
                        })?;
                        let ability = rules
                            .abilities
                            .get(id.0 as usize)
                            .ok_or_else(|| err(source, &section, line, "invalid Ability ID"))?;
                        if !ability
                            .activation
                            .triggers
                            .is_some_and(engine_schema::TriggerMode::allows_active)
                        {
                            return Err(err(source, &section, line, "Ability must be active"));
                        }
                        let manager = ability
                            .queue_manager
                            .map(|id| {
                                rules
                                    .queue_managers
                                    .get(id.0 as usize)
                                    .map(|def| (id, def.scope))
                                    .ok_or_else(|| {
                                        err(source, &section, line, "invalid queue manager")
                                    })
                            })
                            .transpose()?;
                        if panels[panel].context == PanelContext::House
                            && manager.is_some_and(|(_, scope)| scope == Scope::Entity)
                        {
                            return Err(err(
                                source,
                                &section,
                                line,
                                "House context cannot use an Entity-scope queue",
                            ));
                        }
                        (Action::RequestAbility(id), manager)
                    }
                    "PreviewBlueprint" => {
                        if panels[panel].context != PanelContext::Entity {
                            return Err(err(
                                source,
                                &section,
                                line,
                                "PreviewBlueprint requires Entity context",
                            ));
                        }
                        let ability = fields.remove("Ability")
                            .map(|(_, name)| {
                                let id = symbols.ability(&name).ok_or_else(|| {
                                    err(source, &section, line, format!("unknown Ability {name}"))
                                })?;
                                let def = rules.abilities.get(id.0 as usize).ok_or_else(|| {
                                    err(source, &section, line, "invalid Ability ID")
                                })?;
                            let step = def.cast_steps.first().and_then(|id| rules.cast_steps.get(id.0 as usize));
                                if !def.activation.triggers.is_some_and(engine_schema::TriggerMode::allows_active)
                                || step.is_none_or(|step| step.input != Some(engine_schema::CastInput::Cell)
                                    || !has_immediate_placement(rules, &step.effects))
                                {
                                    return Err(err(
                                        source,
                                        &section,
                                        line,
                                    "PreviewBlueprint Ability requires immediate placement in its first Cell step",
                                    ));
                                }
                                Ok(id)
                            })
                            .transpose()?;
                        (Action::PreviewBlueprint(ability), None)
                    }
                    _ => {
                        return Err(err(source, &section, line, "unsupported Action"));
                    }
                };
                let tactical_action = TacticalAbility::read(
                    &mut fields,
                    source,
                    &section,
                    panels[panel].context,
                    &action,
                    rules,
                )?;
                if let Some(TacticalAbility::PickSelf(name)) = tactical_action {
                    tools.insert(name, buttons.len());
                }
                let timer_status = fields
                    .remove("TimerStatus")
                    .map(|(at, name)| {
                        resolve(symbols, RuleKind::Status, &name, source, &section, at)
                            .map(StatusId)
                    })
                    .transpose()?;
                let cameo = fields.remove("Cameo").map(|(_, value)| value);
                let alt_cameo = match (fields.remove("AltCameo"), fields.remove("AltCameoStatus")) {
                    (Some((_, file)), Some((at, name))) => Some((
                        file,
                        StatusId(resolve(
                            symbols,
                            RuleKind::Status,
                            &name,
                            source,
                            &section,
                            at,
                        )?),
                    )),
                    (None, None) => None,
                    _ => {
                        return Err(err(
                            source,
                            &section,
                            line,
                            "AltCameo requires AltCameoStatus",
                        ));
                    }
                };
                if cameo
                    .iter()
                    .chain(alt_cameo.iter().map(|(f, _)| f))
                    .any(|value| !cameos::safe_image(value))
                {
                    return Err(err(source, &section, line, "invalid Cameo asset name"));
                }
                let rank = cameos.rank(&mut fields, source, &section)?;
                let label = label(&mut fields, source, &section, line, strings)?;
                let mut note_fields = Fields::new();
                for (from, to) in [("Note", "Label"), ("NoteKey", "LabelKey")] {
                    if let Some(field) = fields.remove(from) {
                        note_fields.insert(to.to_owned(), field);
                    }
                }
                let note = (!note_fields.is_empty())
                    .then(|| self::label(&mut note_fields, source, &section, line, strings))
                    .transpose()?;
                let delta = fields.remove("DisplayDelta");
                no_fields(fields, source, &section)?;
                let ability_def = match action {
                    Action::RequestAbility(id) | Action::PreviewBlueprint(Some(id)) => {
                        rules.abilities.get(id.0 as usize)
                    }
                    Action::Unavailable | Action::PreviewBlueprint(None) => None,
                };
                let output = ability_def
                    .and_then(|def| def.produce_entity)
                    .map(|id| id.0);
                let production_stats = tips.details(
                    source,
                    &section,
                    delta,
                    output,
                    ability_def
                        .filter(|_| manager.is_some())
                        .and_then(|def| def.charge_time),
                )?;
                let costs = ability_def
                    .into_iter()
                    .flat_map(|def| def.costs())
                    .map(|cost| {
                        let name = symbols
                            .iter()
                            .find(|entry| {
                                entry.kind == RuleKind::Counter && entry.id == cost.counter.0
                            })
                            .map_or_else(|| "COST".to_owned(), |entry| entry.name.clone());
                        (cost.counter, name, cost.amount)
                    })
                    .collect();
                let conditions = rule_def
                    .visible_conditions
                    .iter()
                    .chain(&rule_def.enabled_conditions)
                    .chain(
                        ability_def
                            .into_iter()
                            .flat_map(|def| &def.start_conditions),
                    )
                    .map(|item| condition::describe(symbols, item))
                    .collect();
                buttons.push(Button {
                    panel,
                    rule_button,
                    rank,
                    label,
                    cameo,
                    alt_cameo,
                    action,
                    manager,
                    tactical_action,
                    output,
                    costs,
                    production_stats,
                    conditions,
                    note,
                    timer_status,
                });
            } else if section.starts_with("Resource:") {
                let name = required(&mut fields, source, &section, line, "Counter")?;
                let counter = symbols.counter(&name).ok_or_else(|| {
                    err(source, &section, line, format!("unknown Counter {name}"))
                })?;
                if rules
                    .counters()
                    .get(counter.0 as usize)
                    .is_none_or(|def| def.scope != Scope::House)
                {
                    return Err(err(
                        source,
                        &section,
                        line,
                        "resource Counter must use House scope",
                    ));
                }
                if !seen_counters.insert(counter) {
                    return Err(err(source, &section, line, "duplicate resource Counter"));
                }
                let label = label(&mut fields, source, &section, line, strings)?;
                no_fields(fields, source, &section)?;
                resources.push(Resource { counter, label });
            } else {
                return Err(err(
                    source,
                    &section,
                    line,
                    "expected Panel, Button or Resource section",
                ));
            }
        }
        if let Some(meter) = power_meter {
            seen_counters.extend([meter.supply, meter.demand]);
            seen_counters.extend(meter.offline);
        }
        if buttons.len() > MAX_ITEMS || seen_counters.len() > MAX_ITEMS {
            return Err(err(source, "Sidebar", at, "sidebar item limit exceeded"));
        }
        #[cfg(feature = "window")]
        let tactical_buttons = {
            let bindings: Vec<_> = buttons
                .iter()
                .enumerate()
                .filter(|(_, b)| b.tactical_action.is_some())
                .filter_map(|(index, b)| Some((index, b.ability()?)))
                .collect();
            rules
                .templates()
                .iter()
                .map(|template| {
                    bindings
                        .iter()
                        .filter_map(|(index, id)| template.abilities.contains(id).then_some(*index))
                        .collect()
                })
                .collect()
        };
        let extended_tips = tips.enabled;
        let price_counter = tips
            .currency
            .map(|(line, name)| {
                symbols
                    .counter(&name)
                    .filter(|id| extended_tips && seen_counters.contains(id))
                    .ok_or_else(|| {
                        err(
                            source,
                            "Sidebar",
                            line,
                            "PriceCounter requires ExtendedTips and a listed resource",
                        )
                    })
            })
            .transpose()?;
        Ok(Self {
            cameos,
            #[cfg(feature = "window")]
            variable_prices: buttons
                .iter()
                .enumerate()
                .filter_map(|(index, button)| {
                    let id = button.ability()?;
                    rules.abilities[id.0 as usize].cost_scale()?;
                    Some((
                        button.rule_button,
                        cameos::PriceIndex {
                            index,
                            ability: id,
                            quoted_for: None,
                        },
                    ))
                })
                .collect(),
            selection: SelectionRules::read(selection, source, symbols, rules, &buttons, strings)?,
            #[cfg(feature = "window")]
            tactical_buttons,
            strings: strings.clone(),
            font,
            extended_tips,
            price_counter,
            width,
            tab_height,
            columns,
            gap,
            row_height,
            panels,
            buttons,
            tools,
            resources,
            power_meter,
            blueprint: rules
                .templates()
                .iter()
                .map(|entity| entity.blueprint)
                .collect(),
            mounted_abilities: rules
                .templates()
                .iter()
                .map(|entity| entity.abilities.clone())
                .collect(),
        })
    }
}
