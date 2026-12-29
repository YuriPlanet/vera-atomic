// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::preset::calc::Number;
use super::typed::*;
use super::{Diagnostic, Field, Kind, Section, error};
use crate::{CounterId, Scope, TagId, TemplateId};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Index {
    pub symbols: BTreeMap<Kind, BTreeMap<String, u32>>,
    pub named_values: u32,
    pub inline_values: Vec<ValueExprDef>,
    pub inline_weighted_choices: Vec<super::WeightedChoiceDef>,
}
impl Index {
    pub fn resolve(&self, kind: Kind, name: &str) -> Option<u32> {
        self.symbols.get(&kind)?.get(name.trim()).copied()
    }
}
pub trait Parse: Sized + PartialEq {
    fn calculated(_: Number) -> Result<Self, String> {
        Err("Calc requires a numeric target".into())
    }

    fn parse(s: &str, index: &mut Index) -> Result<Self, String>;
}
pub fn list(s: &str) -> Result<Vec<&str>, String> {
    if s.trim().is_empty() {
        return Ok(Vec::new());
    }
    let (mut out, mut depth, mut start) = (Vec::new(), 0usize, 0usize);
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth = depth.checked_add(1).ok_or("nesting overflow")?,
            ')' => depth = depth.checked_sub(1).ok_or("unmatched parenthesis")?,
            ',' if depth == 0 => {
                let x = s[start..i].trim();
                if x.is_empty() {
                    return Err("empty list item".into());
                }
                out.push(x);
                start = i + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err("unmatched parenthesis".into());
    }
    let x = s[start..].trim();
    if x.is_empty() {
        return Err("empty list item".into());
    }
    out.push(x);
    Ok(out)
}
pub fn call(s: &str) -> Result<(&str, Vec<&str>), String> {
    if let Some((name, rest)) = s.split_once('(') {
        let inner = rest
            .strip_suffix(')')
            .ok_or_else(|| format!("invalid call {s}"))?;
        Ok((name.trim(), list(inner)?))
    } else {
        Ok((s.trim(), Vec::new()))
    }
}
impl<T: Parse> Parse for Vec<T> {
    fn parse(s: &str, i: &mut Index) -> Result<Self, String> {
        list(s)?.into_iter().map(|v| T::parse(v, i)).collect()
    }
}
fn integer_result<T: TryFrom<i128>>(value: Number) -> Result<T, String> {
    let n = value.scalar()?;
    if n % (1_i128 << 32) != 0 {
        return Err("Calc requires an integral result".into());
    }
    T::try_from(n >> 32).map_err(|_| "Calc integer overflow".into())
}
impl Parse for i16 {
    fn calculated(value: Number) -> Result<Self, String> {
        integer_result(value)
    }

    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        s.trim().parse().map_err(|_| format!("invalid i16 {s}"))
    }
}
impl Parse for i32 {
    fn calculated(value: Number) -> Result<Self, String> {
        integer_result(value)
    }

    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        s.trim().parse().map_err(|_| format!("invalid i32 {s}"))
    }
}
impl Parse for i64 {
    fn calculated(value: Number) -> Result<Self, String> {
        integer_result(value)
    }

    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        s.trim().parse().map_err(|_| format!("invalid integer {s}"))
    }
}
impl Parse for u64 {
    fn calculated(value: Number) -> Result<Self, String> {
        integer_result(value)
    }

    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        s.trim().parse().map_err(|_| format!("invalid u64 {s}"))
    }
}
impl Parse for u8 {
    fn calculated(value: Number) -> Result<Self, String> {
        integer_result(value)
    }

    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        s.trim().parse().map_err(|_| format!("invalid u8 {s}"))
    }
}
impl Parse for u16 {
    fn calculated(value: Number) -> Result<Self, String> {
        integer_result(value)
    }

    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        s.trim().parse().map_err(|_| format!("invalid u16 {s}"))
    }
}
impl Parse for u32 {
    fn calculated(value: Number) -> Result<Self, String> {
        integer_result(value)
    }

    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        s.trim().parse().map_err(|_| format!("invalid u32 {s}"))
    }
}
impl Parse for bool {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "yes" | "true" | "Yes" | "True" => Ok(true),
            "no" | "false" | "No" | "False" => Ok(false),
            _ => Err(format!("invalid boolean {s}")),
        }
    }
}
macro_rules! reference { ($($t:ident => $kind:ident),* $(,)?) => {$(impl Parse for $t { fn parse(s: &str, i: &mut Index) -> Result<Self, String> { i.resolve(Kind::$kind,s).map(Self).ok_or_else(|| format!("unknown {} reference {}", stringify!($kind).to_lowercase(),s.trim())) } })*}; }
reference!(TagId => Tag, CounterId => Counter, TemplateId => Entity, EventId => Event, ConditionId => Condition, EffectId => Effect, AbilityId => Ability, FilterId => Filter, UiBindingId => UiBinding, CastStepId => CastStep, DataLinkId => DataLink, QueueManagerId => QueueManager, UiButtonId => UiButton, LocomotorId => Locomotor, UiSlotId => UiSlot);
reference!(StatusId => Status);
reference!(ValueExprId => ValueExpr, ArmorId => Armor, WarheadId => Warhead, CellFieldId => CellField, TileEffectId => TileEffect, SearchAreaId => SearchArea);
reference!(TileResourceId => TileResource);
reference!(CellPlacementId => CellPlacement);
reference!(CellQueryId => CellQuery);
reference!(SurfaceSpanId => SurfaceSpan);

impl Parse for AbilityCost {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let (counter, args) = call(s)?;
        let [amount] = args.as_slice() else {
            return Err("expected Counter(amount)".into());
        };
        let amount = i64::parse(amount, index)?;
        if amount <= 0 {
            return Err("Cost amount must be positive".into());
        }
        Ok(Self {
            counter: CounterId::parse(counter, index)?,
            amount,
        })
    }
}
impl Parse for (i32, i32) {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let [x, y] = args.as_slice() else {
            return Err("expected Offset(x,y)".into());
        };
        if name != "Offset" {
            return Err("expected Offset(x,y)".into());
        }
        let offset = (i32::parse(x, index)?, i32::parse(y, index)?);
        if !(-64..=64).contains(&offset.0) || !(-64..=64).contains(&offset.1) {
            return Err("Offset coordinates must be between -64 and 64".into());
        }
        Ok(offset)
    }
}
#[derive(PartialEq)]
pub struct Footprint(pub Vec<(i32, i32)>);
#[derive(PartialEq)]
pub struct RallyOffset(pub (i32, i32));
impl Parse for RallyOffset {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let [x, y] = args.as_slice() else {
            return Err("expected Offset(x,y)".into());
        };
        if name != "Offset" {
            return Err("expected Offset(x,y)".into());
        }
        let point = (i32::parse(x, index)?, i32::parse(y, index)?);
        if !(-64..=64).contains(&point.0) || !(-64..=64).contains(&point.1) {
            return Err("RallyOffset coordinates must be between -64 and 64".into());
        }
        Ok(Self(point))
    }
}
impl Parse for Footprint {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let mut points = Vec::new();
        let mut seen = BTreeSet::new();
        for item in list(s)? {
            let (name, args) = call(item)?;
            let [x, y] = args.as_slice() else {
                return Err("expected Offset(x,y) or Rect(width,height)".into());
            };
            let x = i32::parse(x, index)?;
            let y = i32::parse(y, index)?;
            let offsets: Vec<(i32, i32)> = match name {
                "Offset" => {
                    if !(-64..=64).contains(&x) || !(-64..=64).contains(&y) {
                        return Err("Footprint coordinates must be between -64 and 64".into());
                    }
                    vec![(x, y)]
                }
                "Rect" => {
                    if !(1..=65).contains(&x) || !(1..=65).contains(&y) || x * y > 256 {
                        return Err("Rect dimensions must be positive, at most 65, and have at most 256 cells".into());
                    }
                    (0..y)
                        .flat_map(|row| (0..x).map(move |column| (column, row)))
                        .collect()
                }
                _ => return Err("expected Offset(x,y) or Rect(width,height)".into()),
            };
            for point in offsets {
                if !seen.insert(point) {
                    return Err("duplicate Footprint offset".into());
                }
                points.push(point);
                if points.len() > 256 {
                    return Err("Footprint must contain at most 256 offsets".into());
                }
            }
        }
        if points.is_empty() || !seen.contains(&(0, 0)) {
            return Err("Footprint must contain Offset(0,0)".into());
        }
        if points.len() > 256 {
            return Err("Footprint must contain at most 256 offsets".into());
        }
        Ok(Self(points))
    }
}
#[derive(PartialEq)]
pub struct AttachmentOffset(pub (i64, i64, i64));
impl AttachmentOffset {
    pub(crate) fn checked(offset: (i64, i64, i64)) -> Result<Self, &'static str> {
        if [offset.0, offset.1, offset.2]
            .iter()
            .any(|v| !(-(64_i64 << 32)..=(64_i64 << 32)).contains(v))
        {
            return Err("Offset3 coordinates must be between -64 and 64 cells");
        }
        Ok(Self(offset))
    }
}

impl Parse for AttachmentOffset {
    fn calculated(value: Number) -> Result<Self, String> {
        let Number::Offset([x, y, z]) = value else {
            return Err("expected calculated Offset3".into());
        };
        Self::checked((x, y, z)).map_err(String::from)
    }

    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let [x, y, z] = args.as_slice() else {
            return Err("expected Offset3(x,y,z)".into());
        };
        if name != "Offset3" {
            return Err("expected Offset3(x,y,z)".into());
        }
        let offset = (
            Fixed::parse(x, index)?.0,
            Fixed::parse(y, index)?.0,
            Fixed::parse(z, index)?.0,
        );
        Self::checked(offset).map_err(String::from)
    }
}

impl Parse for (ModifierKind, i64) {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let (kind, args) = call(s)?;
        let [factor] = args.as_slice() else {
            return Err("expected Modifier(factor)".into());
        };
        let factor = Fixed::parse(factor, index)?.0;
        if factor < 0 {
            return Err("modifier factor must be nonnegative".into());
        }
        Ok((ModifierKind::parse(kind, index)?, factor))
    }
}
impl Parse for (ArmorId, i64) {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let (armor, args) = call(s)?;
        let [factor] = args.as_slice() else {
            return Err("expected Armor(factor)".into());
        };
        let factor = Fixed::parse(factor, index)?.0;
        if factor < 0 {
            return Err("damage factor cannot be negative".into());
        }
        Ok((ArmorId::parse(armor, index)?, factor))
    }
}
macro_rules! enumeration { ($t:ident { $($s:literal => $v:ident),* $(,)? }) => { impl Parse for $t { fn parse(s: &str, _: &mut Index) -> Result<Self, String> { match s.trim() { $($s => Ok(Self::$v),)* _ => Err(format!("invalid {} value {s}", stringify!($t))) } } } }; }
enumeration!(Overflow { "Retain" => Retain, "Discard" => Discard });
impl Parse for ReserveItem {
    fn parse(s: &str, i: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let ("Stock", [stock, price, inputs @ ..]) = (name, args.as_slice()) else {
            return Err("expected Stock(counter,price,input,...)".into());
        };
        Ok(Self {
            stock: CounterId::parse(stock, i)?,
            price: u32::parse(price, i)?,
            inputs: inputs
                .iter()
                .map(|s| CounterId::parse(s, i))
                .collect::<Result<_, _>>()?,
        })
    }
}
enumeration!(Scope { "Entity" => Entity, "House" => House, "Ally" => Ally, "Global" => Global });
enumeration!(CornerArc { "None" => None, "CellArc" => CellArc });
enumeration!(SubCellSlots { "1" => One, "3" => Three, "5" => Five });
enumeration!(Acquisition { "Always" => Always, "Stationary" => Stationary, "CombatOrder" => CombatOrder });
enumeration!(AutoTargets { "Any" => Any, "Ally" => Ally });
enumeration!(Relation { "Self" => Self_, "Ally" => Ally, "Enemy" => Enemy, "Neutral" => Neutral });
enumeration!(Dispatch { "All"=>All, "Nearest"=>Nearest, "LeastBusy"=>LeastBusy });
enumeration!(AbilitySubject { "Entity" => Entity, "House" => House });
impl Parse for LinkOrders {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        let mut result = Self::default();
        for item in list(s)? {
            let flag = match item {
                "Move" => Self::MOVE,
                "Patrol" => Self::PATROL,
                "AttackMove" => Self::ATTACK_MOVE,
                "Stop" => Self::STOP,
                "Guard" => Self::GUARD,
                "Attack" => Self::ATTACK,
                "ForceAttack" => Self::FORCE_ATTACK,
                "Dispatch" => Self::DISPATCH,
                _ => return Err(format!("unknown Forward order {item}")),
            };
            if result.permits(flag) {
                return Err(format!("duplicate Forward order {item}"));
            }
            result.0 |= flag.0;
        }
        if result.0 == 0 {
            return Err("empty Forward".into());
        }
        Ok(result)
    }
}
impl Parse for TriggerMode {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        let mut result = None;
        for item in list(s)? {
            let mode = match item {
                "Active" => Self::ACTIVE,
                "Auto" => Self::AUTO,
                "Vacancy" => Self::VACANCY,
                _ => return Err(format!("invalid TriggerMode value {item}")),
            };
            if result.is_some_and(|previous: Self| {
                mode == Self::VACANCY
                    || previous == Self::VACANCY
                    || (mode == Self::ACTIVE && previous.allows_active())
                    || (mode == Self::AUTO && previous.allows_auto())
            }) {
                return Err(format!(
                    "duplicate TriggerMode value or incompatible source {item}"
                ));
            }
            result = Some(result.map_or(mode, |previous| previous | mode));
        }
        result.ok_or_else(|| "TriggerMode must contain Active, Auto or Vacancy".into())
    }
}
enumeration!(CostMode { "Prepay" => Prepay, "DuringCharge" => DuringCharge, "PayOnCast" => PayOnCast });
enumeration!(CostScope { "Shot" => Shot, "Operation" => Operation });
enumeration!(SourceLost { "Keep" => Keep, "Detach" => Detach, "Transfer" => Transfer, "FollowTransform" => FollowTransform });
enumeration!(ClearanceSource { "Occupied" => Occupied, "Surface" => Surface });
enumeration!(FlightGuidance { "Direct" => Direct, "Course" => Course });
fn parse_track(args: &[&str], index: &mut Index) -> Result<ProductPlacement, String> {
    let [ticks, origin, door, drive, lift, tether] =
        args.strip_suffix(&["Scatter"]).unwrap_or(args)
    else {
        return Err(
            "expected Track(delay,origin,Door(...),Drive(...),Lift(...),Tether(...)[,Scatter])"
                .into(),
        );
    };
    let (name, params) = call(door)?;
    let ("Door", [duration, period, jitter]) = (name, params.as_slice()) else {
        return Err("expected Door(duration,period,jitter)".into());
    };
    let (name, params) = call(drive)?;
    let ("Drive", [x, y, samples, cost]) = (name, params.as_slice()) else {
        return Err("expected Drive(x,y,samples,cost)".into());
    };
    let (name, params) = call(lift)?;
    let ("Lift", [normal, cruise]) = (name, params.as_slice()) else {
        return Err("expected Lift(normal,cruise)".into());
    };
    let (name, params) = call(tether)?;
    let ("Tether", [radius] | [radius, "Transfer"]) = (name, params.as_slice()) else {
        return Err("expected Tether(radius[,Transfer])".into());
    };
    Ok(ProductPlacement::Track {
        delay: u16::parse(ticks, index)?,
        transfer: params.len() == 2,
        path: ExitTrackDef {
            origin: <(i32, i32)>::parse(origin, index)?,
            door_ticks: u16::parse(duration, index)?,
            poll_ticks: u16::parse(period, index)?,
            poll_jitter: u16::parse(jitter, index)?,
            approach: (i32::parse(x, index)?, i32::parse(y, index)?),
            samples: u16::parse(samples, index)?,
            step_cost: u16::parse(cost, index)?,
            lift_divisor: u16::parse(normal, index)?,
            cruise_divisor: u16::parse(cruise, index)?,
            contact_radius: u16::parse(radius, index)?,
            scatter: args.last() == Some(&"Scatter"),
        },
    })
}

impl Parse for ProductPlacement {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        match s {
            "Target" => Ok(Self::Target),
            "Exit" => Ok(Self::Exit {
                delay: 0,
                transfer: false,
            }),
            _ => {
                let (name, args) = call(s)?;
                match (name, args.as_slice()) {
                    ("Track", args) => parse_track(args, index),
                    ("Exit", [ticks] | [ticks, "Transfer"]) => Ok(Self::Exit {
                        delay: u16::parse(ticks, index)?,
                        transfer: args.len() == 2,
                    }),
                    _ => Err("expected Target, Exit, Exit(frames[,Transfer]) or Track(delay,origin,Door(...),Drive(...),Lift(...),Tether(...)[,Scatter])".into()),
                }
            }
        }
    }
}
enumeration!(GroundContactPolicy { "LandToGrid" => LandToGrid, "HoverClamp" => HoverClamp, "LandWhenIdle" => LandWhenIdle });
enumeration!(LocomotorMode { "Ground" => Ground, "Flight" => Flight, "Ballistic" => Ballistic, "Teleport" => Teleport });
enumeration!(AreaSort { "Nearest" => Nearest, "Farthest" => Farthest, "LowestHP" => LowestHp, "DeterministicRandom" => DeterministicRandom, "HighestPriority" => HighestPriority });
enumeration!(AreaLayer { "Ground" => Ground, "Air" => Air, "Subterranean" => Subterranean });
enumeration!(AreaSample { "Auto" => Auto, "Occupied" => Occupied, "Center" => Center, "Anchor" => Anchor });
enumeration!(AreaSurfaceSource { "Fixed" => Fixed, "Contact" => Contact, "Support" => Support });
enumeration!(DestinationSelector { "RallyPoint" => RallyPoint, "Target" => Target, "TargetCell" => TargetCell });
enumeration!(CastInput { "Entity" => Entity, "Cell" => Cell });
#[derive(PartialEq)]
pub(super) enum CaptureOrigin {
    Selected,
    Previous,
}
enumeration!(StepAdmission { "Adjacent" => Adjacent, "Enter" => Enter, "Service" => Service });
enumeration!(CaptureOrigin { "Selected" => Selected, "Previous" => Previous });
enumeration!(AutoSearchOrigin { "Self" => Self_, "Previous" => Previous });

#[derive(PartialEq)]
pub struct Fixed(pub i64);
impl Parse for Fixed {
    fn calculated(value: Number) -> Result<Self, String> {
        i64::try_from(value.scalar()?)
            .map(Self)
            .map_err(|_| "Calc fixed overflow".into())
    }
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        let (s, percent) = s.strip_suffix('%').map_or((s, false), |x| (x, true));
        let (neg, s) = if let Some(x) = s.strip_prefix('-') {
            (true, x)
        } else {
            (false, s.strip_prefix('+').unwrap_or(s))
        };
        let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
        if whole.is_empty()
            || frac.len() > 18
            || !whole.bytes().all(|x| x.is_ascii_digit())
            || !frac.bytes().all(|x| x.is_ascii_digit())
        {
            return Err(format!("invalid fixed number {s}"));
        }
        let whole = whole.parse::<i128>().map_err(|_| "fixed number overflow")?;
        let d = 10_i128.pow(frac.len() as u32);
        let f = if frac.is_empty() {
            0
        } else {
            frac.parse::<i128>().map_err(|_| "invalid fraction")?
        };
        let n = whole
            .checked_mul(d)
            .and_then(|x| x.checked_add(f))
            .and_then(|x| x.checked_mul(1i128 << 32))
            .ok_or("fixed number overflow")?
            / (d * if percent { 100 } else { 1 });
        Ok(Self(
            i64::try_from(if neg { -n } else { n }).map_err(|_| "fixed number overflow")?,
        ))
    }
}

impl Field {
    fn parse_as<T: Parse>(&self, index: &mut Index) -> Result<T, String> {
        self.number
            .map_or_else(|| T::parse(&self.value, index), T::calculated)
    }
}

pub struct Reader<'a> {
    pub section: &'a Section,
    pub index: &'a mut Index,
    pub errors: &'a mut Vec<Diagnostic>,
    seen: BTreeSet<&'static str>,
}
impl<'a> Reader<'a> {
    pub fn new(
        section: &'a Section,
        index: &'a mut Index,
        errors: &'a mut Vec<Diagnostic>,
    ) -> Self {
        Self {
            section,
            index,
            errors,
            seen: BTreeSet::new(),
        }
    }
    pub fn mark_seen(&mut self, key: &'static str) {
        self.seen.insert(key);
    }
    pub fn optional<T: Parse>(&mut self, key: &'static str) -> Option<T> {
        self.seen.insert(key);
        let f = self.section.fields.get(key)?;
        if super::schema::host_fields(&self.section.kind).is_some_and(|keys| !keys.contains(&key)) {
            self.report(f, format!("unregistered native field {key}"));
            return None;
        }
        match f.parse_as::<T>(self.index) {
            Ok(x) => {
                for other in &f.alternatives {
                    let values = self.index.inline_values.len();
                    let choices = self.index.inline_weighted_choices.len();
                    let result = other.parse_as::<T>(self.index);
                    self.index.inline_values.truncate(values);
                    self.index.inline_weighted_choices.truncate(choices);
                    match result {
                        Ok(y) if y == x => {}
                        Ok(_) => self.report(other, format!(
                            "conflicting defaults for {key}: {} from {}:{} [{}] and {} from [{}]",
                            f.value,f.location.source,f.location.line,f.location.section,other.value,other.location.section
                        )),
                        Err(e) => self.report(other,e),
                    }
                }
                Some(x)
            }
            Err(e) => {
                self.report(f, e);
                None
            }
        }
    }
    pub fn required<T: Parse>(&mut self, key: &'static str) -> Option<T> {
        let result = self.optional(key);
        if !self.section.fields.contains_key(key) {
            self.errors.push(error(
                &self.section.location.source,
                &self.section.location.section,
                self.section.location.line,
                format!("missing key {key}"),
            ));
        }
        result
    }
    pub fn report(&mut self, f: &Field, message: impl Into<String>) {
        self.errors.push(error(
            &f.location.source,
            &f.location.section,
            f.location.line,
            message,
        ));
    }
    pub fn finish(self) {
        for (key, f) in &self.section.fields {
            if !self.seen.contains(key.as_str()) {
                self.errors.push(error(
                    &f.location.source,
                    &f.location.section,
                    f.location.line,
                    if super::schema::retired_name(&self.section.kind, key) {
                        format!("unknown key {key} (retired)")
                    } else {
                        format!("unknown key {key}")
                    },
                ));
            }
        }
    }
}
