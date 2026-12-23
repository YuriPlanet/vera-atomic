// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The descent clock is owned by the released body, independent of visibility.
use super::*;
use std::ops::Range;

pub(super) fn read(
    fields: &mut Fields,
    source: &str,
    section: &str,
    fixed: bool,
) -> Result<Option<Range<u32>>, IniError> {
    let Some((at, value)) = fields.remove("When.DescentAge") else {
        return Ok(None);
    };
    range(&value).filter(|_| fixed).map(Some).ok_or_else(|| {
        diagnostic(
            source,
            section,
            at,
            "When.DescentAge requires a nonempty start..end range and fixed-tick loop",
        )
    })
}

fn range(value: &str) -> Option<Range<u32>> {
    let (start, end) = value.split_once("..")?;
    let start = start.parse::<u32>().ok()?;
    let end = if end.is_empty() {
        u32::MAX
    } else {
        end.parse().ok()?
    };
    (start < end).then_some(start..end)
}

#[test]
fn fixed_intervals_meet_without_overlap() {
    let first = range("0..20").unwrap();
    let next = range("20..").unwrap();
    assert!(first.contains(&19) && !first.contains(&20) && next.contains(&20));
    for bad in ["", "0..0", "9..8", "-1..", "1..2..3", "..9"] {
        assert!(range(bad).is_none());
    }
}
