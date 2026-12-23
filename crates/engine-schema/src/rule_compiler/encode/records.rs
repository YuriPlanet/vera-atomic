// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical encoding for rule definition records.

use super::*;

plain_enum!(Overflow { Overflow::Retain => 0, Overflow::Discard => 1 });
record!(ReserveItem {
    stock,
    price,
    inputs
});
record!(Reserve {
    stores,
    capacity,
    items,
    follow_transform,
    overflow
});

// Kind 4 denotes a house account backed by entity stocks.
impl Encode for CounterDef {
    fn encode(&self, out: &mut Vec<u8>) {
        if let Some(r) = &self.reserve {
            4u8.encode(out);
            r.encode(out);
        } else {
            self.scope.encode(out);
        }
        self.min.encode(out);
        self.max.encode(out);
        self.initial.encode(out);
    }
}
impl Decode for CounterDef {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let (scope, reserve) = match u8::decode(r)? {
            0 => (Scope::Entity, None),
            1 => (Scope::House, None),
            2 => (Scope::Ally, None),
            3 => (Scope::Global, None),
            4 => (Scope::House, Some(Reserve::decode(r)?)),
            _ => return Err("invalid counter kind"),
        };
        Ok(Self {
            scope,
            reserve,
            min: Decode::decode(r)?,
            max: Decode::decode(r)?,
            initial: Decode::decode(r)?,
        })
    }
}
impl Encode for EntityDef {
    fn encode(&self, out: &mut Vec<u8>) {
        self.occupancy.encode(out);
        self.route_cycle.encode(out);
        self.tags.encode(out);
        self.max_hp.encode(out);
        self.locomotor.encode(out);
        self.events.encode(out);
        self.counters.encode(out);
        self.abilities.encode(out);
        self.ui_bindings.encode(out);
        self.armor.encode(out);
        self.statuses.encode(out);
        let muzzle_present = self.muzzle_flh.is_some() || !self.alternate_flh.is_empty();
        let capacity_record = self.container_capacity.is_some()
            || self.sling.is_some()
            || self.muzzle_flh.is_some()
            || !self.alternate_flh.is_empty();
        capacity_record
            .then(|| {
                self.container_capacity.unwrap_or(0)
                    | (u16::from(self.fire_from_host.is_some()) << 15)
                    | (u16::from(self.count_members) << 14)
                    | (u16::from(self.sling.is_some()) << 13)
                    | (u16::from(muzzle_present) << 12)
                    | (u16::from(self.nested_fire) << 11)
            })
            .encode(out);
        if let Some(bonus) = self.fire_from_host {
            bonus.range_bonus.encode(out);
            bonus.alternate.encode(out);
            bonus.blocked_by.encode(out);
            bonus.damage_multiplier.encode(out);
        }
        match self.attachment_offset {
            Some((x, y, z)) => {
                1u8.encode(out);
                x.encode(out);
                y.encode(out);
                z.encode(out);
            }
            None => 0u8.encode(out),
        }
        u32::try_from(self.footprint.len())
            .expect("footprint length exceeds u32")
            .encode(out);
        for &(x, y) in &self.footprint {
            x.encode(out);
            y.encode(out);
        }
        self.footprint_surfaces.encode(out);
        let flags = u8::from(self.blueprint)
            | (u8::from(self.production_limit.is_some()) << 1)
            | (u8::from(self.production_requires_placement) << 2)
            | (u8::from(self.aim.is_some()) << 3)
            | (u8::from(self.assistance.is_some()) << 4)
            | (u8::from(self.footprint_adjacent.is_some()) << 5)
            | (u8::from(self.exit_surfaces.is_some()) << 6)
            | (u8::from(self.cargo_size != 1 || self.container_size_limit.is_some()) << 7);
        flags.encode(out);
        if let Some(mask) = self.footprint_adjacent {
            mask.encode(out);
        }
        if let Some(mask) = self.exit_surfaces {
            mask.encode(out);
        }
        if flags & 128 != 0 {
            self.cargo_size.encode(out);
            self.container_size_limit.encode(out);
        }
        if let Some(limit) = self.production_limit {
            limit.encode(out);
        }
        if let Some(axis) = self.aim {
            axis.turn_rate.encode(out);
            axis.tolerance.encode(out);
            axis.hold_frames.encode(out);
            axis.return_rate.encode(out);
        }
        if let Some(assist) = self.assistance {
            assist.encode(out);
        }
        self.placement.is_some().encode(out);
        if let Some((tag, range)) = self.placement {
            tag.encode(out);
            range.encode(out);
        }
        self.visibility_hidden_tag.encode(out);
        self.visibility_detector_tag.encode(out);
        self.visibility_detector_area.encode(out);
        let flags = if self.linked_contact {
            Self::LINKED_CONTACT
        } else {
            0
        };
        (self.collision_height | flags).encode(out);
        self.sub_cell_slots.encode(out);
        self.vision_radius.encode(out);
        self.vision_sensors.encode(out);
        if let Some(sling) = &self.sling {
            sling.capacity.encode(out);
            sling.size_limit.encode(out);
            sling.range.encode(out);
            sling.require_tags.encode(out);
            sling.offset.0.encode(out);
            sling.offset.1.encode(out);
            sling.offset.2.encode(out);
        }
        if self.muzzle_flh.is_some() || !self.alternate_flh.is_empty() {
            self.muzzle_flh.encode(out);
            (self.alternate_flh.len() as u8).encode(out);
            for &(x, y, z) in &self.alternate_flh {
                x.encode(out);
                y.encode(out);
                z.encode(out);
            }
        }
    }
}
impl Encode for DepotSelector {
    fn encode(&self, out: &mut Vec<u8>) {
        match (self.link, self.sortie_radius) {
            (None, _) => 1u8,
            (Some(_), None) => 2,
            (Some(_), Some(_)) => 3,
        }
        .encode(out);
        self.filter.encode(out);
        if let Some(link) = self.link {
            link.encode(out);
            if let Some(radius) = self.sortie_radius {
                radius.encode(out);
                self.recall_tag.encode(out);
            }
        }
    }
}
impl Decode for DepotSelector {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let kind = u8::decode(r)?;
        if !matches!(kind, 1..=3) {
            return Err("invalid depot selector");
        }
        Ok(Self {
            filter: Decode::decode(r)?,
            link: (kind >= 2).then(|| DataLinkId::decode(r)).transpose()?,
            sortie_radius: (kind == 3).then(|| u16::decode(r)).transpose()?,
            recall_tag: if kind == 3 { Decode::decode(r)? } else { None },
        })
    }
}
record!(DockDef { offset, reverse });
record!(RouteCycleDef {
    source,
    counters,
    depot,
    signal,
    period,
    auto_start,
    dock,
    load_ticks,
    unload_ticks,
    continue_radius,
    shared_capacity,
    mix_resources,
    return_motion,
    transfer_range
});
record!(StatusDef {
    override_locomotor,
    override_priority,
    landing_facing,
    cancel_on_move,
    modifiers,
    duration,
    period,
    pulse,
    damage_response,
    disable_validator,
    remove_validator
});
impl Encode for (ModifierKind, i64) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
    }
}
record!(EventDef {
    event,
    order,
    conditions,
    effects,
    templates,
    global
});
record!(ConditionDef { op, all, any, not });
record!(EffectDef { op, sequence, set });
impl Encode for PaymentPlan {
    fn encode(&self, out: &mut Vec<u8>) {
        (self.costs().len() as u8).encode(out);
        if let PaymentPlan::Paid { mode, costs } = self {
            mode.encode(out);
            for cost in costs {
                cost.encode(out);
            }
        }
    }
}
impl Decode for PaymentPlan {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let n = usize::from(u8::decode(r)?);
        if n == 0 {
            return Ok(Self::Free);
        }
        if n > MAX_COSTS {
            return Err("too many ability costs");
        }
        let mode = CostMode::decode(r)?;
        let costs = (0..n)
            .map(|_| AbilityCost::decode(r))
            .collect::<Result<_, _>>()?;
        Ok(Self::Paid { mode, costs })
    }
}
record!(AbilityCost { counter, amount });
impl Encode for Cooldown {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::None => 0u8.encode(out),
            Self::Local(n) => variant!(out, 1, n),
            Self::Shared(n, id) => variant!(out, 2, n, id),
        }
    }
}
impl Decode for Cooldown {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::None),
            1 => Ok(Self::Local(Decode::decode(r)?)),
            2 => Ok(Self::Shared(Decode::decode(r)?, Decode::decode(r)?)),
            _ => Err("invalid cooldown discriminant"),
        }
    }
}
// Bit zero introduces trigger flags, bit one selects the house as subject.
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
        (scope
            | (dispatch << 3)
            | u8::from(self.triggers.is_some())
            | (u8::from(self.grant_tag.is_some()) << 2))
            .encode(out);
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
        if flags & !31 != 0 || flags & 6 == 4 || flags & 2 != 0 && flags & 24 != 0 {
            return Err("invalid ability activation");
        }
        Ok(Self {
            dispatch: match flags >> 3 {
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
record!(AbilityDef {
    activation,
    start_conditions,
    search_area,
    select_conditions,
    burst,
    burst_delay,
    target_filter,
    cooldown,
    effects,
    charge_time,
    payment,
    cast_steps,
    queue_manager,
    produce_entity,
    eject_effect,
    data_links,
    charge_modifier,
    product_placement,
    cost_scope
});
record!(FilterDef {
    allow_relation,
    require_tags,
    forbid_tags,
    conditions
});
record!(SearchAreaDef {
    radius,
    shape,
    sort_mode,
    max_targets,
    layer,
    surface_id,
    surface_source,
    sample_footprints,
    index_tag,
    target_filter,
    priority_profile
});
impl Encode for AreaPriorityDef {
    fn encode(&self, out: &mut Vec<u8>) {
        u32::try_from(self.templates.len())
            .expect("priority templates exceed u32")
            .encode(out);
        for (id, weight) in &self.templates {
            id.encode(out);
            weight.encode(out);
        }
        u32::try_from(self.tags.len())
            .expect("priority tags exceed u32")
            .encode(out);
        for (id, weight) in &self.tags {
            id.encode(out);
            weight.encode(out);
        }
    }
}
record!(Assistance {
    area,
    source_ability,
    while_charging,
    depth,
    cooldown,
    interval
});
record!(UiBindingDef {
    source,
    visual_slot
});
impl Encode for CapturePlan {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::None => 0u8.encode(out),
            Self::Selected(id) => {
                1u8.encode(out);
                id.encode(out);
            }
            Self::Previous(id) => {
                2u8.encode(out);
                id.encode(out);
            }
        }
    }
}
impl Decode for CapturePlan {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::None),
            1 => Ok(Self::Selected(Decode::decode(r)?)),
            2 => Ok(Self::Previous(Decode::decode(r)?)),
            _ => Err("invalid capture origin"),
        }
    }
}
impl Encode for StepAdmission {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Direct => 0u8.encode(out),
            Self::ApproachAdjacent => 1u8.encode(out),
            Self::KnownTerrain(mask, radius) => {
                2u8.encode(out);
                mask.encode(out);
                radius.encode(out);
            }
        }
    }
}
impl Decode for StepAdmission {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Direct),
            1 => Ok(Self::ApproachAdjacent),
            2 => {
                let mask = LandTypeMask::decode(r)?;
                let radius = u8::decode(r)?;
                if radius > 16 || mask.0 == 0 || mask.0 & !LandTypeMask::ALL.0 != 0 {
                    return Err("invalid terrain search");
                }
                Ok(Self::KnownTerrain(mask, radius))
            }
            _ => Err("invalid step admission"),
        }
    }
}
record!(CastStepDef {
    admission,
    input,
    capture,
    auto_search_area,
    auto_search_origin,
    target_filter,
    effects
});
// One discriminant for the two disjoint link attachment policies.
impl Encode for DataLinkDef {
    fn encode(&self, out: &mut Vec<u8>) {
        self.on_source_lost.encode(out);
        let flag = if self.forward.0 != 0 { 4u8 } else { 0 };
        if let Some(queue) = self.retain_queue {
            (flag | 2).encode(out);
            queue.encode(out);
            self.reuse_delay.encode(out);
        } else if let Some(filter) = self.transfer_filter {
            (flag | 1).encode(out);
            filter.encode(out);
        } else {
            flag.encode(out);
        }
        if flag != 0 {
            self.forward.0.encode(out);
        }
        self.conditions.encode(out);
        self.apply_to_child.encode(out);
    }
}
impl Decode for DataLinkDef {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let on_source_lost = Decode::decode(r)?;
        let flags = u8::decode(r)?;
        let (transfer_filter, retain_queue, reuse_delay) = match flags & !4 {
            0 => (None, None, 0),
            1 => (Some(FilterId::decode(r)?), None, 0),
            2 => (None, Some(QueueManagerId::decode(r)?), u32::decode(r)?),
            _ => return Err("invalid data link policy"),
        };
        let forward = if flags & 4 != 0 {
            let mask = u8::decode(r)?;
            if mask == 0 {
                return Err("empty data link order set");
            }
            LinkOrders(mask)
        } else {
            LinkOrders::default()
        };
        Ok(Self {
            forward,
            on_source_lost,
            transfer_filter,
            retain_queue,
            reuse_delay,
            conditions: Decode::decode(r)?,
            apply_to_child: Decode::decode(r)?,
        })
    }
}
impl Encode for (i32, i32) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
    }
}
record!(QueueManagerDef {
    scope,
    concurrency,
    capacity,
    exit_offsets,
    service,
    rally_offset
});
record!(UiButtonDef {
    sort_weight,
    visible_conditions,
    enabled_conditions
});
record!(FlightPolicy {
    guidance,
    approach_tolerance,
    approach_alignment,
    reentry_distance,
    reentry_alignment
});
impl Encode for Tracking {
    fn encode(&self, out: &mut Vec<u8>) {
        match *self {
            Tracking::Fixed => 0u8.encode(out),
            Tracking::Follow => 1u8.encode(out),
            Tracking::Intercept {
                radius,
                pass_radius,
                delay,
                expire_on_loss,
            } => {
                2u8.encode(out);
                radius.encode(out);
                pass_radius.encode(out);
                delay.encode(out);
                expire_on_loss.encode(out);
            }
        }
    }
}
impl Decode for Tracking {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Fixed),
            1 => Ok(Self::Follow),
            2 => Ok(Self::Intercept {
                radius: Decode::decode(r)?,
                pass_radius: Decode::decode(r)?,
                delay: Decode::decode(r)?,
                expire_on_loss: Decode::decode(r)?,
            }),
            _ => Err("invalid tracking policy"),
        }
    }
}
record!(Ascent {
    height,
    rest,
    pitch,
    wait,
    descent,
    raise_rate
});
impl Encode for LaunchPolicy {
    fn encode(&self, out: &mut Vec<u8>) {
        ((u8::from(self.ascent.is_some()) << 2)
            | u8::from(self.mirror)
            | (u8::from(self.hold.is_some()) << 1))
            .encode(out);
        if let Some((id, frames)) = self.hold {
            id.encode(out);
            frames.encode(out);
        }
        if let Some(ascent) = self.ascent {
            ascent.encode(out);
        }
    }
}
impl Decode for LaunchPolicy {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let flags = u8::decode(r)?;
        if flags > 7 {
            return Err("invalid launch policy");
        }
        Ok(Self {
            mirror: flags & 1 != 0,
            hold: if flags & 2 != 0 {
                Some((Decode::decode(r)?, Decode::decode(r)?))
            } else {
                None
            },
            ascent: if flags & 4 != 0 {
                Some(Decode::decode(r)?)
            } else {
                None
            },
        })
    }
}
record!(VectorMotionDef {
    circling_radius,
    blocked_by_tags,
    blocked_by_terrain,
    min_speed_per_tick,
    thrust,
    drag,
    gravity,
    max_fall_speed,
    steering_gain,
    tracking,
    preferred_height,
    lift_rate,
    initial_aim,
    flight_time,
    arc_time_scale,
    lead_factor,
    launch_pivot,
    terrain_step,
    launch,
    launch_offset,
    launch_velocity,
    homing_delay,
    homing_altitude,
    scatter,
    lifetime,
    ground_contact,
    landing_radius,
    flight
});
record!(Suspension {
    clearance,
    acceleration,
    damping
});
record!(Recovery {
    distance_per_tick,
    minimum
});
record!(MotionOptions {
    suspension,
    straight_factor,
    recovery,
    lookahead,
    departure_fraction
});

// One canonical profile header: absent, mode alone, or mode with response data.
macro_rules! locomotor_record { ($($field:ident),* $(,)?)=>{
    impl Encode for LocomotorDef {
        fn encode(&self,out:&mut Vec<u8>){
            if self.response==MotionOptions::default(){self.mode.encode(out);}
            else {
                2u8.encode(out);
                self.mode.expect("validated locomotor").encode(out);
                self.response.encode(out);
            }
            $(self.$field.encode(out);)*
        }
    }
    impl Decode for LocomotorDef {
        fn decode(r:&mut Decoder<'_>)->Result<Self,&'static str>{
            let (mode,response)=match u8::decode(r)?{
                0=>(None,MotionOptions::default()),
                1=>(Some(LocomotorMode::decode(r)?),MotionOptions::default()),
                2=>{
                    let mode=LocomotorMode::decode(r)?;
                    let response=MotionOptions::decode(r)?;
                    if response==MotionOptions::default(){return Err("empty locomotor response");}
                    (Some(mode),response)
                }
                _=>return Err("invalid locomotor header"),
            };
            let value=Self{mode,response,$($field:Decode::decode(r)?,)*};
            if !response.valid(mode,value.vector_motion.as_ref()){return Err("invalid locomotor response");}
            Ok(value)
        }
    }
};}
locomotor_record!(
    corner_arc,
    corner_arc_radius,
    accel_fraction,
    brake_fraction,
    slowdown_distance,
    speed_per_tick,
    surfaces,
    nav_clearance,
    speed_by_land,
    uphill_speed_factor,
    downhill_speed_factor,
    turn_speed,
    move_while_turning_angle,
    corner_speed_factor,
    vector_motion,
    brake_floor
);
impl Encode for UiSlotDef {
    fn encode(&self, _out: &mut Vec<u8>) {}
}
record!(ArmorDef { parent });
record!(WarheadDef { verses });
impl Encode for (ArmorId, i64) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
    }
}

record!(CellFieldDef {
    max_level,
    lifetime_per_level,
    decay_interval,
    pulse_interval,
    pulse_signal,
    linear,
    radius_padding
});
record!(TileEffectDef {
    duration,
    interval,
    signal
});
record!(ValueExprDef { ops });
impl Encode for (i32, i64) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
    }
}
impl Encode for (i32, i32, i64) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
        self.2.encode(out);
    }
}
impl Encode for (i64, i64, i64) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
        self.2.encode(out);
    }
}
record!(ElevationModelDef {
    damage_by_delta,
    range_by_delta
});
