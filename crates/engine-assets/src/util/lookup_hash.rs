// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's hasher for maps that are only looked up: FxHash's multiply,
//! far cheaper than the standard library's SipHash on the short ids and type
//! names these maps hold, and the same in every process. A map hashed with it
//! must not let its iteration order reach a result.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
pub struct LookupHasher(u64);

impl Hasher for LookupHasher {
    /// Eight bytes a step, little-endian whatever the platform, then the
    /// remaining bytes one at a time.
    fn write(&mut self, bytes: &[u8]) {
        let (words, remainder) = bytes.as_chunks::<8>();
        for word in words {
            self.write_u64(u64::from_le_bytes(*word));
        }
        for &byte in remainder {
            self.write_u64(u64::from(byte));
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// A lookup-only map hashed with [`LookupHasher`].
pub type LookupMap<K, V> = HashMap<K, V, BuildHasherDefault<LookupHasher>>;
