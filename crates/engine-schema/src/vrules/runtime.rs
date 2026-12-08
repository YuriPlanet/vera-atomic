// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Runtime rules payload and external binding index.
use super::{PackError, PackKind, StripMode, decode_envelope, encode_envelope};
use crate::{Compilation, RuleKind, Rules};
use std::sync::Arc;

mod symbols;

/// Export canonical typed rules and, optionally, their external binding names.
pub fn export_runtime_rules(
    compilation: &Compilation,
    strip: StripMode,
) -> Result<Vec<u8>, PackError> {
    export_runtime_rules_with_bindings(compilation, strip, &[])
}

/// Include explicitly selected external names in addition to author-published bindings.
/// This is intended for trusted callers that own the complete binding list.
pub fn export_runtime_rules_with_bindings(
    compilation: &Compilation,
    strip: StripMode,
    bindings: &[(RuleKind, &str)],
) -> Result<Vec<u8>, PackError> {
    let rules = compilation.rules.to_bytes();
    let mut payload = Vec::new();
    payload.extend_from_slice(
        &u32::try_from(rules.len())
            .map_err(|_| PackError::TooLarge)?
            .to_le_bytes(),
    );
    payload.extend_from_slice(&rules);
    symbols::write(&mut payload, &compilation.symbols, strip, bindings)?;
    encode_envelope(
        PackKind::RuntimeRules,
        strip,
        Rules::hash_bytes(&rules),
        &payload,
    )
}

/// Read and validate a runtime rules package before any runtime initialization.
pub fn read_runtime_rules(bytes: &[u8]) -> Result<Compilation, PackError> {
    let (strip, fingerprint, payload) = decode_envelope(bytes, PackKind::RuntimeRules)?;
    let (length, remainder) = payload
        .split_at_checked(4)
        .ok_or(PackError::InvalidPayload("missing rules length"))?;
    let length = u32::from_le_bytes(length.try_into().expect("four bytes")) as usize;
    let (rules_bytes, bindings) = remainder
        .split_at_checked(length)
        .ok_or(PackError::InvalidPayload("truncated rules"))?;
    let tables =
        crate::rule_compiler::decode_tables(rules_bytes).map_err(PackError::InvalidPayload)?;
    let rules = Rules(Arc::new(tables));
    if Rules::hash_bytes(rules_bytes) != fingerprint {
        return Err(PackError::FingerprintMismatch);
    }
    let symbols = symbols::read(bindings, strip, &rules)?;
    Ok(Compilation { rules, symbols })
}
