// Copyright (c) 2026 VERA Atomic Contributors
// Upstream authorship and VERA20K provenance are recorded in the crate NOTICE.md.
// SPDX-License-Identifier: GPL-3.0-only

//! Active gamemd narrow/wide string boundary helpers.

/// Zero-extend each narrow byte to one Unicode scalar.
///
/// This is the engine's ordinary internal conversion. It is deliberately not
/// UTF-8, CP1252, or the Windows active code page.
pub fn widen_bytes(bytes: &[u8]) -> String {
    // ASCII bytes are already their own UTF-8 encoding. Retail INIs and maps
    // are ASCII apart from a few EVA strings, so they copy as is.
    if bytes.is_ascii() {
        return String::from_utf8(bytes.to_vec()).expect("ASCII is UTF-8");
    }
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

/// `f` applied to `text` with its ASCII letters upper-cased, as
/// `str::to_ascii_uppercase` gives: borrowed when no letters need folding,
/// otherwise built on the stack when it fits. For keys
/// folded on every lookup, where a heap key per query showed in profiles.
pub fn with_ascii_uppercase<R>(text: &str, f: impl FnOnce(&str) -> R) -> R {
    if !text.bytes().any(|byte| byte.is_ascii_lowercase()) {
        return f(text);
    }
    let mut buffer = [0u8; 64];
    match buffer.get_mut(..text.len()) {
        Some(key) => {
            key.copy_from_slice(text.as_bytes());
            key.make_ascii_uppercase();
            f(std::str::from_utf8(key).expect("ASCII uppercasing keeps UTF-8"))
        }
        // A name longer than the buffer is rare in rules data; folding it on
        // the heap answers the same.
        None => f(&text.to_ascii_uppercase()),
    }
}
