// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Typed route source compilation and mutually exclusive source validation.

use super::super::error;
use super::super::parse::Reader;
use super::super::typed::{
    DepotSelector, DockDef, RouteCycleDef, RouteCycleSource, RouteStarts, TileResourceId,
};
use crate::CounterId;

pub(super) fn compile(reader: &mut Reader<'_>) -> Option<RouteCycleDef> {
    let s = reader.section;
    if !s.fields.keys().any(|key| key.starts_with("RouteCycle.")) {
        return None;
    }
    let resources: Option<Vec<TileResourceId>> = reader.optional("RouteCycle.Resources");
    let source_filter = reader.optional("RouteCycle.SourceFilter");
    let source_signal = reader.optional("RouteCycle.SourceSignal");
    let counters: Vec<CounterId> = reader.required("RouteCycle.Counters").unwrap_or_default();
    let depot = DepotSelector {
        filter: reader.required("RouteCycle.DepotFilter")?,
        link: reader.optional("RouteCycle.DepotLink"),
        return_empty: reader.optional("RouteCycle.ReturnEmpty").unwrap_or(false),
        recall_tag: reader.optional("RouteCycle.RecallTag"),
    };
    let signal = reader.required("RouteCycle.Signal");
    let period = reader.required("RouteCycle.Period").unwrap_or(0u64);
    let source = match (resources, source_filter, source_signal) {
        (Some(resources), None, None)
            if !resources.is_empty() && resources.len() == counters.len() =>
        {
            Some(RouteCycleSource::TileResources(resources))
        }
        (None, Some(filter), Some(signal)) if counters.len() == 1 => {
            Some(RouteCycleSource::EntityFilter { filter, signal })
        }
        _ => None,
    };
    if source.is_none() || period == 0 {
        reader.errors.push(error(&s.location.source, &s.location.section, s.location.line,
            "RouteCycle requires either nonempty Resources matching Counters or SourceFilter and SourceSignal with one Counter, plus positive Period"));
    }
    let offset = reader.optional("RouteCycle.DockOffset");
    let reverse = reader.optional("RouteCycle.ReverseApproach");
    if reverse.is_some() && offset.is_none() {
        reader.errors.push(error(
            &s.location.source,
            &s.location.section,
            s.location.line,
            "ReverseApproach requires DockOffset",
        ));
    }
    let cycle = RouteCycleDef {
        source: source.unwrap_or_else(|| RouteCycleSource::TileResources(Vec::new())),
        counters,
        depot,
        signal,
        period,
        starts: RouteStarts {
            on_spawn: reader.optional("RouteCycle.AutoStart").unwrap_or(false),
            rescan_after_unload: reader
                .optional("RouteCycle.RescanAfterUnload")
                .unwrap_or(false),
            search_radius: reader.optional("RouteCycle.SearchRadius"),
            on_idle_guard: reader
                .optional("RouteCycle.ResumeOnIdleGuard")
                .unwrap_or(false),
        },
        dock: offset.map(|offset| DockDef { offset, reverse }),
        load_ticks: reader.optional("RouteCycle.LoadTicks").unwrap_or(0),
        unload_ticks: reader.optional("RouteCycle.UnloadTicks").unwrap_or(0),
        continue_radius: reader.optional("RouteCycle.ContinueRadius").unwrap_or(0),
        shared_capacity: reader.optional("RouteCycle.SharedCapacity"),
        return_motion: reader.optional("RouteCycle.ReturnMotion"),
        transfer_range: reader.optional("RouteCycle.TransferRange").unwrap_or(0),
        mix_resources: reader.optional("RouteCycle.MixResources").unwrap_or(false),
    };
    if let Err(message) = cycle.validate_service() {
        reader.errors.push(error(
            &s.location.source,
            &s.location.section,
            s.location.line,
            message,
        ));
    }
    Some(cycle)
}
