// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CastStepDef {
    pub admission: StepAdmission,
    /// Permit the first entity input to be selected by a world click.
    pub context: bool,
    pub input: Option<CastInput>,
    pub capture: CapturePlan,
    /// Automatic selection area; independent of the area captured afterwards.
    pub auto_search_area: Option<SearchAreaId>,
    /// Defaults to Self when an automatic search area is configured.
    pub auto_search_origin: Option<AutoSearchOrigin>,
    pub target_filter: Option<FilterId>,
    /// Additional observer-relative admission, checked again at commitment.
    pub require_visible_status: Option<StatusId>,
    pub effects: Vec<EffectOp>,
}

/// Capture is sampled on the step carrying the declaration.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CapturePlan {
    #[default]
    None,
    Selected(SearchAreaId),
    Previous(SearchAreaId),
}
impl CapturePlan {
    pub fn area(self) -> Option<SearchAreaId> {
        match self {
            Self::None => None,
            Self::Selected(id) | Self::Previous(id) => Some(id),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StepAdmission {
    #[default]
    Direct,
    Adjacent,
    Enter,
    Service,
    KnownTerrain(LandTypeMask, u8),
}

impl StepAdmission {
    pub fn requires_approach(self) -> bool {
        matches!(self, Self::Adjacent | Self::Enter | Self::Service)
    }
}

impl CastStepDef {
    pub(crate) fn valid_point_binding(&self, previous: Option<CastInput>) -> bool {
        self.effects.iter().all(|op| match op {
            EffectOp::SearchArea(ActorSelector::PreviousCell, ..) => {
                previous == Some(CastInput::Cell)
                    && matches!(self.capture, CapturePlan::Previous(_))
                    && self.input == Some(CastInput::Cell)
            }
            EffectOp::Relocate(actor, destination, mode) if *mode != RelocationMode::Atomic => {
                self.capture.area().is_some()
                    && self.input == Some(CastInput::Cell)
                    && *actor == ActorSelector::TargetGroup
                    && *destination == DestinationSelector::TargetCell
            }
            _ => true,
        })
    }

    pub fn requires_previous(&self) -> bool {
        matches!(self.capture, CapturePlan::Previous(_))
            || self.auto_search_origin == Some(AutoSearchOrigin::Previous)
    }
}
