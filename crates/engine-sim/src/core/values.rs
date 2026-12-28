// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, allocation-free evaluation of compiled Q32.32 expressions.

use engine_schema::{
    ActorSelector, CounterComparison, CounterId, ValueExprId, ValueInput, ValueOp,
};

use super::{Bucket, Condition, Event, Rules, Scope, Sim, SlotTarget};

const MAX_OPS: usize = 64;
const ONE: i128 = 1 << 32;
const FRACTION_MASK: u128 = (ONE as u128) - 1;
// Intermediate values can hold the product of an i64 count and a Q32.32 factor.
const MIN_BITS: i128 = -(1 << 126);
const MAX_BITS: i128 = (1 << 126) - 1;

fn entity_actor(actor: ActorSelector) -> bool {
    matches!(
        actor,
        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
    )
}

pub(crate) fn counter_supported(rules: &Rules, actor: ActorSelector, counter: CounterId) -> bool {
    rules
        .counters()
        .get(counter.0 as usize)
        .is_some_and(|counter| {
            matches!(
                (actor, counter.scope),
                (
                    ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
                    Scope::Entity
                ) | (
                    ActorSelector::OwnerHouse
                        | ActorSelector::CasterHouse
                        | ActorSelector::SourceHouse
                        | ActorSelector::PreviousOwner
                        | ActorSelector::NewOwner,
                    Scope::House
                ) | (ActorSelector::OwnerAlliance, Scope::Ally)
                    | (ActorSelector::Global, Scope::Global)
            )
        })
}

pub(crate) fn value_supported(
    rules: &Rules,
    input: ValueInput,
    allow_damage_context: bool,
) -> bool {
    value_supported_with_target(rules, input, allow_damage_context, true)
}

pub(crate) fn value_supported_with_target(
    rules: &Rules,
    input: ValueInput,
    allow_damage_context: bool,
    target_entity: bool,
) -> bool {
    value_supported_in_area(rules, input, allow_damage_context, target_entity, false)
}

pub(crate) fn value_supported_in_area(
    rules: &Rules,
    input: ValueInput,
    allow_damage_context: bool,
    target_entity: bool,
    in_area: bool,
) -> bool {
    let actor_ok = |actor| actor != ActorSelector::Target || target_entity;
    let id = match input {
        ValueInput::Integer(_) => return true,
        ValueInput::Counter(actor, counter) => {
            return actor_ok(actor) && counter_supported(rules, actor, counter);
        }
        ValueInput::Expr(id) => id,
    };
    let Some(definition) = rules.value_exprs.get(id.0 as usize) else {
        return false;
    };
    if definition.ops.len() > MAX_OPS {
        return false;
    }
    let mut count = 0usize;
    for op in &definition.ops {
        let operands = match *op {
            ValueOp::OwnedCount(actor, tag)
                if (actor == ActorSelector::OwnerHouse || entity_actor(actor))
                    && actor_ok(actor)
                    && (tag.0 as usize) < rules.tag_count() =>
            {
                0
            }
            ValueOp::AllianceCount(tag) if (tag.0 as usize) < rules.tag_count() => 0,
            ValueOp::ActiveCount(_) => 0,
            ValueOp::Integer(_)
            | ValueOp::Constant(_)
            | ValueOp::TagDelta
            | ValueOp::HealAmount
            | ValueOp::Draw(..) => 0,
            ValueOp::Side(actor)
                if (entity_actor(actor)
                    || matches!(
                        actor,
                        ActorSelector::OwnerHouse | ActorSelector::CasterHouse
                    ))
                    && actor_ok(actor) =>
            {
                0
            }
            ValueOp::FieldLevel(actor, id) | ValueOp::SiteLevel(actor, id)
                if entity_actor(actor)
                    && actor_ok(actor)
                    && rules.cell_fields.get(id.0 as usize).is_some() =>
            {
                0
            }
            ValueOp::HeightAboveSupport(actor)
            | ValueOp::Contributors(actor)
            | ValueOp::ContentsCount(actor)
            | ValueOp::Hp(actor)
            | ValueOp::MaxHp(actor)
                if entity_actor(actor) && actor_ok(actor) =>
            {
                0
            }
            ValueOp::Distance(first, second) | ValueOp::Distance3D(first, second)
                if entity_actor(first)
                    && entity_actor(second)
                    && actor_ok(first)
                    && actor_ok(second) =>
            {
                0
            }
            ValueOp::AreaDistance if in_area => 0,
            ValueOp::Counter(actor, counter)
                if actor_ok(actor) && counter_supported(rules, actor, counter) =>
            {
                0
            }
            ValueOp::Raw | ValueOp::Absorbed | ValueOp::Final if allow_damage_context => 0,
            ValueOp::ArmorFactor(armor)
                if allow_damage_context && rules.armors.get(armor.0 as usize).is_some() =>
            {
                0
            }
            ValueOp::Add
            | ValueOp::Sub
            | ValueOp::Mul
            | ValueOp::Div
            | ValueOp::PowInt
            | ValueOp::Min
            | ValueOp::Max => 2,
            ValueOp::Floor => 1,
            ValueOp::Clamp => 3,
            ValueOp::IfGte => 4,
            _ => return false,
        };
        let Some(remaining) = count.checked_sub(operands) else {
            return false;
        };
        count = remaining + 1;
    }
    count == 1
}

fn integer_bits(value: i64) -> i128 {
    i128::from(value) * ONE
}

fn signed_bits(magnitude: u128, negative: bool) -> i128 {
    if negative {
        -(magnitude.min(MIN_BITS.unsigned_abs()) as i128)
    } else {
        magnitude.min(MAX_BITS as u128) as i128
    }
}

fn divide_bits(numerator: u128, denominator: u128) -> u128 {
    if numerator <= u128::MAX >> 32 {
        return (numerator << 32) / denominator;
    }
    let whole = numerator / denominator;
    let mut remainder = numerator % denominator;
    let mut fraction = 0;
    for _ in 0..32 {
        remainder <<= 1;
        fraction <<= 1;
        if remainder >= denominator {
            remainder -= denominator;
            fraction |= 1;
        }
    }
    whole.saturating_mul(ONE as u128).saturating_add(fraction)
}

fn binary(op: ValueOp, a: i128, b: i128) -> i128 {
    let negative = (a < 0) != (b < 0);
    match op {
        ValueOp::Add => (a + b).clamp(MIN_BITS, MAX_BITS),
        ValueOp::Sub => (a - b).clamp(MIN_BITS, MAX_BITS),
        ValueOp::Mul => {
            // Split before multiplication to retain the Q32 fractional bits
            // even when a product of the two encoded values exceeds u128.
            let a = a.unsigned_abs();
            let b = b.unsigned_abs();
            let whole = (a >> 32).saturating_mul(b);
            let low = a & FRACTION_MASK;
            let fraction = low * (b >> 32) + ((low * (b & FRACTION_MASK)) >> 32);
            signed_bits(whole.saturating_add(fraction), negative)
        }
        ValueOp::PowInt => {
            // Nonnegative integer exponent. Bound the work to 32 squarings.
            let mut exponent = (b / ONE).clamp(0, i128::from(u32::MAX)) as u32;
            let mut result = ONE;
            let mut base = a;
            while exponent != 0 {
                if exponent & 1 != 0 {
                    result = binary(ValueOp::Mul, result, base);
                }
                exponent >>= 1;
                if exponent != 0 {
                    base = binary(ValueOp::Mul, base, base);
                }
            }
            result
        }
        ValueOp::Div if b != 0 => {
            signed_bits(divide_bits(a.unsigned_abs(), b.unsigned_abs()), negative)
        }
        ValueOp::Div if a > 0 => MAX_BITS,
        ValueOp::Div if a < 0 => MIN_BITS,
        ValueOp::Div => 0,
        ValueOp::Min => a.min(b),
        ValueOp::Max => a.max(b),
        _ => unreachable!("only binary operators are evaluated here"),
    }
}

pub(crate) fn spend_condition_values(
    rules: &Rules,
    condition: Condition,
    remaining: &mut usize,
    preserve_unused: bool,
) -> Result<(), ()> {
    if let Condition::CompareValue { left, right, .. } = condition {
        let cost = value_work(rules, left)?
            .checked_add(value_work(rules, right)?)
            .ok_or(())?;
        if let Some(after) = remaining.checked_sub(cost) {
            *remaining = after;
        } else {
            if !preserve_unused {
                *remaining = 0;
            }
            return Err(());
        }
    }
    Ok(())
}

fn value_work(rules: &Rules, input: ValueInput) -> Result<usize, ()> {
    match input {
        ValueInput::Expr(id) => {
            let ops = &rules.value_exprs.get(id.0 as usize).ok_or(())?.ops;
            Ok(ops
                .iter()
                .map(|op| match op {
                    ValueOp::PowInt => 64,
                    ValueOp::ActiveCount(_) => crate::MAX_PLAYERS as usize,
                    _ => 1,
                })
                .sum())
        }
        ValueInput::Integer(_) | ValueInput::Counter(_, _) => Ok(0),
    }
}

impl Sim {
    pub(crate) fn spend_value_work(
        &self,
        event: Event,
        input: ValueInput,
        remaining: &mut usize,
    ) -> Result<(), ()> {
        let cost = value_work(&self.rules, input)?;
        if cost > *remaining {
            *remaining = 0;
            return Err(());
        }
        *remaining -= cost;
        self.spend_armor_steps(event, input, remaining)
    }

    pub(crate) fn spend_condition_work(
        &self,
        event: Event,
        condition: Condition,
        remaining: &mut usize,
        preserve_unused: bool,
    ) -> Result<(), ()> {
        spend_condition_values(&self.rules, condition, remaining, preserve_unused)?;
        if let Condition::TransformFits(actor, template, _) = condition
            && let Some(SlotTarget::Entity(id)) = self.actor_target(event, actor)
            && let Some(old) = self.template_slot(id)
        {
            let footprint = |id: engine_schema::TemplateId| {
                self.rules.templates()[id.0 as usize].footprint.len().max(1)
            };
            *remaining = remaining
                .checked_sub(
                    3 * footprint(template)
                        + footprint(old)
                        + self.container_children(id).len()
                        + 1,
                )
                .ok_or(())?;
        }
        if let Condition::CanEnterContainer(_, host) = condition
            && let Some(SlotTarget::Entity(host)) = self.actor_target(event, host)
        {
            *remaining = remaining
                .checked_sub(self.container_children(host).len())
                .ok_or(())?;
        }
        if let Condition::CompareValue { left, right, .. } = condition {
            self.spend_armor_steps(event, left, remaining)?;
            self.spend_armor_steps(event, right, remaining)?;
        }
        Ok(())
    }

    fn spend_armor_steps(
        &self,
        event: Event,
        input: ValueInput,
        remaining: &mut usize,
    ) -> Result<(), ()> {
        if self.damage.context_active
            && self.damage.warhead.is_some()
            && matches!(event.bucket, Some(Bucket::Damage(_)))
            && let ValueInput::Expr(id) = input
        {
            let definition = self.rules.value_exprs.get(id.0 as usize).ok_or(())?;
            for &op in &definition.ops {
                if let ValueOp::ArmorFactor(armor) = op {
                    self.rules
                        .armor_factor_bounded(self.damage.warhead, Some(armor), remaining)
                        .ok_or(())?;
                }
            }
        }
        Ok(())
    }

    fn value_owner(&self, event: Event, actor: ActorSelector) -> Option<crate::HouseId> {
        match self.actor_target(event, actor)? {
            SlotTarget::Entity(entity) => self.owner_slot(entity),
            SlotTarget::House(house) => Some(house),
            _ => None,
        }
    }

    fn eval_counter(&self, event: Event, actor: ActorSelector, id: CounterId) -> Option<i64> {
        let target = self.actor_target(event, actor)?;
        self.damage
            .stage_counter(target, id)
            .or_else(|| self.counter_slot(target, id))
    }

    pub(crate) fn eval_bits(&self, event: Event, input: ValueInput) -> Option<i128> {
        self.eval_bits_in_area(event, input, None)
    }

    pub(crate) fn factor_at(
        &self,
        event: Event,
        distance: Option<i64>,
        factor: engine_schema::ModifierFactor,
    ) -> Option<i64> {
        match factor {
            engine_schema::ModifierFactor::Fixed(bits) => Some(bits),
            engine_schema::ModifierFactor::Expr(id) => self
                .eval_bits_in_area(event, ValueInput::Expr(id), distance)
                .map(|n| n.clamp(0, i128::from(i64::MAX)) as i64),
        }
    }
    fn eval_bits_in_area(
        &self,
        event: Event,
        input: ValueInput,
        area_distance: Option<i64>,
    ) -> Option<i128> {
        match input {
            ValueInput::Integer(value) => Some(i128::from(value) * ONE),
            ValueInput::Counter(actor, id) => {
                Some(i128::from(self.eval_counter(event, actor, id)?) * ONE)
            }
            ValueInput::Expr(id) => self.eval_value(event, id, area_distance),
        }
    }

    pub(crate) fn eval_amount_in_area(
        &self,
        event: Event,
        input: ValueInput,
        area_distance: Option<i64>,
    ) -> Option<i128> {
        Some(self.eval_bits_in_area(event, input, area_distance)? / ONE)
    }

    pub(crate) fn eval_integer_in_area(
        &self,
        event: Event,
        input: ValueInput,
        area_distance: Option<i64>,
    ) -> Option<i64> {
        Some(
            self.eval_amount_in_area(event, input, area_distance)?
                .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
        )
    }

    pub(crate) fn compare_values(
        &self,
        event: Event,
        left: ValueInput,
        right: ValueInput,
        comparison: CounterComparison,
    ) -> bool {
        self.eval_bits(event, left)
            .zip(self.eval_bits(event, right))
            .is_some_and(|(a, b)| match comparison {
                CounterComparison::Greater => a > b,
                CounterComparison::GreaterOrEqual => a >= b,
                CounterComparison::Less => a < b,
            })
    }

    fn eval_value(
        &self,
        event: Event,
        id: ValueExprId,
        area_distance: Option<i64>,
    ) -> Option<i128> {
        let definition = self.rules.value_exprs.get(id.0 as usize)?;
        if definition.ops.len() > MAX_OPS {
            return None;
        }
        let mut stack = [0i128; MAX_OPS];
        let mut len = 0usize;
        for &op in &definition.ops {
            let value = match op {
                ValueOp::Draw(max, salt) => {
                    let sample =
                        crate::rules_eval::conditions::event_entropy(self.frame, event, salt);
                    integer_bits(((u128::from(sample) * (u128::from(max) + 1)) >> 64) as i64)
                }
                ValueOp::ActiveCount(group) => integer_bits(i64::from(self.active_count(group))),
                ValueOp::OwnedCount(actor, tag) => {
                    let owner = self.value_owner(event, actor)?;
                    integer_bits(i64::from(self.house_tags.count(owner, tag)))
                }
                ValueOp::AllianceCount(tag) => {
                    // The alliance mask changes with diplomacy, independent of shared vision.
                    let mut houses = self.allied_houses_mask(event.house(self)?)?;
                    let mut total = 0_i64;
                    while houses != 0 {
                        let house = crate::HouseId(houses.trailing_zeros());
                        total += i64::from(self.house_tags.count(house, tag));
                        houses &= houses - 1;
                    }
                    integer_bits(total)
                }
                ValueOp::Integer(value) => integer_bits(value),
                ValueOp::Constant(bits) => i128::from(bits),
                ValueOp::FieldLevel(actor, id) | ValueOp::SiteLevel(actor, id) => {
                    let SlotTarget::Entity(entity) = self.actor_target(event, actor)? else {
                        return None;
                    };
                    let cell = self.position_slot(entity)?.cell_floor();
                    integer_bits(if matches!(op, ValueOp::FieldLevel(..)) {
                        self.field_level(cell, id) as i64
                    } else {
                        self.site_level(cell, id) as i64
                    })
                }
                ValueOp::HeightAboveSupport(actor) => {
                    let SlotTarget::Entity(entity) = self.actor_target(event, actor)? else {
                        return None;
                    };
                    let pose = self.spatial_pose_slot(entity)?;
                    let floor = self
                        .support_height_below(pose, &mut 256)
                        .ok()?
                        .or_else(|| self.terrain_z(pose.position))?;
                    (i128::from(pose.z.to_bits()) - i128::from(floor.to_bits())).max(0)
                }
                ValueOp::Contributors(actor) => {
                    let SlotTarget::Entity(entity) = self.actor_target(event, actor)? else {
                        return None;
                    };
                    integer_bits(i64::from(self.contribution_count(entity)))
                }
                ValueOp::ContentsCount(actor) => {
                    let SlotTarget::Entity(entity) = self.actor_target(event, actor)? else {
                        return None;
                    };
                    integer_bits(self.container_children(entity).len() as i64)
                }
                ValueOp::Hp(actor) | ValueOp::MaxHp(actor) => {
                    let SlotTarget::Entity(entity) = self.actor_target(event, actor)? else {
                        return None;
                    };
                    let hp = match op {
                        ValueOp::Hp(_) => *self.entities.health.get(entity.slot)?,
                        _ => {
                            self.rules.templates()[self.template_slot(entity)?.0 as usize].max_hp?
                        }
                    };
                    integer_bits(hp)
                }
                ValueOp::Counter(actor, id) => integer_bits(self.eval_counter(event, actor, id)?),
                ValueOp::Distance(first, second) | ValueOp::Distance3D(first, second) => {
                    let spatial = matches!(op, ValueOp::Distance3D(..));
                    // A point order supplies a target position even when no unit was picked.
                    // Entity-only operations (e.g. HP) still require a live actor.
                    let location = |actor| {
                        if actor == ActorSelector::Target && event.target.is_none() {
                            if let Some(target) = event.target_surface {
                                let z = if spatial {
                                    self.surface_target_pose(target)?.z.to_bits()
                                } else {
                                    0
                                };
                                return Some((target.position, z));
                            }
                            let point = crate::Position::at_cell_center(event.target_cell?);
                            let z = if spatial {
                                self.terrain_z(point)?.to_bits()
                            } else {
                                0
                            };
                            return Some((point, z));
                        }
                        let SlotTarget::Entity(entity) = self.actor_target(event, actor)? else {
                            return None;
                        };
                        // The acting gunner measures from its firing platform.
                        // A suspended rider never becomes a spatial target.
                        let pose = if actor == ActorSelector::Self_ {
                            self.weapon_pose(entity)?
                        } else {
                            self.spatial_pose_slot(entity)?
                        };
                        Some((pose.position, if spatial { pose.z.to_bits() } else { 0 }))
                    };
                    let (a, z1) = location(first)?;
                    let (b, z2) = location(second)?;
                    let dx = (i128::from(a.x.to_bits()) - i128::from(b.x.to_bits())).unsigned_abs();
                    let dy = (i128::from(a.y.to_bits()) - i128::from(b.y.to_bits())).unsigned_abs();
                    let dz = (i128::from(z1) - i128::from(z2)).unsigned_abs();
                    let squared = (dx * dx).saturating_add(dy * dy).saturating_add(dz * dz);
                    squared.isqrt() as i128
                }
                ValueOp::Side(actor) => {
                    let owner = self.value_owner(event, actor)?;
                    integer_bits(i64::from(self.house_setup.get(owner.0 as usize)?.side))
                }
                ValueOp::TagDelta => {
                    let Some(Bucket::HouseTagChanged(_, _, delta)) = event.bucket else {
                        return None;
                    };
                    integer_bits(i64::from(delta))
                }
                ValueOp::HealAmount => {
                    let Some(Bucket::PostHeal(amount)) = event.bucket else {
                        return None;
                    };
                    integer_bits(amount)
                }
                ValueOp::AreaDistance => i128::from(area_distance?),
                ValueOp::Raw | ValueOp::Absorbed | ValueOp::Final | ValueOp::ArmorFactor(_) => {
                    if !self.damage.context_active
                        || !matches!(event.bucket, Some(Bucket::Damage(_)))
                    {
                        return None;
                    }
                    match op {
                        ValueOp::Raw => integer_bits(self.damage.raw),
                        ValueOp::Absorbed => integer_bits(self.damage.absorbed),
                        ValueOp::ArmorFactor(armor) => {
                            i128::from(self.rules.armor_factor(self.damage.warhead, Some(armor)))
                        }
                        _ => integer_bits(self.damage.remaining),
                    }
                }
                ValueOp::Floor => {
                    len = len.checked_sub(1)?;
                    stack[len] & !(ONE - 1)
                }
                ValueOp::IfGte => {
                    len = len.checked_sub(4)?;
                    if stack[len] >= stack[len + 1] {
                        stack[len + 2]
                    } else {
                        stack[len + 3]
                    }
                }
                ValueOp::Clamp => {
                    len = len.checked_sub(3)?;
                    let [value, low, high] = [stack[len], stack[len + 1], stack[len + 2]];
                    if low > high {
                        return None;
                    }
                    value.clamp(low, high)
                }
                ValueOp::Add
                | ValueOp::Sub
                | ValueOp::Mul
                | ValueOp::Div
                | ValueOp::PowInt
                | ValueOp::Min
                | ValueOp::Max => {
                    len = len.checked_sub(2)?;
                    binary(op, stack[len], stack[len + 1])
                }
            };
            stack[len] = value;
            len += 1;
        }
        (len == 1).then_some(stack[0])
    }
}
