// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

//! Parser for RA2 .vxl voxel model files.
//!
//! VXL files contain 3D voxel geometry for vehicles and aircraft. Each model
//! has one or more limbs (e.g., body + turret), each stored as a sparse
//! column-based voxel grid. Voxels carry a palette color index and a
//! normal index for lighting.
//!
//! ## File structure
//! - 32-byte file header (magic, palette_count, limb_count, tailer_count, body_size)
//! - Variable-length palette section (palette_count × 770 bytes;
//!   each page = 1 prefix byte + 768 RGB + 1 suffix byte)
//! - Section headers (28 bytes × limb_count): limb names
//! - Body data (sparse column voxels for each limb)
//! - Section tailers (92 bytes × tailer_count): bounds, size, scale, normals mode
//!
//! See `vxl_decode` for the column-based span decoding logic.
//!
//! ## Dependency rules
//! - Part of assets/ — no dependencies on game modules.

// Outside data reaches this module: it refuses bad input, never panics.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::indexing_slicing
    )
)]

use crate::error::AssetError;
use crate::util::read_helpers::{read_f32_le, read_u32_le};
use crate::vxl_decode;

/// Expected magic string at the start of every VXL file.
const VXL_MAGIC: &[u8; 16] = b"Voxel Animation\0";

/// File header size in bytes: magic(16) + palette_count(4) + limb_count(4)
/// + tailer_count(4) + body_size(4).
const VXL_FILE_HEADER_SIZE: usize = 32;

/// One palette page on disk: 1 prefix byte + 768 RGB + 1 suffix byte.
const VXL_PALETTE_PAGE_SIZE: usize = 770;

/// Per-limb section header size in bytes (name + 3 u32 fields).
const SECTION_HEADER_SIZE: usize = 28;

/// Per-limb section tailer size in bytes (offsets + scale + matrix + bounds + size + mode).
const SECTION_TAILER_SIZE: usize = 92;

/// A single voxel within a limb's 3D grid.
#[derive(Debug, Clone, Copy)]
pub struct VxlVoxel {
    /// X position in the limb's grid (0..size_x).
    pub x: u8,
    /// Y position in the limb's grid (0..size_y).
    pub y: u8,
    /// Z position (height) in the limb's grid (0..size_z).
    pub z: u8,
    /// Source palette index. Native rasterization writes the VPL result even
    /// when it is zero; the later surface blitter treats result zero as empty.
    pub color_index: u8,
    /// Normal table index for per-voxel lighting direction.
    pub normal_index: u8,
}

/// A single limb/section of a VXL model (e.g., body, turret, barrel).
#[derive(Debug)]
pub struct VxlLimb {
    /// Limb name from the section header (null-terminated, up to 16 chars).
    pub name: String,
    /// Literal scale factor. Native 5F823E applies limb zero's value across
    /// the whole HVA animation, including other sections' translations.
    pub scale: f32,
    /// Axis-aligned bounding box: [min_x, min_y, min_z, max_x, max_y, max_z].
    pub bounds: [f32; 6],
    /// Tailer matrix (3×4, row-major, 12 floats), retained as source data.
    /// Ordinary native 706ED0 bypasses it when no HVA is present; legacy
    /// preview/shadow preparation has its separately documented behavior.
    pub transform: [f32; 12],
    /// Grid width in voxels.
    pub size_x: u8,
    /// Grid depth in voxels.
    pub size_y: u8,
    /// Grid height in voxels.
    pub size_z: u8,
    /// Normal table selector (2 = TiberianSun/36, 4 = RedAlert2/245).
    pub normals_mode: u8,
    /// All non-empty voxels in this limb.
    pub voxels: Vec<VxlVoxel>,
    /// Literal native span encoding. Reverse traversal consumes the end table
    /// and duplicate-count bytes; packed XY skip arithmetic also depends on
    /// the original run boundaries. A dense voxel list cannot preserve these.
    /// Manually constructed diagnostic models may omit the native encoding.
    pub native_spans: Option<VxlNativeSpans>,
}

/// The body allocation is shared by every limb. Offsets retain the native
/// file relationship without exposing relocated process pointers.
#[derive(Debug, Clone)]
pub struct VxlNativeSpans {
    pub body: std::sync::Arc<[u8]>,
    pub start_offset: usize,
    pub end_offset: usize,
    pub data_offset: usize,
}

/// A parsed VXL voxel model containing one or more limbs.
#[derive(Debug)]
pub struct VxlFile {
    /// Number of limbs in this model.
    pub limb_count: u32,
    /// Body data size from the file header (used for offset calculations).
    pub body_size: u32,
    /// Internal palette (256 RGB colors). Unused at runtime — the game applies
    /// the theater palette; kept for test and tooling checks of the file layout.
    #[cfg(any(test, feature = "test-support"))]
    pub palette: Vec<[u8; 3]>,
    /// All limbs in this model.
    pub limbs: Vec<VxlLimb>,
}

/// Independent total work limits for decoding one VXL file.
#[derive(Clone, Copy, Debug)]
pub struct VxlDecodeLimits {
    pub max_limbs: usize,
    pub max_voxels: usize,
    pub max_columns: usize,
    pub max_spans: usize,
}

/// Work actually consumed, for sharing a budget across several assets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VxlDecodeWork {
    pub limbs: usize,
    pub voxels: usize,
    pub columns: usize,
    pub spans: usize,
}

impl VxlFile {
    /// Parse a VXL file from raw bytes.
    pub fn from_bytes(data: &[u8]) -> Result<Self, AssetError> {
        Self::from_bytes_bounded(
            data,
            VxlDecodeLimits {
                max_limbs: usize::MAX,
                max_voxels: usize::MAX,
                max_columns: usize::MAX,
                max_spans: usize::MAX,
            },
        )
    }

    /// Parse using cumulative budgets, including repeated references to spans.
    pub fn from_bytes_bounded(data: &[u8], limits: VxlDecodeLimits) -> Result<Self, AssetError> {
        Self::from_bytes_bounded_with_work(data, limits).map(|(file, _)| file)
    }

    /// As `from_bytes_bounded`, also returning the work used for aggregate budgets.
    pub fn from_bytes_bounded_with_work(
        data: &[u8],
        limits: VxlDecodeLimits,
    ) -> Result<(Self, VxlDecodeWork), AssetError> {
        let (
            Some(magic),
            Some(palette_count),
            Some(limb_count),
            Some(tailer_count),
            Some(body_size),
        ) = (
            data.first_chunk::<16>(),
            read_u32_le(data, 16),
            read_u32_le(data, 20),
            read_u32_le(data, 24),
            read_u32_le(data, 28),
        )
        else {
            return Err(AssetError::InvalidVxlFile {
                reason: format!(
                    "File too small for header: {} bytes (need {})",
                    data.len(),
                    VXL_FILE_HEADER_SIZE
                ),
            });
        };

        // Validate magic string.
        if magic != VXL_MAGIC {
            return Err(AssetError::InvalidVxlFile {
                reason: "Missing 'Voxel Animation' magic string".to_string(),
            });
        }

        if limb_count == 0 {
            return Err(AssetError::InvalidVxlFile {
                reason: "Limb count is zero".to_string(),
            });
        }
        if limb_count as usize > limits.max_limbs {
            return Err(AssetError::InvalidVxlFile {
                reason: "limb decode budget exceeded".to_owned(),
            });
        }

        // The file is its header, `palette_count` palette pages of 770 bytes
        // (1 prefix byte + 768 RGB triplet bytes + 1 suffix byte), one header
        // per limb, the body, and the tailers. Every offset is checked, so
        // counts the file cannot hold are an error on any target instead of a
        // wrapped sum that passes the length check.
        let layout = || {
            let palette_size = (palette_count as usize).checked_mul(VXL_PALETTE_PAGE_SIZE)?;
            let sections_start = VXL_FILE_HEADER_SIZE.checked_add(palette_size)?;
            let headers_size = SECTION_HEADER_SIZE.checked_mul(limb_count as usize)?;
            let body_start = sections_start.checked_add(headers_size)?;
            let tailers_start = body_start.checked_add(body_size as usize)?;
            let tailers_size = SECTION_TAILER_SIZE.checked_mul(tailer_count as usize)?;
            let tailers_end = tailers_start.checked_add(tailers_size)?;
            let body = data.get(body_start..tailers_start)?;
            (tailers_end <= data.len()).then_some((sections_start, body_start, tailers_start, body))
        };
        let Some((sections_start, body_start, tailers_start, body)) = layout() else {
            return Err(AssetError::InvalidVxlFile {
                reason: format!(
                    "File too small: {} bytes for {} limbs, {} tailers, a body of {} bytes, \
                     palette_count={}",
                    data.len(),
                    limb_count,
                    tailer_count,
                    body_size,
                    palette_count
                ),
            });
        };

        // Read the internal palette from the FIRST page only (typical: palette_count = 1).
        // Skip the 1-byte prefix; read 256 RGB triplets. Internal palette is informational
        // — the engine applies the theater palette at draw time.
        #[cfg(any(test, feature = "test-support"))]
        let palette: Vec<[u8; 3]> = data
            .get(VXL_FILE_HEADER_SIZE + 1..)
            .filter(|_| palette_count >= 1)
            .map(|page| page.as_chunks::<3>().0.iter().take(256).copied().collect())
            .unwrap_or_default();

        let native_body: std::sync::Arc<[u8]> = std::sync::Arc::from(body);

        // Parse each limb: header + tailer + voxel data.
        let mut limbs: Vec<VxlLimb> = Vec::with_capacity(limb_count as usize);
        let mut work = vxl_decode::DecodeWork {
            voxels: limits.max_voxels,
            columns: limits.max_columns,
            spans: limits.max_spans,
        };
        let layout = LimbLayout {
            tailer_count,
            sections_start,
            body_start,
            tailers_start,
        };
        for i in 0..limb_count as usize {
            let limb: VxlLimb = parse_limb(data, i, layout, &native_body, &mut work)?;
            limbs.push(limb);
        }

        let usage = VxlDecodeWork {
            limbs: limbs.len(),
            voxels: limits.max_voxels - work.voxels,
            columns: limits.max_columns - work.columns,
            spans: limits.max_spans - work.spans,
        };
        Ok((
            VxlFile {
                limb_count,
                body_size,
                #[cfg(any(test, feature = "test-support"))]
                palette,
                limbs,
            },
            usage,
        ))
    }
}

/// A section tailer: 92 bytes of metadata.
struct SectionTailer {
    span_start_off: u32,
    span_end_off: u32,
    data_span_off: u32,
    scale: f32,
    transform: [f32; 12],
    bounds: [f32; 6],
    size_x: u8,
    size_y: u8,
    size_z: u8,
    normals_mode: u8,
}

impl SectionTailer {
    /// Read the tailer that starts `bytes`, or `None` when they end first.
    fn parse(bytes: &[u8]) -> Option<Self> {
        let mut transform: [f32; 12] = [0.0; 12];
        for (k, slot) in transform.iter_mut().enumerate() {
            *slot = read_f32_le(bytes, 16 + k * 4)?;
        }
        let mut bounds: [f32; 6] = [0.0; 6];
        for (k, slot) in bounds.iter_mut().enumerate() {
            *slot = read_f32_le(bytes, 64 + k * 4)?;
        }
        let &[size_x, size_y, size_z, normals_mode] = bytes.get(88..)?.first_chunk::<4>()?;
        Some(Self {
            span_start_off: read_u32_le(bytes, 0)?,
            span_end_off: read_u32_le(bytes, 4)?,
            data_span_off: read_u32_le(bytes, 8)?,
            scale: read_f32_le(bytes, 12)?,
            transform,
            bounds,
            size_x,
            size_y,
            size_z,
            normals_mode,
        })
    }
}

#[derive(Clone, Copy)]
struct LimbLayout {
    tailer_count: u32,
    sections_start: usize,
    body_start: usize,
    tailers_start: usize,
}

/// Parse a single limb from its header + tailer + voxel data.
fn parse_limb(
    data: &[u8],
    index: usize,
    layout: LimbLayout,
    native_body: &std::sync::Arc<[u8]>,
    work: &mut vxl_decode::DecodeWork,
) -> Result<VxlLimb, AssetError> {
    let LimbLayout {
        tailer_count,
        sections_start,
        body_start,
        tailers_start,
    } = layout;
    let past_the_file = || AssetError::InvalidVxlFile {
        reason: format!("Limb {index} lies past the end of the file"),
    };
    // Section header: name (16 bytes) + limb_number(4) + unk1(4) + unk2(4).
    let header: &[u8] = sections_start
        .checked_add(index * SECTION_HEADER_SIZE)
        .and_then(|hdr_off| data.get(hdr_off..))
        .ok_or_else(past_the_file)?;
    let name: String =
        vxl_decode::read_null_string(header.first_chunk::<16>().ok_or_else(past_the_file)?);
    let limb_number: u32 = read_u32_le(header, 16).ok_or_else(past_the_file)?;
    if limb_number >= tailer_count {
        return Err(AssetError::InvalidVxlFile {
            reason: format!(
                "Limb header {} selects tailer {}, but tailer_count is {}",
                index, limb_number, tailer_count
            ),
        });
    }

    let SectionTailer {
        span_start_off,
        span_end_off,
        data_span_off,
        scale,
        transform,
        bounds,
        size_x,
        size_y,
        size_z,
        normals_mode,
    } = tailers_start
        .checked_add(limb_number as usize * SECTION_TAILER_SIZE)
        .and_then(|tail_off| data.get(tail_off..))
        .and_then(SectionTailer::parse)
        .ok_or_else(past_the_file)?;

    // Decode voxels from body data using span offsets.
    let voxels: Vec<VxlVoxel> = vxl_decode::decode_limb_voxels(
        data,
        body_start,
        [span_start_off, span_end_off, data_span_off],
        [size_x, size_y, size_z],
        work,
    )?;

    Ok(VxlLimb {
        name,
        scale,
        bounds,
        transform,
        size_x,
        size_y,
        size_z,
        normals_mode,
        voxels,
        native_spans: Some(VxlNativeSpans {
            body: std::sync::Arc::clone(native_body),
            start_offset: span_start_off as usize,
            end_offset: span_end_off as usize,
            data_offset: data_span_off as usize,
        }),
    })
}

/// A minimal valid VXL for tests, client tests included: one limb named
/// `body`, a 2×2×2 grid, a few voxels.
#[cfg_attr(
    not(test),
    expect(
        clippy::indexing_slicing,
        reason = "a test fixture writing into the buffer it just built"
    )
)]
#[cfg(any(test, feature = "test-support"))]
pub fn minimal_test_vxl() -> Vec<u8> {
    let mut data: Vec<u8> = Vec::new();

    // File header (32 bytes).
    data.extend_from_slice(b"Voxel Animation\0"); // 0: magic (16 bytes)
    data.extend_from_slice(&1u32.to_le_bytes()); // 16: palette_count
    data.extend_from_slice(&1u32.to_le_bytes()); // 20: limb_count
    data.extend_from_slice(&1u32.to_le_bytes()); // 24: tailer_count
    let body_size_offset: usize = data.len();
    data.extend_from_slice(&0u32.to_le_bytes()); // 28: body_size (patch later)
    // Palette page: 1 prefix byte + 768 RGB + 1 suffix byte = 770 bytes.
    data.push(0); // prefix byte
    data.extend_from_slice(&[128u8; 768]); // internal palette (256 RGB triplets)
    data.push(0); // suffix byte
    assert_eq!(data.len(), VXL_FILE_HEADER_SIZE + VXL_PALETTE_PAGE_SIZE);

    // Section header (28 bytes).
    data.extend_from_slice(b"body\0\0\0\0\0\0\0\0\0\0\0\0");
    data.extend_from_slice(&[0u8; 12]); // limb_number + unk1 + unk2

    let body_start: usize = data.len();

    // Column start offsets (4 columns × i32). Relative to data_base.
    let span_start_pos: usize = data.len() - body_start;
    data.extend_from_slice(&0i32.to_le_bytes()); // col 0: offset 0
    data.extend_from_slice(&(-1i32).to_le_bytes()); // col 1: empty
    data.extend_from_slice(&(-1i32).to_le_bytes()); // col 2: empty
    data.extend_from_slice(&7i32.to_le_bytes()); // col 3: after col 0

    // Column end offsets (4 columns × i32). Not used by parser.
    let span_end_pos: usize = data.len() - body_start;
    data.extend_from_slice(&[0u8; 16]);

    // Voxel span data.
    let data_span_pos: usize = data.len() - body_start;

    // Column 0: 2 voxels at z=0,1.
    data.push(0);
    data.push(2); // z_skip=0, count=2
    data.push(10);
    data.push(20); // voxel 0: color=10, normal=20
    data.push(11);
    data.push(21); // voxel 1: color=11, normal=21
    data.push(2); // dup_count

    // Column 3: 1 voxel at z=1.
    data.push(1);
    data.push(1); // z_skip=1, count=1
    data.push(50);
    data.push(60); // voxel: color=50, normal=60
    data.push(1); // dup_count

    let body_size: u32 = (data.len() - body_start) as u32;
    let bs: [u8; 4] = body_size.to_le_bytes();
    data[body_size_offset..body_size_offset + 4].copy_from_slice(&bs);

    // Section tailer (92 bytes).
    data.extend_from_slice(&(span_start_pos as u32).to_le_bytes());
    data.extend_from_slice(&(span_end_pos as u32).to_le_bytes());
    data.extend_from_slice(&(data_span_pos as u32).to_le_bytes());
    data.extend_from_slice(&1.0f32.to_le_bytes()); // scale
    // Identity transform (12 floats).
    for k in 0..12 {
        let v: f32 = if k == 0 || k == 4 || k == 8 { 1.0 } else { 0.0 };
        data.extend_from_slice(&v.to_le_bytes());
    }
    // Bounds [0,0,0, 2,2,2].
    for &v in &[0.0f32, 0.0, 0.0, 2.0, 2.0, 2.0] {
        data.extend_from_slice(&v.to_le_bytes());
    }
    data.push(2);
    data.push(2);
    data.push(2);
    data.push(4); // size + normals_mode
    data
}

#[cfg(test)]
#[path = "vxl_file_tests.rs"]
mod tests;
