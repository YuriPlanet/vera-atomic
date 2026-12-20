// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Typed, bounded local cell queries and explicit cell selectors.

use super::LandTypeMask;
use super::cell_placement::CellPlacementOrder;
use super::parse::{Index, Parse, Reader, call};
use super::typed::{ActorSelector, TileResourceId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellSelector {
    Actor(ActorSelector),
    TargetCell,
}

impl Parse for CellSelector {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        if s.trim() == "TargetCell" {
            Ok(Self::TargetCell)
        } else {
            Ok(Self::Actor(ActorSelector::parse(s, index)?))
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellQueryShape {
    Square,
    Circle,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellBlockFilter {
    Any,
    Yes,
    No,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellOccupancyFilter {
    Any,
    Empty,
    Occupied,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellResourceFilter {
    Any,
    Empty,
    PresentAny,
    Absent(TileResourceId),
    Present(TileResourceId),
}

macro_rules! parse_enum {
    ($name:ty { $($value:literal => $variant:path),+ $(,)? }) => {
        impl Parse for $name {
            fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
                match s.trim() {
                    $($value => Ok($variant),)+
                    _ => Err(format!("invalid {} {s}", stringify!($name))),
                }
            }
        }
    };
}
parse_enum!(CellQueryShape { "Square" => CellQueryShape::Square, "Circle" => CellQueryShape::Circle });
parse_enum!(CellBlockFilter { "Any" => CellBlockFilter::Any, "Yes" => CellBlockFilter::Yes, "No" => CellBlockFilter::No });
parse_enum!(CellOccupancyFilter { "Any" => CellOccupancyFilter::Any, "Empty" => CellOccupancyFilter::Empty, "Occupied" => CellOccupancyFilter::Occupied });

impl Parse for CellResourceFilter {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        match (name, args.as_slice()) {
            ("Any", []) => Ok(Self::Any),
            ("Empty", []) => Ok(Self::Empty),
            ("Absent", [id]) => Ok(Self::Absent(TileResourceId::parse(id, index)?)),
            ("PresentAny", []) => Ok(Self::PresentAny),
            ("Present", [id]) => Ok(Self::Present(TileResourceId::parse(id, index)?)),
            _ => Err(format!("invalid resource filter {s}")),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellSite {
    pub template: crate::TemplateId,
    pub radius: u16,
    pub keep_within: u16,
    pub min_gain: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellQueryDef {
    pub site: Option<CellSite>,
    pub radius: u16,
    pub shape: CellQueryShape,
    pub include_center: bool,
    pub land_types: LandTypeMask,
    pub blocked: CellBlockFilter,
    pub occupancy: CellOccupancyFilter,
    pub resource_filter: CellResourceFilter,
    pub max_candidates: u32,
    pub max_targets: u16,
    pub order: CellPlacementOrder,
    pub seed: u64,
}

impl CellQueryDef {
    pub fn valid_site(&self) -> bool {
        self.site.is_none_or(|site| {
            (1..=8).contains(&site.radius)
                && site.keep_within < self.radius
                && site.min_gain < self.radius
                && self.max_targets == 1
                && self.order == CellPlacementOrder::RowMajor
                && matches!(
                    self.resource_filter,
                    CellResourceFilter::Present(_) | CellResourceFilter::PresentAny
                )
        })
    }
}

pub(super) fn compile(r: &mut Reader<'_>) -> CellQueryDef {
    let radius = r.required::<u16>("Radius").unwrap_or(0);
    let max_candidates = r.required::<u32>("MaxCandidates").unwrap_or(0);
    let max_targets = r.required::<u16>("MaxTargets").unwrap_or(0);
    for (key, valid, message) in [
        ("Radius", radius <= 64, "Radius must be between 0 and 64"),
        (
            "MaxCandidates",
            (1..=65_536).contains(&max_candidates),
            "MaxCandidates must be between 1 and 65536",
        ),
        (
            "MaxTargets",
            (1..=256).contains(&max_targets),
            "MaxTargets must be between 1 and 256",
        ),
    ] {
        if !valid && let Some(field) = r.section.fields.get(key) {
            r.report(field, message);
        }
    }
    let site = r.optional("Site.Template").map(|template| CellSite {
        template,
        radius: r.required("Site.Radius").unwrap_or(0),
        keep_within: r.optional("Site.KeepWithin").unwrap_or(0),
        min_gain: r.optional("Site.MinGain").unwrap_or(0),
    });
    let query = CellQueryDef {
        site,
        radius,
        shape: r.required("Shape").unwrap_or(CellQueryShape::Square),
        include_center: r.required("IncludeCenter").unwrap_or(false),
        land_types: r.required("LandTypes").unwrap_or_default(),
        blocked: r.required("Blocked").unwrap_or(CellBlockFilter::Any),
        occupancy: r.required("Occupancy").unwrap_or(CellOccupancyFilter::Any),
        resource_filter: r
            .required("ResourceFilter")
            .unwrap_or(CellResourceFilter::Any),
        max_candidates,
        max_targets,
        order: r.required("Order").unwrap_or(CellPlacementOrder::RowMajor),
        seed: r.required("Seed").unwrap_or(0),
    };
    if query.order == CellPlacementOrder::NearSubject
        && let Some(field) = r.section.fields.get("Order")
    {
        r.report(field, "NearSubject belongs to CellPlacement");
    }
    if !query.valid_site()
        && let Some(field) = r.section.fields.get("Site.Template")
    {
        r.report(field, "Site needs Present or PresentAny, RowMajor, MaxTargets=1, Site.Radius=1..8 and thresholds smaller than Radius");
    }
    query
}
