// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Encode for MuzzleOffset {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Center => 0_u8.encode(out),
            Self::Body(flh) => {
                1_u8.encode(out);
                flh.encode(out);
            }
            Self::World(xyz) => {
                2_u8.encode(out);
                xyz.encode(out);
            }
        }
    }
}

impl Decoder<'_> {
    pub(crate) fn attachment_offset(&mut self) -> Result<(i64, i64, i64), &'static str> {
        crate::rule_compiler::parse::AttachmentOffset::checked(Decode::decode(self)?).map(|v| v.0)
    }
}

impl Decode for MuzzleOffset {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Center),
            1 => Ok(Self::Body(r.attachment_offset()?)),
            2 => Ok(Self::World(r.attachment_offset()?)),
            _ => Err("unknown muzzle basis"),
        }
    }
}
