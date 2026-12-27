// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    collections::{BTreeMap, VecDeque},
    path::Path,
};

use crate::{
    Camera, geometry::Geometry, session::SessionHost, sidebar::SidebarDraw,
    sidebar_render::append_sidebar,
};
use engine_render_proto::{
    Handle,
    inspection::{TraceRecord, TraceSubject},
};
use engine_schema::{Condition, EventKind, RuleKind, RuleSymbol, Symbols, ValueInput};
use engine_sim::{RuleTraceEvent as Event, TraceRuleOutcome, TraceWeaponOutcome};

const HISTORY: usize = 4_096;
const PAGE: usize = 12;

#[derive(Default)]
pub(super) struct Inspector {
    history: VecDeque<TraceRecord<Event>>,
    dropped: usize,
    selected: Option<Handle>,
    offset: usize,
    symbol_slots: BTreeMap<(RuleKind, u32), usize>,
}

impl Inspector {
    fn new(symbols: &Symbols) -> Self {
        let mut inspector = Self::default();
        inspector.update_symbols(symbols);
        inspector
    }

    pub(super) fn update_symbols(&mut self, symbols: &Symbols) {
        self.symbol_slots = symbols
            .iter()
            .enumerate()
            .filter(|(_, symbol)| !symbol.private_to_preset_pack)
            .map(|(index, symbol)| ((symbol.kind, symbol.id), index))
            .collect();
    }

    #[cfg(test)]
    fn lookup<'a>(&'a self, symbols: &'a Symbols) -> IndexedSymbols<'a> {
        IndexedSymbols {
            entries: symbols.iter().as_slice(),
            slots: &self.symbol_slots,
        }
    }

    pub(super) fn observe(&mut self, host: &SessionHost) {
        let (dropped, records) = host.inspection_trace();
        self.dropped = self.dropped.saturating_add(dropped);
        let expired = (self.history.len() + records.len()).saturating_sub(HISTORY);
        self.history.drain(..expired);
        self.history.extend(records);
    }

    pub(super) fn page(&mut self, older: bool) {
        self.offset = if older {
            self.offset.saturating_add(1).min(HISTORY)
        } else {
            self.offset.saturating_sub(1)
        };
    }

    pub(super) fn append(
        &mut self,
        geometry: &mut Geometry<'_>,
        camera: &Camera,
        host: &SessionHost,
        selected: Option<Handle>,
    ) {
        if self.selected != selected {
            self.offset = 0;
            self.selected = selected;
        }
        let mut lines = Vec::new();
        let symbols = host.symbols();
        let symbols = IndexedSymbols {
            entries: symbols.iter().as_slice(),
            slots: &self.symbol_slots,
        };
        let scope = if let Some(entity) = selected.and_then(|handle| host.inspect_entity(handle)) {
            lines.push(format!(
                "{} | H{} | #{:X}",
                label(symbols, RuleKind::Entity, entity.template),
                entity.house,
                entity.entity.0
            ));
            let tags = entity
                .tags
                .into_iter()
                .map(|id| name(symbols, RuleKind::Tag, id))
                .collect::<Vec<_>>();
            lines.push(format!("Tags {}", tags.join(", ")));
            let counters = entity
                .counters
                .into_iter()
                .map(|(id, value)| format!("{}={value}", label(symbols, RuleKind::Counter, id)))
                .collect::<Vec<_>>();
            lines.push(format!("Counters {}", counters.join(", ")));
            let statuses = entity
                .statuses
                .into_iter()
                .map(|id| label(symbols, RuleKind::Status, id))
                .collect::<Vec<_>>();
            lines.push(format!(
                "Active status {}",
                if statuses.is_empty() {
                    "-".into()
                } else {
                    statuses.join(", ")
                }
            ));
            for group in entity.modifiers_q32.chunks(4) {
                let factors = group
                    .iter()
                    .map(|&(kind, factor)| {
                        format!("{kind:?} x{:.2}", factor as f64 / (1_u64 << 32) as f64)
                    })
                    .collect::<Vec<_>>();
                lines.push(factors.join("  "));
            }
            if let Some(record) = self.history.iter().rev().find(|record| {
                record.subject == Some(TraceSubject::Entity(entity.entity))
                    && matches!(
                        record.event,
                        Event::Weapon { .. } | Event::WeaponDiagnostic(_)
                    )
            }) {
                lines.push(format!("Last weapon check | {}", describe(symbols, record)));
            }
            Some((entity.entity, entity.house))
        } else {
            lines.push("Global and faction events | Select an entity to inspect it".into());
            None
        };
        let events = self.history.iter().rev().filter(|record| {
            let relevant = match scope {
                Some((entity, house)) => {
                    record.subject == Some(TraceSubject::Entity(entity))
                        || record.subject == Some(TraceSubject::House(house))
                        || record.source == Some(entity)
                        || record.target == Some(entity)
                }
                None => !matches!(record.subject, Some(TraceSubject::Entity(_))),
            };
            (relevant || matches!(record.event, Event::Budget(_)))
                && !matches!(
                    record.event,
                    Event::Weapon {
                        outcome: TraceWeaponOutcome::Cooling
                            | TraceWeaponOutcome::Disabled
                            | TraceWeaponOutcome::NoTarget
                            | TraceWeaponOutcome::SelectCondition(_),
                        ..
                    }
                )
        });
        self.offset = self.offset.min(events.clone().count().saturating_sub(1));
        lines.push(format!(
            "Recent events | Page Up/Down | {} dropped",
            self.dropped
        ));
        lines.extend(
            events
                .skip(self.offset)
                .take(PAGE)
                .map(|record| describe(symbols, record)),
        );
        append_lines(
            geometry,
            camera,
            "RULE INSPECTOR | ALT+F3 CLOSE",
            lines,
            false,
        );
    }
}

#[derive(Clone, Copy)]
struct IndexedSymbols<'a> {
    entries: &'a [RuleSymbol],
    slots: &'a BTreeMap<(RuleKind, u32), usize>,
}

impl<'a> IndexedSymbols<'a> {
    fn get(self, kind: RuleKind, id: u32) -> Option<&'a RuleSymbol> {
        self.entries.get(*self.slots.get(&(kind, id))?)
    }
}

fn name(symbols: IndexedSymbols<'_>, kind: RuleKind, id: u32) -> String {
    symbols
        .get(kind, id)
        .map_or_else(|| format!("{kind:?}#{id}"), |symbol| symbol.name.clone())
}

fn label(symbols: IndexedSymbols<'_>, kind: RuleKind, id: u32) -> String {
    symbols.get(kind, id).map_or_else(
        || format!("{kind:?}#{id}"),
        |symbol| {
            let location = &symbol.location;
            if location.source.is_empty() || location.section.is_empty() || location.line == 0 {
                return format!("{kind:?}:{}#{id}", symbol.name);
            }
            let file = Path::new(&location.source)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(&location.source);
            format!("[{}] {file}:{}", location.section, location.line)
        },
    )
}

fn condition(symbols: IndexedSymbols<'_>, condition: Condition) -> String {
    let value = |value| match value {
        ValueInput::Integer(value) => value.to_string(),
        ValueInput::Counter(actor, id) => {
            format!("{actor:?} {}", label(symbols, RuleKind::Counter, id.0))
        }
        ValueInput::Expr(id) => label(symbols, RuleKind::ValueExpr, id.0),
    };
    match condition {
        Condition::Ref(id) => label(symbols, RuleKind::Condition, id.0),
        Condition::HasTag {
            actor,
            tag,
            present,
        } => format!(
            "{actor:?} {}={present}",
            name(symbols, RuleKind::Tag, tag.0)
        ),
        Condition::OwnerHasEntityWithTag(tag) => format!(
            "Owner requires entity tagged {}",
            name(symbols, RuleKind::Tag, tag.0)
        ),
        Condition::TriggeredTimesGte(actor, id, count) => format!(
            "{actor:?} {} triggered >= {count}",
            label(symbols, RuleKind::Event, id.0)
        ),
        Condition::CompareValue {
            left,
            right,
            comparison,
        } => format!("{} {comparison:?} {}", value(left), value(right)),
        other => format!("{other:?}"),
    }
}

fn describe(symbols: IndexedSymbols<'_>, record: &TraceRecord<Event>) -> String {
    let resolve = |kind, id| label(symbols, kind, id);
    let ability = |id: Option<engine_schema::AbilityId>| {
        id.map_or_else(String::new, |id| resolve(RuleKind::Ability, id.0))
    };
    let message = match record.event {
        Event::WatchReceipt {
            rule,
            house,
            stage,
            operation,
        } => {
            let id = operation.map_or_else(String::new, |n| format!(" | operation {n}"));
            format!(
                "{} {stage:?} | house {}{id}",
                resolve(RuleKind::Event, rule.0),
                house.0
            )
        }
        Event::Bucket { trigger, depth } => {
            let trigger = match trigger {
                Some(EventKind::CounterChanged(id)) => {
                    format!("Counter changed {}", resolve(RuleKind::Counter, id.0))
                }
                Some(EventKind::HouseTagChanged(tag, edge)) => {
                    format!("House tag {edge:?} {}", name(symbols, RuleKind::Tag, tag.0))
                }
                Some(EventKind::CustomSignal(id)) => {
                    format!("Signal {}", resolve(RuleKind::Event, id.0))
                }
                Some(EventKind::Watch(spec)) => format!("Watch {:?} {:?}", spec.scope, spec.edge),
                Some(EventKind::Receipt(origin, stage)) => {
                    format!("Receipt {} {stage:?}", resolve(RuleKind::Event, origin.0))
                }
                Some(trigger) => format!("{trigger:?}"),
                None => "Effect or status pulse".into(),
            };
            format!("{trigger} | depth {depth}")
        }
        Event::Rule {
            rule,
            order,
            outcome,
        } => {
            let order = order.map_or_else(String::new, |order| format!(" order {order}"));
            let outcome = match outcome {
                TraceRuleOutcome::Matched => "matched".into(),
                TraceRuleOutcome::False(op) => {
                    format!("condition false | {}", condition(symbols, op))
                }
                TraceRuleOutcome::Budget(op) => {
                    format!("condition budget exhausted | {}", condition(symbols, op))
                }
            };
            format!("{}{order} {outcome}", resolve(RuleKind::Event, rule.0))
        }
        Event::DamageStage {
            order,
            before,
            after,
            absorbed,
        } => format!("Damage order {order} | {before} > {after} | absorbed {absorbed}"),
        Event::DamageRollback => "Damage rewrite rolled back".into(),
        Event::BucketRejected { rule, kind } => format!(
            "Bucket rejected {kind:?} {}",
            rule.map_or_else(String::new, |id| resolve(RuleKind::Event, id.0))
        ),
        Event::Status {
            status,
            change,
            validator,
            pulse,
        } => format!(
            "Status {change:?} {} {}",
            resolve(RuleKind::Status, status.0),
            pulse
                .map(|id| resolve(RuleKind::Event, id.0))
                .or_else(|| validator.map(|id| resolve(RuleKind::Condition, id.0)))
                .unwrap_or_default()
        ),
        Event::ProductionDiagnostic { ability: id, kind } => {
            format!("Production {kind:?} {}", ability(id))
        }
        Event::AbilityDiagnostic { ability: id, kind } => {
            format!("Ability {kind:?} {}", ability(id))
        }
        Event::FieldUpdate {
            field,
            remaining,
            sample,
            ..
        } => format!(
            "Field {} | remaining {remaining} | sample {sample}",
            resolve(RuleKind::CellField, field.0)
        ),
        Event::WeaponDiagnostic(kind) => format!("Weapon {kind:?}"),
        Event::Weapon {
            ability: id,
            outcome,
        } => {
            let reason = match outcome {
                TraceWeaponOutcome::Disabled => "Disabled".into(),
                TraceWeaponOutcome::Cooling => "Cooling down".into(),
                TraceWeaponOutcome::NoTarget => "No eligible target".into(),
                TraceWeaponOutcome::SourceChanged => "Shooter no longer valid".into(),
                TraceWeaponOutcome::TargetChanged => "Target disappeared or changed faction".into(),
                TraceWeaponOutcome::FrameFused => "Frame event budget exhausted".into(),
                TraceWeaponOutcome::Fired => "Fired".into(),
                TraceWeaponOutcome::Rejected => "Shot rejected".into(),
                TraceWeaponOutcome::SelectCondition(op) => {
                    format!("Selection failed | {}", condition(symbols, op))
                }
            };
            format!("{} {reason}", ability(id))
        }
        Event::Budget(kind) => format!("Budget exhausted {kind:?}"),
        Event::Request { ability: id, .. } => format!("Request {}", ability(Some(id))),
        Event::Stage {
            cast,
            stage,
            ability: id,
            ..
        } => format!("Cast {} stage {stage} {}", cast.0, ability(Some(id))),
        Event::Select {
            cast,
            stage,
            attempt,
            target,
            ..
        } => format!(
            "Cast {} stage {stage} attempt {attempt} selected {target:?}",
            cast.0
        ),
        Event::Captured { cast, dx, dy, .. } => format!("Cast {} captured at ({dx},{dy})", cast.0),
        Event::Outcome {
            cast,
            stage,
            outcome,
        } => format!("Cast {} stage {stage} {outcome:?}", cast.0),
        Event::Cancel { cast, .. } => format!("Cast {} cancelled", cast.0),
    };
    let scope = match record.subject {
        Some(TraceSubject::House(id)) => format!(" H{id}"),
        Some(TraceSubject::Alliance(id)) => format!(" Alliance {id}"),
        Some(TraceSubject::Side(id)) => format!(" Side {id}"),
        Some(TraceSubject::Global) => " Global".into(),
        _ => String::new(),
    };
    let bucket = record
        .bucket
        .map_or_else(String::new, |id| format!("/B{id}"));
    format!("F{}{bucket}{scope} {message}", record.frame)
}

pub(super) fn append_lines(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    title: &str,
    lines: impl IntoIterator<Item = impl AsRef<str>>,
    error: bool,
) {
    let width = (camera.size[0] - 24.0).min(840.0);
    let scale = if width >= 700.0 && camera.size[1] >= 450.0 {
        2
    } else {
        1
    };
    let pixel = scale as f32;
    let step = pixel * 9.0;
    let columns = ((width - 20.0) / (6.0 * pixel)) as usize;
    let rows = ((camera.size[1] - 42.0) / step) as usize;
    if columns < 8 || rows == 0 {
        return;
    }
    let mut draws = vec![SidebarDraw::Rect {
        rect: [12.0, 12.0, width + 12.0, 28.0 + step],
        color: [0.025, 0.04, 0.065, 0.97],
    }];
    let heading = if error {
        [1.0, 0.52, 0.42, 1.0]
    } else {
        [0.42, 0.83, 1.0, 1.0]
    };
    for (index, text) in std::iter::once(title.to_owned())
        .chain(lines.into_iter().flat_map(|line| {
            let mut rest = line.as_ref();
            let mut wrapped = Vec::new();
            while wrapped.len() < rows
                && let Some((end, _)) = rest.char_indices().nth(columns)
            {
                let end = rest[..end]
                    .rfind(' ')
                    .filter(|&space| space != 0)
                    .unwrap_or(end);
                wrapped.push(rest[..end].to_owned());
                rest = rest[end..].trim_start();
            }
            wrapped.push(rest.to_owned());
            wrapped
        }))
        .take(rows)
        .enumerate()
    {
        let color = if index == 0 {
            heading
        } else {
            [0.88, 0.92, 0.97, 1.0]
        };
        draws.push(SidebarDraw::Text {
            origin: [22.0, 20.0 + index as f32 * step],
            text,
            color,
            scale,
        });
    }
    let bottom = 28.0 + pixel * 7.0 + (draws.len() - 2) as f32 * step;
    if let SidebarDraw::Rect { rect, .. } = &mut draws[0] {
        rect[3] = bottom;
    }
    append_sidebar(geometry, camera, &draws);
}

impl super::App {
    pub(super) fn toggle_inspector(&mut self) {
        self.inspector = self
            .inspector
            .is_none()
            .then(|| Inspector::new(self.session.host.symbols()));
        self.session
            .host
            .set_inspection_enabled(self.inspector.is_some());
    }

    pub(super) fn reset_inspector(&mut self) {
        if let Some(inspector) = &mut self.inspector {
            *inspector = Inspector::new(self.session.host.symbols());
            self.session.host.set_inspection_enabled(true);
        }
    }
}

#[cfg(test)]
mod tests;
