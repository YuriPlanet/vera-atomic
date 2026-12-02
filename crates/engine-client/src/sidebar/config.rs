// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bind a presentation-only layout to explicitly named compiled rule IDs.
use engine_schema::{
    AbilityId, CounterId, QueueManagerId, RuleKind, Rules, Scope, Symbols, UiButtonId, UiPanelId,
    ini_text,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};

const MAX_TEXT: usize = 1024 * 1024;
const MAX_ITEMS: usize = 256;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SidebarError {
    pub source: String,
    pub section: String,
    pub line: usize,
    pub message: String,
}
impl SidebarError {
    pub(super) fn runtime(message: &str) -> Self {
        Self {
            source: "sidebar".into(),
            section: String::new(),
            line: 0,
            message: message.into(),
        }
    }
}
impl fmt::Display for SidebarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{} [{}]: {}",
            self.source, self.line, self.section, self.message
        )
    }
}
impl Error for SidebarError {}
fn err(source: &str, section: &str, line: usize, message: impl Into<String>) -> SidebarError {
    SidebarError {
        source: source.into(),
        section: section.into(),
        line,
        message: message.into(),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PanelContext {
    House,
    Entity,
}
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TacticalAbility {
    Deploy,
    Repair,
    Sell,
}
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TacticalTab {
    Structure,
    Defense,
    Infantry,
    Unit,
}
#[derive(Clone, Debug)]
pub(super) struct Panel {
    pub rule: UiPanelId,
    pub context: PanelContext,
    pub label: String,
    pub tactical_tab: Option<TacticalTab>,
}
#[derive(Clone, Copy, Debug)]
pub(super) enum Action {
    RequestAbility(AbilityId),
    PreviewBlueprint(Option<AbilityId>),
}
#[derive(Clone, Debug)]
pub(super) struct Button {
    pub panel: usize,
    pub rule_button: UiButtonId,
    pub label: String,
    pub action: Action,
    pub manager: Option<(QueueManagerId, Scope)>,
    pub tactical_action: Option<TacticalAbility>,
}
impl Button {
    pub fn ability(&self) -> Option<AbilityId> {
        match self.action {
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
    pub(super) width: u32,
    pub(super) tab_height: u32,
    pub(super) columns: u32,
    pub(super) gap: u32,
    pub(super) row_height: u32,
    pub(super) panels: Vec<Panel>,
    pub(super) buttons: Vec<Button>,
    pub(super) resources: Vec<Resource>,
    pub(super) blueprint: Vec<bool>,
    pub(super) mounted_abilities: Vec<Vec<AbilityId>>,
}

type Fields = BTreeMap<String, (usize, String)>;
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
fn remove(fields: &mut Fields, key: &str) -> Option<(usize, String)> {
    fields.remove(key)
}
fn required(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    key: &str,
) -> Result<String, SidebarError> {
    let (at, value) =
        remove(fields, key).ok_or_else(|| err(source, section, line, format!("missing {key}")))?;
    if value.is_empty() {
        return Err(err(source, section, at, format!("empty {key}")));
    }
    Ok(value)
}
fn number(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
    default: u32,
) -> Result<u32, SidebarError> {
    match remove(fields, key) {
        None => Ok(default),
        Some((line, value)) => value
            .parse()
            .map_err(|_| err(source, section, line, format!("invalid {key}"))),
    }
}
fn label(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
) -> Result<String, SidebarError> {
    let value = required(fields, source, section, line, "Label")?;
    if value.chars().count() > 128 {
        return Err(err(source, section, line, "Label exceeds 128 characters"));
    }
    Ok(value)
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
        if text.len() > MAX_TEXT {
            return Err(err(source, "", 0, "sidebar INI exceeds size limit"));
        }
        let mut sections = Sections::new();
        let mut current = None;
        for line in ini_text::lines(text) {
            if line.content.is_empty() {
                continue;
            }
            if line.content.starts_with('[') {
                let name = line
                    .section()
                    .ok_or_else(|| err(source, "", line.number, "invalid section"))?
                    .trim()
                    .to_owned();
                if sections
                    .insert(name.clone(), (line.number, Fields::new()))
                    .is_some()
                {
                    return Err(err(source, &name, line.number, "duplicate section"));
                }
                current = Some(name);
            } else {
                let section = current
                    .as_ref()
                    .ok_or_else(|| err(source, "", line.number, "field outside section"))?;
                let (key, value) = line
                    .pair()
                    .ok_or_else(|| err(source, section, line.number, "expected key=value"))?;
                let key = key.trim();
                if key.is_empty()
                    || sections
                        .get_mut(section)
                        .expect("current section")
                        .1
                        .insert(key.into(), (line.number, value.trim().into()))
                        .is_some()
                {
                    return Err(err(
                        source,
                        section,
                        line.number,
                        format!("empty or duplicate field {key}"),
                    ));
                }
            }
        }
        let (at, mut settings) = sections
            .remove("Sidebar")
            .ok_or_else(|| err(source, "Sidebar", 0, "missing Sidebar section"))?;
        let width = number(&mut settings, source, "Sidebar", "Width", 240)?;
        let tab_height = number(&mut settings, source, "Sidebar", "TabHeight", 28)?;
        let columns = number(&mut settings, source, "Sidebar", "Columns", 2)?;
        let gap = number(&mut settings, source, "Sidebar", "Gap", 4)?;
        let row_height = number(&mut settings, source, "Sidebar", "RowHeight", 40)?;
        no_fields(settings, source, "Sidebar")?;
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
        let mut rule_panels = BTreeSet::new();
        let mut tactical_tabs = BTreeSet::new();
        for (_, section) in panels_raw {
            let (line, mut fields) = sections.remove(&section).expect("indexed panel");
            let local = section.strip_prefix("Panel:").unwrap();
            if local.is_empty() {
                return Err(err(source, &section, line, "empty panel name"));
            }
            let name = required(&mut fields, source, &section, line, "RulePanel")?;
            let rule = UiPanelId(resolve(
                symbols,
                RuleKind::UiPanel,
                &name,
                source,
                &section,
                line,
            )?);
            if !rule_panels.insert(rule) {
                return Err(err(source, &section, line, "duplicate rule panel"));
            }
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
            let tactical_tab = remove(&mut fields, "TacticalTab")
                .map(|(at, value)| {
                    let tab = match value.as_str() {
                        "Structure" => TacticalTab::Structure,
                        "Defense" => TacticalTab::Defense,
                        "Infantry" => TacticalTab::Infantry,
                        "Unit" => TacticalTab::Unit,
                        _ => return Err(err(source, &section, at, "invalid TacticalTab")),
                    };
                    if !tactical_tabs.insert(tab) {
                        return Err(err(source, &section, at, "duplicate TacticalTab"));
                    }
                    Ok(tab)
                })
                .transpose()?;
            let label = label(&mut fields, source, &section, line)?;
            no_fields(fields, source, &section)?;
            panel_names.insert(local.to_owned(), panels.len());
            panels.push(Panel {
                rule,
                context,
                label,
                tactical_tab,
            });
        }
        let mut buttons = Vec::new();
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
                if rule_def.panel != Some(panels[panel].rule) {
                    return Err(err(
                        source,
                        &section,
                        line,
                        "RuleButton panel differs from configured panel",
                    ));
                }
                if !rule_def.on_click_effects.is_empty() {
                    return Err(err(
                        source,
                        &section,
                        line,
                        "RuleButton OnClickEffects are not executable by this sidebar",
                    ));
                }
                let action_name = required(&mut fields, source, &section, line, "Action")?;
                let (action, manager) = match action_name.as_str() {
                    "RequestAbility" => {
                        let name = required(&mut fields, source, &section, line, "Ability")?;
                        let id = symbols.ability(&name).ok_or_else(|| {
                            err(source, &section, line, format!("unknown Ability {name}"))
                        })?;
                        let ability = rules
                            .abilities
                            .get(id.0 as usize)
                            .ok_or_else(|| err(source, &section, line, "invalid Ability ID"))?;
                        if ability.trigger_mode != Some(engine_schema::TriggerMode::Active) {
                            return Err(err(source, &section, line, "Ability must be active"));
                        }
                        let manager = ability
                            .queue_manager
                            .map(|id| {
                                rules
                                    .queue_managers
                                    .get(id.0 as usize)
                                    .map(|def| (id, def.scope.unwrap_or(Scope::Entity)))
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
                        let ability = remove(&mut fields, "Ability")
                            .map(|(_, name)| {
                                let id = symbols.ability(&name).ok_or_else(|| {
                                    err(source, &section, line, format!("unknown Ability {name}"))
                                })?;
                                let def = rules.abilities.get(id.0 as usize).ok_or_else(|| {
                                    err(source, &section, line, "invalid Ability ID")
                                })?;
                            let step = def.cast_steps.first().and_then(|id| rules.cast_steps.get(id.0 as usize));
                                if def.trigger_mode != Some(engine_schema::TriggerMode::Active)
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
                    _ => return Err(err(source, &section, line, "unsupported Action")),
                };
                let tactical_action = remove(&mut fields, "TacticalAction")
                    .map(|(at, value)| {
                        let role = match value.as_str() {
                            "Deploy" => TacticalAbility::Deploy,
                            "Repair" => TacticalAbility::Repair,
                            "Sell" => TacticalAbility::Sell,
                            _ => return Err(err(source, &section, at, "invalid TacticalAction")),
                        };
                        if panels[panel].context != PanelContext::Entity
                            || !matches!(action, Action::RequestAbility(_))
                        {
                            return Err(err(
                                source,
                                &section,
                                at,
                                "TacticalAction requires Entity context and RequestAbility",
                            ));
                        }
                        Ok(role)
                    })
                    .transpose()?;
                let label = label(&mut fields, source, &section, line)?;
                no_fields(fields, source, &section)?;
                buttons.push(Button {
                    panel,
                    rule_button,
                    label,
                    action,
                    manager,
                    tactical_action,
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
                let label = label(&mut fields, source, &section, line)?;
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
        if buttons.len() > MAX_ITEMS || resources.len() > MAX_ITEMS {
            return Err(err(source, "Sidebar", at, "sidebar item limit exceeded"));
        }
        Ok(Self {
            width,
            tab_height,
            columns,
            gap,
            row_height,
            panels,
            buttons,
            resources,
            blueprint: rules
                .templates()
                .iter()
                .map(|entity| entity.blueprint == Some(true))
                .collect(),
            mounted_abilities: rules
                .templates()
                .iter()
                .map(|entity| entity.abilities.clone())
                .collect(),
        })
    }
}
