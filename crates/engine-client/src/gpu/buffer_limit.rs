// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Validate dynamic GPU allocations before asking the device to create them.

use std::io;

pub(super) fn capacity(requested: u64, current: u64, maximum: u64) -> io::Result<u64> {
    if requested > maximum {
        return Err(io::Error::other(format!(
            "GPU buffer requires {requested} bytes, device limit is {maximum}"
        )));
    }
    if requested <= current {
        return Ok(current);
    }
    Ok(requested
        .checked_next_power_of_two()
        .unwrap_or(maximum)
        .min(maximum))
}

pub(super) fn bytes_for<T>(count: usize, maximum: u64) -> io::Result<u64> {
    let bytes = count
        .checked_mul(std::mem::size_of::<T>())
        .and_then(|value| u64::try_from(value).ok())
        .ok_or_else(|| io::Error::other("GPU buffer size overflow"))?;
    capacity(bytes, 0, maximum)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_growth_respects_non_power_of_two_device_limits() {
        assert_eq!(capacity(65, 64, 100).unwrap(), 100);
        assert_eq!(capacity(64, 64, 100).unwrap(), 64);
        assert!(capacity(101, 64, 100).is_err());
        assert!(bytes_for::<u64>(usize::MAX, u64::MAX).is_err());
    }
}
