// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

// Movement admission and context selection are independent. The context bit
// belongs to this input only, never to the movement or ability definition.
impl Encode for CastStepDef {
    fn encode(&self, out: &mut Vec<u8>) {
        let context =
            (u8::from(self.context) << 7) | (u8::from(self.require_visible_status.is_some()) << 6);
        match self.admission {
            StepAdmission::Direct => context.encode(out),
            StepAdmission::Adjacent => (context | 1).encode(out),
            StepAdmission::Enter => (context | 3).encode(out),
            StepAdmission::Service => (context | 4).encode(out),
            StepAdmission::KnownTerrain(mask, radius) => {
                (context | 2).encode(out);
                mask.encode(out);
                radius.encode(out);
            }
        }
        if let Some(status) = self.require_visible_status {
            status.encode(out);
        }
        self.input.encode(out);
        self.capture.encode(out);
        self.auto_search_area.encode(out);
        self.auto_search_origin.encode(out);
        self.target_filter.encode(out);
        self.effects.encode(out);
    }
}

impl Decode for CastStepDef {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let flags = u8::decode(r)?;
        let admission = match flags & 0x3f {
            0 => StepAdmission::Direct,
            1 => StepAdmission::Adjacent,
            3 => StepAdmission::Enter,
            4 => StepAdmission::Service,
            2 => {
                let mask = LandTypeMask::decode(r)?;
                let radius = u8::decode(r)?;
                if radius > 16 || mask.0 == 0 || mask.0 & !LandTypeMask::ALL.0 != 0 {
                    return Err("invalid terrain search");
                }
                StepAdmission::KnownTerrain(mask, radius)
            }
            _ => return Err("invalid step admission"),
        };
        Ok(Self {
            admission,
            context: flags & 0x80 != 0,
            require_visible_status: if flags & 0x40 != 0 {
                Some(Decode::decode(r)?)
            } else {
                None
            },
            input: Decode::decode(r)?,
            capture: Decode::decode(r)?,
            auto_search_area: Decode::decode(r)?,
            auto_search_origin: Decode::decode(r)?,
            target_filter: Decode::decode(r)?,
            effects: Decode::decode(r)?,
        })
    }
}
