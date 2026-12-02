// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Public, non-authoritative placement preview data.
use engine_map::CellCoord;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlueprintPreviewError {
    InvalidHouse,
    InvalidEntity,
    NotOwner,
    NotBlueprint,
    NoMap,
    CoordinateOverflow,
    BudgetExceeded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlueprintPreviewCell {
    pub cell: CellCoord,
    pub available: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlueprintPreview {
    pub anchor: CellCoord,
    pub cells: Vec<BlueprintPreviewCell>,
    pub valid: bool,
}
