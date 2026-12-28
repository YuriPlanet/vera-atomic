// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Stable terrain material codes shared with map consumers.

use super::parse::{Fixed, Index, Parse, call, list};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum LandType {
    Clear = 0,
    Road = 1,
    Rough = 2,
    Water = 3,
    Beach = 4,
    Rock = 5,
    Cliff = 6,
    Ice = 7,
    Paving = 8,
}

impl Parse for LandType {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        s.parse()
    }
}
impl std::str::FromStr for LandType {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.trim() {
            "Clear" => Ok(Self::Clear),
            "Road" => Ok(Self::Road),
            "Rough" => Ok(Self::Rough),
            "Water" => Ok(Self::Water),
            "Beach" => Ok(Self::Beach),
            "Rock" => Ok(Self::Rock),
            "Cliff" => Ok(Self::Cliff),
            "Ice" => Ok(Self::Ice),
            "Paving" => Ok(Self::Paving),
            _ => Err(format!("unknown LandType {s}")),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandTypeMask(pub u16);
impl LandTypeMask {
    pub const ALL: Self = Self((1 << 9) - 1);
    pub fn contains(self, land: LandType) -> bool {
        self.contains_code(land as u8)
    }
    pub const fn contains_code(self, code: u8) -> bool {
        code < 9 && self.0 & (1 << code) != 0
    }
}
impl Default for LandTypeMask {
    fn default() -> Self {
        Self(
            Self::ALL.0
                & !(1 << LandType::Water as u8
                    | 1 << LandType::Road as u8
                    | 1 << LandType::Paving as u8),
        )
    }
}
impl Parse for LandTypeMask {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        s.parse()
    }
}
impl std::str::FromStr for LandTypeMask {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let mut bits = 0;
        for item in list(s)? {
            let bit = 1 << (item.parse::<LandType>()? as u8);
            if bits & bit != 0 {
                return Err(format!("duplicate LandType {item}"));
            }
            bits |= bit;
        }
        if bits == 0 {
            return Err("LandTypes must not be empty".into());
        }
        Ok(Self(bits))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SurfaceMask(pub u8);
impl Default for SurfaceMask {
    fn default() -> Self {
        Self::GROUND
    }
}
impl SurfaceMask {
    pub const GROUND: Self = Self(1);
    pub const WATER: Self = Self(2);
    pub const AIR: Self = Self(4);
    pub const BEACH: Self = Self(8);
    pub const CONTACT: Self = Self(Self::GROUND.0 | Self::WATER.0 | Self::BEACH.0);
    pub const ALL: Self = Self(Self::CONTACT.0 | Self::AIR.0);

    pub const fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 == flag.0
    }

    pub const fn is_valid(self) -> bool {
        self.0 != 0 && self.0 & !Self::ALL.0 == 0
    }

    /// Ground and teleport movement require at least one contact surface.
    pub const fn is_valid_motion(self) -> bool {
        self.is_valid() && self.0 & Self::CONTACT.0 != 0
    }

    /// Footprints, adjacency and exits cannot name the air layer.
    pub const fn is_valid_contact(self) -> bool {
        self.0 != 0 && self.0 & !Self::CONTACT.0 == 0
    }

    /// Material membership only. Occupancy, blocking and speed remain independent.
    pub const fn allows_land(self, code: u8) -> bool {
        if !LandTypeMask::ALL.contains_code(code) {
            return false;
        }
        self.contains(if code == LandType::Water as u8 {
            Self::WATER
        } else if code == LandType::Beach as u8 {
            Self::BEACH
        } else {
            Self::GROUND
        })
    }
}
impl Parse for SurfaceMask {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        let mut bits = 0;
        for part in s.split(['|', ',']) {
            let bit = match part.trim() {
                "Ground" => Self::GROUND.0,
                "Water" => Self::WATER.0,
                "Air" => Self::AIR.0,
                "Beach" => Self::BEACH.0,
                _ => return Err(format!("unknown surface {part}")),
            };
            if bits & bit != 0 {
                return Err(format!("duplicate surface {part}"));
            }
            bits |= bit;
        }
        Ok(Self(bits))
    }
}

#[derive(PartialEq)]
pub(super) struct LandSpeeds(pub [i64; 9]);
impl Parse for LandSpeeds {
    fn parse(s: &str, i: &mut Index) -> Result<Self, String> {
        let mut speeds = [1_i64 << 32; 9];
        let mut seen = 0_u16;
        for entry in list(s)? {
            let (name, args) = call(entry)?;
            let [value] = args.as_slice() else {
                return Err("expected LandType(multiplier)".into());
            };
            let index = LandType::parse(name, i)? as usize;
            if seen & (1 << index) != 0 {
                return Err(format!("duplicate LandType {name}"));
            }
            let factor = Fixed::parse(value, i)?.0;
            if !(0..=(16_i64 << 32)).contains(&factor) {
                return Err("land speed multiplier must be between 0 and 16".into());
            }
            seen |= 1 << index;
            speeds[index] = factor;
        }
        Ok(Self(speeds))
    }
}
