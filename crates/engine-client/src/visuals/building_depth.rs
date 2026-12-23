// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::sprite::MAX_SPRITE_FRAME_EXTENT;
use crate::{HALF_HEIGHT, HALF_WIDTH};
use engine_assets::{AssetError, shp_file::ShpFile};

pub(super) const FILE: &str = "buildngz.sha";
const DRAW_POINT: [i32; 2] = [198, 446];

/// Local SHP depth in screen-pixel units.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum ShpDepthMode {
    Vertical,
    /// A free-standing bottom-seeded plane, nearest at its top.
    Upright,
    Flat,
    /// Follow the projected ground plane: lower image rows are nearer.
    Ground,
    /// Sample the shared building depth shape relative to the actual footprint.
    Building(Alignment),
    /// Bottom-seeded reverse gradient. Mounted layers also follow the host's surface.
    Mounted(Alignment, i32),
}

impl ShpDepthMode {
    pub(super) fn alignment(self) -> Option<Alignment> {
        match self {
            Self::Building(a) | Self::Mounted(a, _) => Some(a),
            _ => None,
        }
    }
}

/// Footprint offsets are relative to the same cell that anchors the building art.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Alignment {
    pub(super) far_cell: [i32; 2],
    pub(super) point_move: [i32; 2],
    pub(super) use_shape: bool,
}

#[derive(Clone)]
pub(super) struct DepthShape {
    size: [usize; 2],
    offset: [i32; 2],
    deltas: std::sync::Arc<[u8]>,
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
        let mut deltas: Vec<u8> = raw
            .iter()
            .map(|&byte| if byte == 0 { 0 } else { byte.wrapping_sub(65) })
            .collect();
        // Immutable, word-aligned storage is shared by all building materials.
        deltas.resize(count.next_multiple_of(4), 0);
        *pixels_left = remaining;
        Ok(Self {
            size,
            offset: [x, y],
            deltas: deltas.into(),
        })
    }

    fn sample(&self, x: i32, y: i32) -> i32 {
        // Oversize or translated custom art keeps its silhouette beyond the mask.
        if x >= 0 && y >= 0 && (x as usize) < self.size[0] && (y as usize) < self.size[1] {
            i32::from(self.deltas[y as usize * self.size[0] + x as usize] as i8)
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

/// Keep a mounted part on the host surface without making it an occluder.
/// Both rasterizers sample the same signed mask as the SHP primary.
pub(crate) struct Mount {
    pub(super) profile: BuildingDepth,
    pub(super) shape: DepthShape,
    pub(super) bias: i32,
}

impl Mount {
    pub(super) fn at(&self, x: i32, y: i32) -> f32 {
        self.profile.at(&self.shape, x, y) + self.bias as f32
    }

    pub(crate) fn upper(&self, bottom: i32) -> f32 {
        ((self.profile.seed + i32::from(i8::MAX)).max(bottom + 1) + self.bias) as f32
    }

    #[cfg(feature = "window")]
    pub(crate) fn table(&self) -> &std::sync::Arc<[u8]> {
        &self.shape.deltas
    }

    #[cfg(feature = "window")]
    pub(crate) fn descriptor(&self, offset: [i32; 2], address: u32) -> [[i32; 4]; 2] {
        let [width, height] = self.shape.size;
        let [x, y] = self.profile.origin;
        [
            [
                address as i32,
                width as i32,
                height as i32,
                self.profile.seed,
            ],
            [offset[0] - x, offset[1] - y, offset[1], self.bias],
        ]
    }
}

#[cfg(all(test, feature = "window"))]
impl Mount {
    pub(crate) fn fixture() -> Self {
        // Non-word-aligned rows, both signs, and a translated edge.
        Self {
            profile: BuildingDepth {
                origin: [-12, -12],
                seed: 14,
            },
            shape: DepthShape {
                size: [25, 24],
                offset: [0; 2],
                deltas: (0..600).map(|i| (i % 109 - 54) as u8).collect(),
            },
            bias: 3,
        }
    }
}
