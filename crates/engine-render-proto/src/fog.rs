// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Immutable observer-local map visibility, independent of simulation types.
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FogMode {
    ShroudOnly,
    FogOnly,
    ShroudAndFog,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum FogCell {
    Unexplored = 0,
    Fog = 1,
    Visible = 2,
}

/// A row-major grid, one byte per cell; clones share immutable storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FogView {
    pub observer: u32,
    /// Current diplomatic alliance, independent of vision-sharing settings.
    pub allied_houses: u32,
    pub mode: FogMode,
    pub min: [i32; 2],
    pub width: u32,
    pub height: u32,
    pub cells: Arc<[u8]>,
}

impl FogView {
    /// Coordinates outside the grid and malformed entries fail closed.
    pub fn get(&self, x: i32, y: i32) -> FogCell {
        let x = i64::from(x) - i64::from(self.min[0]);
        let y = i64::from(y) - i64::from(self.min[1]);
        if x < 0 || y < 0 || x >= i64::from(self.width) || y >= i64::from(self.height) {
            return FogCell::Unexplored;
        }
        let index = (y as usize)
            .checked_mul(self.width as usize)
            .and_then(|v| v.checked_add(x as usize));
        match index.and_then(|index| self.cells.get(index)).copied() {
            Some(1) => FogCell::Fog,
            Some(2) => FogCell::Visible,
            _ => FogCell::Unexplored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid_is_bounded_and_clones_share_storage() {
        let packet = crate::RenderFramePacket::default();
        assert!(packet.radar_enabled && packet.observer.is_none() && packet.fog.is_none());
        let view = FogView {
            observer: 2,
            allied_houses: 4,
            mode: FogMode::ShroudAndFog,
            min: [-2, 3],
            width: 2,
            height: 2,
            cells: vec![0, 1, 2, 8].into(),
        };
        assert_eq!(view.get(-2, 3), FogCell::Unexplored);
        assert_eq!(view.get(-1, 3), FogCell::Fog);
        assert_eq!(view.get(-2, 4), FogCell::Visible);
        assert_eq!(view.get(-1, 4), FogCell::Unexplored);
        assert_eq!(view.get(i32::MAX, i32::MIN), FogCell::Unexplored);
        assert!(Arc::ptr_eq(&view.cells, &view.clone().cells));
    }
}
