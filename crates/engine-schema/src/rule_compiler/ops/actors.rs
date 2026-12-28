// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Parse for ActorSelector {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        Ok(match s.trim() {
            "Self" => Self::Self_,
            "Target" => Self::Target,
            "TargetCell" => Self::TargetCell,
            "PreviousCell" => Self::PreviousCell,
            "Actor" => Self::Actor,
            "OwnerHouse" => Self::OwnerHouse,
            "CasterHouse" => Self::CasterHouse,
            "SourceHouse" => Self::SourceHouse,
            "OwnerAlliance" => Self::OwnerAlliance,
            "OwnerSide" => Self::OwnerSide,
            "Global" => Self::Global,
            "PreviousOwner" => Self::PreviousOwner,
            "NewOwner" => Self::NewOwner,
            "TargetGroup" => Self::TargetGroup,
            "Child" => Self::Child,
            "Source" => Self::Source,
            _ => return Err(format!("invalid actor {s}")),
        })
    }
}

impl Parse for NoticeAudience {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "AnchorOwner" => Ok(Self::AnchorOwner),
            "CasterHouse" => Ok(Self::CasterHouse),
            "Observed" => Ok(Self::Observed),
            _ => Err(format!("invalid notice audience {s}")),
        }
    }
}
