// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::sprite::MAX_SPRITE_FRAME_EXTENT;
use crate::{HALF_HEIGHT, HALF_WIDTH};
use engine_assets::{AssetError, shp_file::ShpFile};

pub(super) const FILE: &str = "buildngz.sha";
const DRAW_POINT: [i32; 2] = [198, 446];

/// Footprint offsets are relative to the same cell that anchors the building art.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Alignment {
    pub(super) far_cell: [i32; 2],
    pub(super) point_move: [i32; 2],
    pub(super) use_shape: bool,
}

pub(super) struct DepthShape {
    size: [usize; 2],
    offset: [i32; 2],
    deltas: Box<[i8]>,
}

impl DepthShape {
    pub(super) fn decode(bytes: &[u8], pixels_left: &mut usize) -> Result<Self, AssetError> {
        let invalid = |detail: &str| AssetError::ParseError {
            format: "BUILDNGZ".into(),
            detail: detail.into(),
        };
        let [x, y, width, height] = ShpFile::frame_bounds_from_bytes(bytes, 0)?;
        if [width, height]
            .into_iter()
            .any(|side| side <= 0 || side as u32 > MAX_SPRITE_FRAME_EXTENT)
        {
            return Err(invalid("depth frame has unsupported dimensions"));
        }
        let size = [width as usize, height as usize];
        let count = size[0] * size[1];
        let remaining = pixels_left
            .checked_sub(count)
            .ok_or_else(|| invalid("decoded depth pixels exceed the presentation budget"))?;
        // The SHA payload is a depth surface in an SHP container. Read its raw
        // bytes and preserve signed depth, including the negative half of the mask.
        let raw = ShpFile::encoded_frame_data(bytes, 0)?
            .get(..count)
            .ok_or_else(|| invalid("truncated depth frame"))?;
        let deltas = raw
            .iter()
            .map(|&byte| {
                if byte == 0 {
                    0
                } else {
                    byte.wrapping_sub(65) as i8
                }
            })
            .collect();
        *pixels_left = remaining;
        Ok(Self {
            size,
            offset: [x, y],
            deltas,
        })
    }

    fn sample(&self, x: i32, y: i32) -> i32 {
        // Oversize or translated custom art keeps its silhouette beyond the mask.
        if x >= 0 && y >= 0 && (x as usize) < self.size[0] && (y as usize) < self.size[1] {
            i32::from(self.deltas[y as usize * self.size[0] + x as usize])
        } else {
            0
        }
    }
}

/// Stable reference for the body and all attached layers using the shape.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct BuildingDepth {
    origin: [i32; 2],
    seed: i32,
}

impl BuildingDepth {
    pub(super) fn new(
        alignment: Alignment,
        shape: &DepthShape,
        body: &ShpFile,
        anchor: [i32; 2],
    ) -> Option<Self> {
        let frame = body
            .frames
            .iter()
            .find(|frame| frame.frame_width > 0 && frame.frame_height > 0)?;
        let [x, y] = alignment.far_cell;
        let far_corner = [(x - y) * HALF_WIDTH as i32, (x + y) * HALF_HEIGHT as i32];
        let center = [i32::from(body.width / 2), i32::from(body.height / 2)];
        // Keep the common origin unshifted. A replacement body may select
        // its own mask alignment while sharing the original footprint and seed.
        let origin = std::array::from_fn(|axis| {
            center[axis] - anchor[axis] + far_corner[axis] - DRAW_POINT[axis] - shape.offset[axis]
        });
        // The first nonempty body frame fixes the seed across animation layouts
        // and independently cropped attachments.
        let bottom = i32::from(frame.frame_y as i16) + i32::from(frame.frame_height);
        Some(Self {
            origin,
            seed: bottom - anchor[1] + 1,
        })
    }

    pub(super) fn shifted(mut self, [x, y]: [i32; 2]) -> Self {
        self.origin[0] -= x;
        self.origin[1] -= y;
        self
    }

    pub(super) fn at(self, shape: &DepthShape, x: i32, y: i32) -> f32 {
        // The mask orders faces against other objects. Cropped attachments
        // and forward corners must still clear the ground at their own row.
        (self.seed + shape.sample(x - self.origin[0], y - self.origin[1])).max(y + 1) as f32
    }
}
