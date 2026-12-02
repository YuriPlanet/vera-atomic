// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared lexical view of INI text. Consumers choose their own policy.

pub struct Line<'a> {
    pub raw: &'a str,
    pub content: &'a str,
    pub number: usize,
}

pub fn lines(text: &str) -> impl Iterator<Item = Line<'_>> {
    text.lines().enumerate().map(|(index, raw)| Line {
        raw,
        content: raw.split(';').next().unwrap_or("").trim(),
        number: index + 1,
    })
}

impl<'a> Line<'a> {
    pub fn section(&self) -> Option<&'a str> {
        self.content.strip_prefix('[')?.strip_suffix(']')
    }

    pub fn pair(&self) -> Option<(&'a str, &'a str)> {
        self.content.split_once('=')
    }
}
