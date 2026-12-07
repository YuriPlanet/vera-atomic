// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::Kind;
pub fn kind(s: &str) -> Option<Kind> {
    Some(match s {
        "ValueExpr" => Kind::ValueExpr,
        "Status" => Kind::Status,
        "ElevationModel" => Kind::ElevationModel,
        "Pathfinding" => Kind::Pathfinding,
        "FogOfWar" => Kind::FogOfWar,
        "SurfaceSpan" => Kind::SurfaceSpan,
        "SurfaceLink" => Kind::SurfaceLink,
        "Tag" => Kind::Tag,
        "Counter" => Kind::Counter,
        "Entity" => Kind::Entity,
        "Event" => Kind::Event,
        "Condition" => Kind::Condition,
        "Effect" => Kind::Effect,
        "Ability" => Kind::Ability,
        "Filter" => Kind::Filter,
        "SearchArea" => Kind::SearchArea,
        "WeaponSlot" => Kind::WeaponSlot,
        "UiBinding" => Kind::UiBinding,
        "CastStep" => Kind::CastStep,
        "DataLink" => Kind::DataLink,
        "QueueManager" => Kind::QueueManager,
        "UiButton" => Kind::UiButton,
        "Locomotor" => Kind::Locomotor,
        "UiSlot" => Kind::UiSlot,
        "UiPanel" => Kind::UiPanel,
        "Armor" => Kind::Armor,
        "Warhead" => Kind::Warhead,
        "TileEffect" => Kind::TileEffect,
        "TileResource" => Kind::TileResource,
        "CellPlacement" => Kind::CellPlacement,
        "CellQuery" => Kind::CellQuery,
        _ => return None,
    })
}
