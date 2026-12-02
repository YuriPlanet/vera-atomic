// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn test_crc32_known_value() {
    // Well-known test vector: CRC-32 of "123456789" = 0xCBF43926.
    assert_eq!(crc32(b"123456789"), 0xCBF43926);
}

#[test]
fn crc_engine_matches_native_execution() {
    // 0x004A1DE0 executed under the Unicorn runner (tools/native_oracle.py)
    // for the two section names the options/RMG readers hash.
    assert_eq!(crc_engine(b"Network"), 0x70CA_A741);
    assert_eq!(crc_engine(b"RandomMap"), 0x1597_B573);
}

#[test]
fn test_mix_hash_case_insensitive() {
    assert_eq!(mix_hash("rules.ini"), mix_hash("RULES.INI"));
    assert_eq!(mix_hash("Local.Mix"), mix_hash("LOCAL.MIX"));
}

#[test]
fn test_padding_for_9_chars() {
    // "RULES.INI" = 9 chars → padded to 12.
    // Residue=1, fill='I' (char at pos 8).
    // Padded: R U L E S . I N I 0x01 I I
    let input: Vec<u8> = b"RULES.INI".to_vec();
    let padded: Vec<u8> = westwood_pad(&input);
    assert_eq!(padded.len(), 12);
    assert_eq!(padded[9], 0x01); // residue byte
    assert_eq!(padded[10], b'I'); // fill char
    assert_eq!(padded[11], b'I'); // fill char
}

#[test]
fn test_padding_for_11_chars() {
    // "CONQUER.MIX" = 11 chars → padded to 12.
    // Residue=3, fill='M' (char at pos 8).
    // Padded: C O N Q U E R . M I X 0x03
    let input: Vec<u8> = b"CONQUER.MIX".to_vec();
    let padded: Vec<u8> = westwood_pad(&input);
    assert_eq!(padded.len(), 12);
    assert_eq!(padded[11], 0x03); // residue byte (only 1 pad byte needed)
}
