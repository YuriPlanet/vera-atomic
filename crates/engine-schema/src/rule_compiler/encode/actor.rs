// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{ActorSelector, Encode};

impl Encode for ActorSelector {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Self_ => variant!(out, 0),
            Self::Target => variant!(out, 1),
            Self::TargetCell => variant!(out, 14),
            Self::FootprintCenter => variant!(out, 15),
            Self::Actor => variant!(out, 2),
            Self::OwnerHouse => variant!(out, 3),
            Self::TargetGroup => variant!(out, 4),
            Self::PreviousCell => variant!(out, 16),
            Self::Child => variant!(out, 5),
            Self::Source => variant!(out, 6),
            Self::OwnerAlliance => variant!(out, 8),
            Self::OwnerSide => variant!(out, 9),
            Self::Global => variant!(out, 10),
            Self::CasterHouse => variant!(out, 11),
            Self::PreviousOwner => variant!(out, 12),
            Self::NewOwner => variant!(out, 13),
            Self::SourceHouse => variant!(out, 17),
        }
    }
}
