// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Versioned containers for compiled preset libraries and runtime rules.

use sha2::{Digest, Sha256};
use std::fmt;

mod preset;
mod runtime;
pub use preset::{
    PresetPack, compile_preset_library, compile_with_preset_packs, export_preset_pack,
    read_preset_pack,
};
pub use runtime::{export_runtime_rules, export_runtime_rules_with_bindings, read_runtime_rules};

const MAGIC: &[u8; 8] = b"VRULES\0\0";
const VERSION: u16 = 1;
const HEADER_PREFIX_BYTES: usize = 28;
const CHECKSUM_BYTES: usize = 32;
const HEADER_BYTES: usize = HEADER_PREFIX_BYTES + CHECKSUM_BYTES;

/// Maximum encoded payload size accepted from an untrusted rules package.
pub const MAX_VRULES_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;
/// Maximum size of a complete `.vrules` file, including its header.
pub const MAX_VRULES_BYTES: usize = HEADER_BYTES + MAX_VRULES_PAYLOAD_BYTES;

/// The payload carried by a `.vrules` container.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum PackKind {
    PresetPack = 1,
    RuntimeRules = 2,
}

/// Which public binding symbols remain in a package.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum StripMode {
    /// Preserve the external names needed by configuration bindings.
    Bindings = 0,
    /// Remove all rule names from a runtime rules package.
    All = 1,
}

/// A rejected container or invalid payload.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PackError {
    TooLarge,
    Truncated,
    BadMagic,
    UnsupportedVersion(u16),
    InvalidKind(u8),
    WrongKind {
        expected: PackKind,
        actual: PackKind,
    },
    InvalidStripMode(u8),
    LengthMismatch,
    ChecksumMismatch,
    FingerprintMismatch,
    InvalidPayload(&'static str),
    InvalidReference(&'static str),
}

impl fmt::Display for PackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(f, ".vrules package exceeds the size limit"),
            Self::Truncated => write!(f, "truncated .vrules header"),
            Self::BadMagic => write!(f, "invalid .vrules magic"),
            Self::UnsupportedVersion(version) => write!(f, "unsupported .vrules version {version}"),
            Self::InvalidKind(kind) => write!(f, "invalid .vrules payload type {kind}"),
            Self::WrongKind { expected, actual } => write!(
                f,
                "wrong .vrules payload type: expected {expected:?}, got {actual:?}"
            ),
            Self::InvalidStripMode(mode) => write!(f, "invalid .vrules strip mode {mode}"),
            Self::LengthMismatch => write!(f, ".vrules payload length does not match the file"),
            Self::ChecksumMismatch => write!(f, ".vrules SHA-256 checksum mismatch"),
            Self::FingerprintMismatch => write!(f, ".vrules payload fingerprint mismatch"),
            Self::InvalidPayload(reason) => write!(f, "invalid .vrules payload: {reason}"),
            Self::InvalidReference(reason) => write!(f, "invalid .vrules reference: {reason}"),
        }
    }
}

impl std::error::Error for PackError {}

pub(crate) fn encode_envelope(
    kind: PackKind,
    mode: StripMode,
    fingerprint: u64,
    payload: &[u8],
) -> Result<Vec<u8>, PackError> {
    if payload.len() > MAX_VRULES_PAYLOAD_BYTES {
        return Err(PackError::TooLarge);
    }
    let length = u64::try_from(payload.len()).map_err(|_| PackError::TooLarge)?;
    let mut out = Vec::with_capacity(HEADER_BYTES + payload.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.push(kind as u8);
    out.push(mode as u8);
    out.extend_from_slice(&fingerprint.to_le_bytes());
    out.extend_from_slice(&length.to_le_bytes());
    let mut hasher = Sha256::new();
    hasher.update(&out);
    hasher.update(payload);
    out.extend_from_slice(&hasher.finalize());
    out.extend_from_slice(payload);
    Ok(out)
}

pub(crate) fn decode_envelope(
    bytes: &[u8],
    expected_kind: PackKind,
) -> Result<(StripMode, u64, &[u8]), PackError> {
    if bytes.len() < HEADER_BYTES {
        return Err(PackError::Truncated);
    }
    if &bytes[..MAGIC.len()] != MAGIC {
        return Err(PackError::BadMagic);
    }
    let version = u16::from_le_bytes([bytes[8], bytes[9]]);
    if version != VERSION {
        return Err(PackError::UnsupportedVersion(version));
    }
    let kind = match bytes[10] {
        1 => PackKind::PresetPack,
        2 => PackKind::RuntimeRules,
        value => return Err(PackError::InvalidKind(value)),
    };
    if kind != expected_kind {
        return Err(PackError::WrongKind {
            expected: expected_kind,
            actual: kind,
        });
    }
    let mode = match bytes[11] {
        0 => StripMode::Bindings,
        1 => StripMode::All,
        value => return Err(PackError::InvalidStripMode(value)),
    };
    let fingerprint = u64::from_le_bytes(bytes[12..20].try_into().expect("fixed header"));
    let length = u64::from_le_bytes(bytes[20..28].try_into().expect("fixed header"));
    let length = usize::try_from(length).map_err(|_| PackError::TooLarge)?;
    if length > MAX_VRULES_PAYLOAD_BYTES {
        return Err(PackError::TooLarge);
    }
    let total = HEADER_BYTES
        .checked_add(length)
        .ok_or(PackError::TooLarge)?;
    if bytes.len() != total {
        return Err(PackError::LengthMismatch);
    }
    let payload = &bytes[HEADER_BYTES..];
    let mut hasher = Sha256::new();
    hasher.update(&bytes[..HEADER_PREFIX_BYTES]);
    hasher.update(payload);
    let checksum: [u8; CHECKSUM_BYTES] = hasher.finalize().into();
    if checksum != bytes[HEADER_PREFIX_BYTES..HEADER_BYTES] {
        return Err(PackError::ChecksumMismatch);
    }
    Ok((mode, fingerprint, payload))
}

#[cfg(test)]
mod tests;
