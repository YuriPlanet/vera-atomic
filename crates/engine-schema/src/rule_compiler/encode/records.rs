// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical encoding for rule definition records.

use super::*;

plain_enum!(NoticeAudience {
    NoticeAudience::AnchorOwner => 0,
    NoticeAudience::CasterHouse => 1,
    NoticeAudience::Observed => 2
});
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
        let muzzle_present = self.muzzle != MuzzleOffset::Center || !self.alternate_flh.is_empty();
        let capacity_record =
            self.container_capacity.is_some() || self.sling.is_some() || muzzle_present;
        capacity_record
            .then(|| {
                self.container_capacity.unwrap_or(0)
                    | (u16::from(self.container_max_depth.unwrap_or(0)) << 9)
                    | (u16::from(self.fire_from_host.is_some()) << 15)
                    | (u16::from(self.count_members) << 14)
                    | (u16::from(self.sling.is_some()) << 13)
                    | (u16::from(muzzle_present) << 12)
                    | (u16::from(self.nested_fire) << 11)
            })
            .encode(out);
        if let Some(bonus) = self.fire_from_host {
            bonus.range_bonus.encode(out);
            (u8::from(bonus.alternate) | (u8::from(bonus.platform_fire) << 1)).encode(out);
            bonus.blocked_by.encode(out);
            bonus.damage_multiplier.encode(out);
        }
        // A host can reserve a single slot without being attachable itself.
        let tag = u8::from(self.attachment_offset.is_some())
            | (u8::from(self.attachment_foreign) << 1)
            | (u8::from(self.attachment_exclusive) << 2);
        tag.encode(out);
        if let Some((x, y, z)) = self.attachment_offset {
            x.encode(out);
            y.encode(out);
            z.encode(out);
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
            axis.initial_facing.encode(out);
            axis.turn_rate.encode(out);
            axis.tolerance.encode(out);
            axis.hold_frames.encode(out);
            axis.return_rate.encode(out);
        }
        if let Some(assist) = self.assistance {
            assist.encode(out);
        }
        let foundation = u8::from(self.placement.is_some())
            | (u8::from(!self.footprint_passable.is_empty()) << 1)
            | (u8::from(self.surface_service.is_some()) << 2)
            | (u8::from(self.pursue_contact) << 3)
            | (u8::from(!self.track_body.is_empty()) << 4)
            | match self.acquire {
                Acquisition::Always => 0,
                Acquisition::Stationary => 32,
                Acquisition::CombatOrder => 64,
            };
        foundation.encode(out);
        if let Some((filter, range)) = self.placement {
            filter.encode(out);
            range.encode(out);
        }
        if !self.footprint_passable.is_empty() {
            self.footprint_passable.encode(out);
        }
        if let Some(service) = &self.surface_service {
            service.slots.encode(out);
            service.start_delay.encode(out);
            service.period.encode(out);
            service.pulse.encode(out);
            service.complete.encode(out);
        }
        if !self.track_body.is_empty() {
            self.track_body.encode(out);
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
        (self.vision_radius | (u16::from(self.public_sight) << 15)).encode(out);
        let identity = self.identity;
        if identity == IdentityDef::default() {
            self.vision_sensors.encode(out);
        } else {
            (self.vision_sensors | IdentityDef::PRESENT).encode(out);
            identity.detector_tag.encode(out);
            identity.exposed_tag.encode(out);
            identity.blink_tag.encode(out);
            identity.stationary_only.encode(out);
            identity.manual_attack.encode(out);
            identity.radius.encode(out);
            identity.intent_radius.encode(out);
            identity.intent.encode(out);
            identity.active_condition.encode(out);
        }
        if let Some(sling) = &self.sling {
            sling.capacity.encode(out);
            sling.size_limit.encode(out);
            sling.range.encode(out);
            sling.require_tags.encode(out);
            sling.offset.0.encode(out);
            sling.offset.1.encode(out);
            sling.offset.2.encode(out);
        }
        if muzzle_present {
            self.muzzle.encode(out);
            (self.alternate_flh.len() as u8).encode(out);
            for port in &self.alternate_flh {
                port.encode(out);
            }
        }
    }
}
mod muzzle;
mod route;

mod status;
record!(StatusDef {
    override_locomotor,
    override_priority,
    landing_facing,
    policy,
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
mod payment;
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
record!(SustainDef { area, key, period });

record!(RangeElevation {
    levels,
    increment,
    cap,
    spatial
});
mod activation;
impl Encode for ProductPlacement {
    fn encode(&self, out: &mut Vec<u8>) {
        match *self {
            Self::Target => out.push(0),
            Self::Exit {
                delay: 0,
                transfer: false,
            } => out.push(1),
            Self::Track {
                delay,
                transfer,
                path,
            } => {
                out.push(if transfer { 5 } else { 4 });
                delay.encode(out);
                path.encode(out);
            }
            Self::Exit { delay, transfer } => {
                out.push(if transfer { 3 } else { 2 });
                delay.encode(out);
            }
        }
    }
}
impl Decode for ProductPlacement {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Target),
            1 => Ok(Self::Exit {
                delay: 0,
                transfer: false,
            }),
            kind @ (2 | 3) => match u16::decode(r)? {
                0 => Err("noncanonical zero exit delay"),
                delay => Ok(Self::Exit {
                    delay,
                    transfer: kind == 3,
                }),
            },
            kind @ (4 | 5) => {
                let delay = u16::decode(r)?;
                let path = ExitTrackDef::decode(r)?;
                if !path.valid() || (kind == 5 && delay == 0) {
                    return Err("invalid exit track");
                }
                Ok(Self::Track {
                    delay,
                    transfer: kind == 5,
                    path,
                })
            }
            _ => Err("invalid product placement"),
        }
    }
}
record!(ExitTrackDef {
    origin,
    door_ticks,
    poll_ticks,
    poll_jitter,
    approach,
    samples,
    step_cost,
    lift_divisor,
    cruise_divisor,
    contact_radius,
    scatter
});
record!(AbilityDef {
    activation,
    start_conditions,
    abandon_when,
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
    sample,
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
mod cast_step;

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
impl Encode for Descent {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Dive(ratio) => {
                0u8.encode(out);
                ratio.encode(out);
            }
            Self::Blend => 1u8.encode(out),
        }
    }
}
impl Decode for Descent {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Dive(Decode::decode(r)?)),
            1 => Ok(Self::Blend),
            _ => Err("invalid ascent descent policy"),
        }
    }
}
record!(Ascent {
    height,
    rest,
    pitch,
    wait,
    descent,
    probe,
    raise_rate
});
impl Encode for LaunchPolicy {
    fn encode(&self, out: &mut Vec<u8>) {
        ((u8::from(self.independent_firepower) << 5)
            | (u8::from(self.velocity_spread.is_some()) << 4)
            | (u8::from(!self.followup_offsets.is_empty()) << 3)
            | (u8::from(self.ascent.is_some()) << 2)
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
        if !self.followup_offsets.is_empty() {
            self.followup_offsets.encode(out);
        }
        if let Some(axes) = self.velocity_spread {
            axes.encode(out);
        }
    }
}
impl Decode for LaunchPolicy {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let flags = u8::decode(r)?;
        if flags > 63 {
            return Err("invalid launch policy");
        }
        Ok(Self {
            independent_firepower: flags & 32 != 0,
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
            followup_offsets: if flags & 8 != 0 {
                let entries = Vec::decode(r)?;
                if !(1..=255).contains(&entries.len()) {
                    return Err("invalid follow-up muzzle count");
                }
                entries
            } else {
                Vec::new()
            },
            velocity_spread: if flags & 16 != 0 {
                Some(Decode::decode(r)?)
            } else {
                None
            },
        })
    }
}
mod vector;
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

impl Encode for AppearanceSource {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Clear => 0u8.encode(out),
            Self::Copy(actor) => {
                1u8.encode(out);
                actor.encode(out);
            }
            Self::Template(template, owner) => {
                2u8.encode(out);
                template.encode(out);
                owner.encode(out);
            }
        }
    }
}
