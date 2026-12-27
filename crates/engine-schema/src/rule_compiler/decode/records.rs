// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Definitions with hand-written layouts.
use super::super::terrain::{LandType, LandTypeMask, SurfaceMask};
use super::*;

impl Decode for IntentSignal {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let impact = bool::decode(r)?;
        let tag = TagId::decode(r)?;
        Ok(if impact {
            Self::Impact(tag)
        } else {
            Self::Orders(tag)
        })
    }
}

impl Decode for LandTypeMask {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let value = u16::decode(r)?;
        if value & !LandTypeMask::ALL.0 != 0 {
            return Err("invalid land type mask");
        }
        Ok(Self(value))
    }
}
impl Decode for SurfaceMask {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let value = u8::decode(r)?;
        if value & !7 != 0 {
            return Err("invalid surface mask");
        }
        Ok(Self(value))
    }
}
impl Decode for TransformInherit {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        {
            let flags = u16::decode(r)?;
            if flags & !Self::MASK != 0 {
                return Err("invalid inheritance flags");
            }
            Ok(Self(flags, Decode::decode(r)?))
        }
    }
}
impl Decode for TriggerMode {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            1 => Ok(Self::ACTIVE),
            2 => Ok(Self::AUTO),
            3 => Ok(Self::ACTIVE | Self::AUTO),
            4 => Ok(Self::VACANCY),
            _ => Err("invalid trigger mode"),
        }
    }
}
impl Decode for ModifierKind {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::WeaponDamage),
            1 => Ok(Self::DamageTaken),
            2 => Ok(Self::MoveSpeed),
            3 => Ok(Self::AttackSpeed),
            4 => Ok(Self::Range),
            5 => Ok(Self::BuildSpeed),
            6 => Ok(Self::RechargeSpeed),
            _ => Err("invalid modifier"),
        }
    }
}
impl Decode for CellSelector {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        if r.bytes.get(r.offset) == Some(&255) {
            r.take(1)?;
            Ok(Self::TargetCell)
        } else {
            Ok(Self::Actor(Decode::decode(r)?))
        }
    }
}
impl Decode for OccupiedSurfacePolicy {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Reject),
            1 => Ok(Self::Destroy),
            _ => Err("invalid surface policy"),
        }
    }
}
impl Decode for EntityDef {
    const MIN_SIZE: usize = 16;
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let occupancy = Decode::decode(r)?;
        let route_cycle = Decode::decode(r)?;
        let tags = Decode::decode(r)?;
        let max_hp = Decode::decode(r)?;
        let locomotor = Decode::decode(r)?;
        let events = Decode::decode(r)?;
        let counters = Decode::decode(r)?;
        let abilities = Decode::decode(r)?;
        let ui_bindings = Decode::decode(r)?;
        let armor = Decode::decode(r)?;
        let statuses = Decode::decode(r)?;
        let capacity = Option::<u16>::decode(r)?;
        let fire_from_host = capacity
            .filter(|n| n & 0x8000 != 0)
            .map(|_| -> Result<_, &'static str> {
                let range_bonus = u8::decode(r)?;
                let flags = u8::decode(r)?;
                if flags & !3 != 0 {
                    return Err("invalid firing port flags");
                }
                Ok(crate::FirePorts {
                    range_bonus,
                    alternate: flags & 1 != 0,
                    platform_fire: flags & 2 != 0,
                    blocked_by: Decode::decode(r)?,
                    damage_multiplier: i64::decode(r)?,
                })
            })
            .transpose()?;
        let nested_fire = capacity.is_some_and(|n| n & 0x0800 != 0);
        let container_max_depth = capacity.map(|n| ((n >> 9) & 3) as u8).filter(|&n| n != 0);
        let container_capacity = capacity.map(|n| n & 0x01ff).filter(|&n| n != 0);
        let attachment_tag = u8::decode(r)?;
        if attachment_tag > 7 || attachment_tag & 3 == 2 {
            return Err("invalid attachment record tag");
        }
        let attachment_offset: Option<(i64, i64, i64)> = if attachment_tag & 1 != 0 {
            Some(r.attachment_offset()?)
        } else {
            None
        };
        let attachment_foreign = attachment_tag & 2 != 0;
        let attachment_exclusive = attachment_tag & 4 != 0;
        let footprint = Decode::decode(r)?;
        let footprint_surfaces = Decode::decode(r)?;
        let flags = u8::decode(r)?;
        let footprint_adjacent = (flags & 32 != 0)
            .then(|| SurfaceMask::decode(r))
            .transpose()?;
        let exit_surfaces = (flags & 64 != 0)
            .then(|| SurfaceMask::decode(r))
            .transpose()?;
        let (cargo_size, container_size_limit) = if flags & 128 != 0 {
            let size = u16::decode(r)?;
            let limit = Option::<u16>::decode(r)?;
            if size == 1 && limit.is_none() {
                return Err("redundant cargo record");
            }
            (size, limit)
        } else {
            (1, None)
        };
        let blueprint = flags & 1 != 0;
        let production_limit = (flags & 2 != 0).then(|| i16::decode(r)).transpose()?;
        let aim = if flags & 8 != 0 {
            Some(crate::AimAxis {
                initial_facing: u8::decode(r)?,
                turn_rate: u8::decode(r)?,
                tolerance: u8::decode(r)?,
                hold_frames: u16::decode(r)?,
                return_rate: u8::decode(r)?,
            })
        } else {
            None
        };
        let assistance = (flags & 16 != 0)
            .then(|| crate::Assistance::decode(r))
            .transpose()?;
        let foundation = u8::decode(r)?;
        let acquire = match foundation >> 5 {
            0 => crate::Acquisition::Always,
            1 => crate::Acquisition::Stationary,
            2 => crate::Acquisition::CombatOrder,
            _ => return Err("invalid targeting acquisition"),
        };
        let placement = if foundation & 1 != 0 {
            Some((Decode::decode(r)?, Decode::decode(r)?))
        } else {
            None
        };
        let footprint_passable = if foundation & 2 != 0 {
            let cells = Vec::<(i32, i32)>::decode(r)?;
            if cells.is_empty() {
                return Err("empty passage list");
            }
            cells
        } else {
            Vec::new()
        };
        let surface_service = if foundation & 4 != 0 {
            Some(crate::SurfaceServiceDef {
                slots: Decode::decode(r)?,
                start_delay: Decode::decode(r)?,
                period: Decode::decode(r)?,
                pulse: Decode::decode(r)?,
                complete: Decode::decode(r)?,
            })
        } else {
            None
        };
        let track_body = if foundation & 16 != 0 {
            let list = Vec::<crate::AbilityId>::decode(r)?;
            if list.is_empty() {
                return Err("empty body tracking list");
            }
            list
        } else {
            Vec::new()
        };
        let visibility_hidden_tag = Decode::decode(r)?;
        let visibility_detector_tag = Decode::decode(r)?;
        let visibility_detector_area = Decode::decode(r)?;
        let collider = i64::decode(r)?;
        let collision_height = collider & !Self::LINKED_CONTACT;
        let linked_contact = collider & Self::LINKED_CONTACT != 0;
        let sub_cell_slots = Decode::decode(r)?;
        let sight = u16::decode(r)?;
        let vision_radius = sight & 0x7fff;
        let public_sight = sight & 0x8000 != 0;
        let sensor_word = u16::decode(r)?;
        let vision_sensors = sensor_word & !IdentityDef::PRESENT;
        let identity = if sensor_word & IdentityDef::PRESENT == 0 {
            IdentityDef::default()
        } else {
            let value = IdentityDef {
                detector_tag: Decode::decode(r)?,
                exposed_tag: Decode::decode(r)?,
                blink_tag: Decode::decode(r)?,
                stationary_only: Decode::decode(r)?,
                manual_attack: Decode::decode(r)?,
                radius: Decode::decode(r)?,
                intent_radius: Decode::decode(r)?,
                intent: Decode::decode(r)?,
                active_condition: Decode::decode(r)?,
            };
            if value == IdentityDef::default() || value.invalid(vision_sensors).is_some() {
                return Err("invalid entity identity record");
            }
            value
        };
        let sling = if capacity.is_some_and(|n| n & 0x2000 != 0) {
            Some(crate::SlingDef {
                capacity: u16::decode(r)?,
                size_limit: u16::decode(r)?,
                range: u16::decode(r)?,
                require_tags: Decode::decode(r)?,
                offset: r.attachment_offset()?,
            })
        } else {
            None
        };
        let (muzzle, alternate_flh) = if capacity.is_some_and(|n| n & 0x1000 != 0) {
            let muzzle = MuzzleOffset::decode(r)?;
            let count = u8::decode(r)?;
            if count > 5 {
                return Err("too many AlternateFLH offsets");
            }
            let mut alternates = Vec::with_capacity(count as usize);
            for _ in 0..count {
                alternates.push(r.attachment_offset()?);
            }
            (muzzle, alternates)
        } else {
            (MuzzleOffset::Center, Vec::new())
        };
        Ok(Self {
            occupancy,
            route_cycle,
            tags,
            max_hp,
            locomotor,
            events,
            counters,
            abilities,
            ui_bindings,
            armor,
            statuses,
            container_capacity,
            count_members: capacity.is_some_and(|n| n & 0x4000 != 0),
            fire_from_host,
            nested_fire,
            sling,
            muzzle,
            alternate_flh,
            cargo_size,
            container_size_limit,
            container_max_depth,
            exit_surfaces,
            attachment_offset,
            attachment_foreign,
            attachment_exclusive,
            footprint,
            footprint_passable,
            surface_service,
            footprint_surfaces,
            footprint_adjacent,
            blueprint,
            production_limit,
            aim,
            pursue_contact: foundation & 8 != 0,
            track_body,
            acquire,
            assistance,
            production_requires_placement: flags & 4 != 0,
            placement,
            visibility_hidden_tag,
            visibility_detector_tag,
            visibility_detector_area,
            collision_height,
            linked_contact,
            sub_cell_slots,
            vision_radius,
            public_sight,
            vision_sensors,
            identity,
            ..Default::default()
        })
    }
}
impl Decode for AreaPriorityDef {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        Ok(Self {
            templates: Decode::decode(r)?,
            tags: Decode::decode(r)?,
        })
    }
}
impl Decode for UiSlotDef {
    const MIN_SIZE: usize = 0;
    fn decode(_r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        Ok(Self {})
    }
}
impl Decode for SurfacePoint {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        Ok(Self {
            x: Decode::decode(r)?,
            y: Decode::decode(r)?,
            surface_id: Decode::decode(r)?,
        })
    }
}
impl Decode for SurfaceSpanDef {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let surface_id = Decode::decode(r)?;
        let from = Decode::decode(r)?;
        let to = Decode::decode(r)?;
        let height = Decode::decode(r)?;
        let land_type = match u8::decode(r)? {
            0 => LandType::Clear,
            1 => LandType::Road,
            2 => LandType::Rough,
            3 => LandType::Water,
            4 => LandType::Beach,
            5 => LandType::Rock,
            6 => LandType::Cliff,
            7 => LandType::Ice,
            8 => LandType::Paving,
            _ => return Err("invalid land type"),
        };
        Ok(Self {
            surface_id,
            from,
            to,
            height,
            land_type,
        })
    }
}
impl Decode for FogMode {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        Self::from_wire(u8::decode(r)?).ok_or("invalid fog mode")
    }
}
impl Decode for FogOfWarDef {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        Ok(Self {
            enabled: Decode::decode(r)?,
            mode: Decode::decode(r)?,
            share_alliance_vision: Decode::decode(r)?,
            radar_condition: Decode::decode(r)?,
        })
    }
}
impl Decode for PassageRelation {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Any),
            1 => Ok(Self::SameHouse),
            2 => Ok(Self::Ally),
            3 => Ok(Self::Enemy),
            _ => Err("invalid passage relation"),
        }
    }
}
impl Decode for PassageVisibility {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Any),
            1 => Ok(Self::Visible),
            2 => Ok(Self::Hidden),
            _ => Err("invalid passage visibility"),
        }
    }
}
impl Decode for PassageDecision {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Block),
            1 => Ok(Self::Cost(Decode::decode(r)?)),
            2 => Ok(Self::Prospective(Decode::decode(r)?)),
            _ => Err("invalid passage decision"),
        }
    }
}
impl Decode for PassageRule {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        Ok(Self {
            mover_tag: Decode::decode(r)?,
            occupant_tag: Decode::decode(r)?,
            relation: Decode::decode(r)?,
            visibility: Decode::decode(r)?,
            decision: Decode::decode(r)?,
        })
    }
}

impl Decode for AppearanceSource {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Clear),
            1 => Ok(Self::Copy(Decode::decode(r)?)),
            2 => Ok(Self::Template(Decode::decode(r)?, Decode::decode(r)?)),
            _ => Err("invalid appearance source"),
        }
    }
}
