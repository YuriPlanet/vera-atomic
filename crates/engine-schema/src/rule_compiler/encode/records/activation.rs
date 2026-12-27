// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical operation activation flags and their optional payloads.
use super::*;

// Bits 0..2 are trigger, subject, grant. Bits 3..4 are dispatch.
// Bits 5..7 are channel, public cue and a non-empty extension mask.
impl Encode for Activation {
    fn encode(&self, out: &mut Vec<u8>) {
        let scope = match self.subject {
            AbilitySubject::Entity => 0u8,
            AbilitySubject::House => 2u8,
        };
        let dispatch = match self.dispatch {
            None => 0u8,
            Some(Dispatch::All) => 1,
            Some(Dispatch::Nearest) => 2,
            Some(Dispatch::LeastBusy) => 3,
        };
        let extra =
            u8::from(self.elevation.is_some()) | (u8::from(self.charge_condition.is_some()) << 1);
        (scope
            | (u8::from(extra != 0) << 7)
            | (u8::from(self.public_activation) << 6)
            | (dispatch << 3)
            | (u8::from(self.sustain.is_some()) << 5)
            | u8::from(self.triggers.is_some())
            | (u8::from(self.grant_tag.is_some()) << 2))
            .encode(out);
        if extra != 0 {
            extra.encode(out);
        }
        if let Some(profile) = self.elevation {
            profile.encode(out);
        }
        if let Some(condition) = self.charge_condition {
            condition.encode(out);
        }
        if let Some(channel) = self.sustain {
            channel.encode(out);
        }
        if let Some(tag) = self.grant_tag {
            tag.encode(out);
        }
        if let Some(mode) = self.triggers {
            mode.encode(out);
        }
    }
}
impl Decode for Activation {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let flags = u8::decode(r)?;
        if flags & 6 == 4 || flags & 2 != 0 && flags & 24 != 0 {
            return Err("invalid ability activation");
        }
        let extra = if flags & 128 != 0 {
            let mask = u8::decode(r)?;
            if !(1..=3).contains(&mask) {
                return Err("invalid ability activation extensions");
            }
            mask
        } else {
            0
        };
        Ok(Self {
            elevation: if extra & 1 != 0 {
                let profile = RangeElevation::decode(r)?;
                profile.validate()?;
                Some(profile)
            } else {
                None
            },
            charge_condition: if extra & 2 != 0 {
                Some(ConditionOp::decode(r)?)
            } else {
                None
            },
            public_activation: flags & 64 != 0,
            sustain: if flags & 32 != 0 {
                Some(SustainDef::decode(r)?)
            } else {
                None
            },
            dispatch: match (flags >> 3) & 3 {
                0 => None,
                1 => Some(Dispatch::All),
                2 => Some(Dispatch::Nearest),
                3 => Some(Dispatch::LeastBusy),
                _ => return Err("invalid dispatch"),
            },
            subject: if flags & 2 != 0 {
                AbilitySubject::House
            } else {
                AbilitySubject::Entity
            },
            grant_tag: if flags & 4 != 0 {
                Some(TagId::decode(r)?)
            } else {
                None
            },
            triggers: if flags & 1 != 0 {
                Some(TriggerMode::decode(r)?)
            } else {
                None
            },
        })
    }
}
