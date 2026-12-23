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
    assert_eq!(&bytes[8..10], &[2, 1]);
    assert_eq!(&bytes[10..18], &0x1122_3344_5566_7788_u64.to_le_bytes());
    assert_eq!(&bytes[18..26], &3_u64.to_le_bytes());
    // SHA-256 of the 26-byte header followed by "abc", calculated independently.
    assert_eq!(
        &bytes[26..58],
        &[
            0x5, 0xa1, 0x52, 0xfc, 0xd7, 0x51, 0xce, 0x28, 0x6, 0x2e, 0x6d, 0x1, 0x80, 0xb8, 0x4e,
            0x4c, 0x5c, 0x6, 0xa5, 0x8f, 0x75, 0x6c, 0x48, 0x9c, 0xc5, 0x9b, 0xa1, 0x7b, 0x5d,
            0xba, 0xde, 0x8d,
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
fn rejects_wrong_type_magic_and_flags() {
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
        (8, 255, PackError::InvalidKind(255)),
        (9, 255, PackError::InvalidStripMode(255)),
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
    oversized[18..26].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(
        decode_envelope(&oversized, PackKind::PresetPack),
        Err(PackError::TooLarge)
    );
    for offset in [9, 10, 26, HEADER_BYTES] {
        let mut bytes = base.clone();
        bytes[offset] ^= 1;
        assert_eq!(
            decode_envelope(&bytes, PackKind::PresetPack),
            Err(PackError::ChecksumMismatch)
        );
    }
}
