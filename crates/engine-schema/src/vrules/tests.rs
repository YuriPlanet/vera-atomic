// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn envelope_has_fixed_layout_and_sha256_over_header_and_body() {
    let bytes = encode_envelope(
        PackKind::RuntimeRules,
        StripMode::All,
        0x1122_3344_5566_7788,
        b"abc",
    )
    .unwrap();
    assert_eq!(&bytes[..8], b"VRULES\0\0");
    assert_eq!(&bytes[8..12], &[3, 0, 2, 1]);
    assert_eq!(&bytes[12..20], &0x1122_3344_5566_7788_u64.to_le_bytes());
    assert_eq!(&bytes[20..28], &3_u64.to_le_bytes());
    // SHA-256 of the 28-byte header followed by "abc", calculated independently.
    assert_eq!(
        &bytes[28..60],
        &[
            0x58, 0xe5, 0x38, 0x4e, 0x74, 0x8d, 0x30, 0x27, 0x32, 0x42, 0xa6, 0x15, 0xa8, 0xfc,
            0x12, 0x5e, 0x2c, 0xe0, 0xc1, 0x75, 0x27, 0xcd, 0x5a, 0xd9, 0xa9, 0xa3, 0x87, 0x5f,
            0x29, 0xad, 0x11, 0x1,
        ]
    );
    assert_eq!(
        decode_envelope(&bytes, PackKind::RuntimeRules),
        Ok((StripMode::All, 0x1122_3344_5566_7788, &b"abc"[..]))
    );
}

#[test]
fn envelopes_round_trip_kinds_modes_and_empty_payload() {
    for kind in [PackKind::PresetPack, PackKind::RuntimeRules] {
        for mode in [StripMode::Bindings, StripMode::All] {
            for payload in [&b""[..], &b"plain payload"[..]] {
                let bytes = encode_envelope(kind, mode, u64::MAX, payload).unwrap();
                assert_eq!(decode_envelope(&bytes, kind), Ok((mode, u64::MAX, payload)));
            }
        }
    }
}

#[test]
fn rejects_wrong_type_version_magic_and_flags() {
    let base = encode_envelope(PackKind::PresetPack, StripMode::Bindings, 42, b"payload").unwrap();
    assert!(matches!(
        decode_envelope(&base, PackKind::RuntimeRules),
        Err(PackError::WrongKind {
            expected: PackKind::RuntimeRules,
            actual: PackKind::PresetPack
        })
    ));
    for (offset, value, expected) in [
        (0, b'X', PackError::BadMagic),
        (8, 1, PackError::UnsupportedVersion(1)),
        (8, 2, PackError::UnsupportedVersion(2)),
        (8, 4, PackError::UnsupportedVersion(4)),
        (10, 255, PackError::InvalidKind(255)),
        (11, 255, PackError::InvalidStripMode(255)),
    ] {
        let mut bytes = base.clone();
        bytes[offset] = value;
        assert_eq!(decode_envelope(&bytes, PackKind::PresetPack), Err(expected));
    }
}

#[test]
fn rejects_truncation_overflow_trailing_bytes_and_tampering() {
    let base = encode_envelope(PackKind::PresetPack, StripMode::Bindings, 42, b"payload").unwrap();
    for len in 0..HEADER_BYTES {
        assert_eq!(
            decode_envelope(&base[..len], PackKind::PresetPack),
            Err(PackError::Truncated)
        );
    }
    assert_eq!(
        decode_envelope(&base[..base.len() - 1], PackKind::PresetPack),
        Err(PackError::LengthMismatch)
    );
    let mut trailing = base.clone();
    trailing.push(0);
    assert_eq!(
        decode_envelope(&trailing, PackKind::PresetPack),
        Err(PackError::LengthMismatch)
    );
    let mut oversized = base.clone();
    oversized[20..28].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(
        decode_envelope(&oversized, PackKind::PresetPack),
        Err(PackError::TooLarge)
    );
    for offset in [11, 12, 28, HEADER_BYTES] {
        let mut bytes = base.clone();
        bytes[offset] ^= 1;
        assert_eq!(
            decode_envelope(&bytes, PackKind::PresetPack),
            Err(PackError::ChecksumMismatch)
        );
    }
}
