// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Binary readers for Westwood assets, ported from VERA20K. See NOTICE.md.
pub mod archive_source;
pub mod audio;
mod blowfish;
pub mod csf_file;
pub mod error;
pub mod hud;
pub mod hva_file;
pub mod mix_archive;
pub mod mix_crypto;
pub mod mix_hash;
pub mod pal_file;
pub mod shp_decode;
pub mod shp_file;
pub mod tmp_decode;
pub mod tmp_file;
mod util;
pub mod vpl_file;
pub mod vxl_decode;
pub mod vxl_file;

pub use archive_source::{ArchiveSource, DirectorySource};
pub use error::AssetError;
pub use mix_archive::SharedBytes;
