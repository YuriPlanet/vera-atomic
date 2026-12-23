// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CastStepDef {
    pub admission: StepAdmission,
    pub input: Option<CastInput>,
    pub capture: CapturePlan,
    /// Automatic selection area; independent of the area captured afterwards.
    pub auto_search_area: Option<SearchAreaId>,
    /// Defaults to Self when an automatic search area is configured.
    pub auto_search_origin: Option<AutoSearchOrigin>,
    pub target_filter: Option<FilterId>,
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
    ApproachAdjacent,
    KnownTerrain(LandTypeMask, u8),
}

impl CastStepDef {
    pub fn approach_adjacent(&self) -> bool {
        self.admission == StepAdmission::ApproachAdjacent
    }

    pub(crate) fn valid_point_binding(&self, previous: Option<CastInput>) -> bool {
        self.effects.iter().all(|op| match op {
            EffectOp::SearchArea(ActorSelector::PreviousCell, ..) => {
                previous == Some(CastInput::Cell)
                    && matches!(self.capture, CapturePlan::Previous(_))
                    && self.input == Some(CastInput::Cell)
            }
            EffectOp::Relocate(actor, destination, RelocationMode::Available) => {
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
