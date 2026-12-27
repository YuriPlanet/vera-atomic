// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Runtime acceptance of cross-layer locomotor overrides through public INI effects.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{CounterId, TagId, TemplateId, compile_ini};
use engine_sim::{
    Command, EntityId, HouseId, HouseSetup, Layer, MovementDiagnosticKind, Position, ScopeTarget,
    Sim,
};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

struct Fixture {
    sim: Sim,
    unit: EntityId,
    blocker: TemplateId,
    switch: CounterId,
    conflict: CounterId,
    timeouts: CounterId,
    kick: CounterId,
    ground_switch: CounterId,
    refresh: CounterId,
    timer_switch: CounterId,
    overwrite: CounterId,
    landings: CounterId,
    landed: TagId,
    blocked: TagId,
}

fn fixture(template: &str) -> Fixture {
    let compiled = compile_ini(
        "vector-override.ini",
        include_str!("../fixtures/vector-override.ini"),
    )
    .unwrap();
    let unit = compiled.symbols.template(template).unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let conflict = compiled.symbols.counter("Conflict").unwrap();
    let timeouts = compiled.symbols.counter("Timeouts").unwrap();
    let kick = compiled.symbols.counter("Kick").unwrap();
    let ground_switch = compiled.symbols.counter("GroundSwitch").unwrap();
    let refresh = compiled.symbols.counter("Refresh").unwrap();
    let timer_switch = compiled.symbols.counter("TimerSwitch").unwrap();
    let overwrite = compiled.symbols.counter("Overwrite").unwrap();
    let landings = compiled.symbols.counter("Landings").unwrap();
    let landed = compiled.symbols.tag("Landed").unwrap();
    let blocked = compiled.symbols.tag("Blocked").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: position(3, 3),
    }])
    .unwrap();
    let unit = sim.entities().next().unwrap();
    Fixture {
        sim,
        unit,
        blocker,
        switch,
        conflict,
        timeouts,
        kick,
        ground_switch,
        refresh,
        timer_switch,
        overwrite,
        landings,
        landed,
        blocked,
    }
}

impl Fixture {
    fn switch(&mut self, delta: i64) {
        self.sim
            .step(&[Command::AddCounter {
                target: ScopeTarget::Entity(self.unit),
                counter: self.switch,
                delta,
            }])
            .unwrap();
    }

    fn advance_until_tag(&mut self, tag: TagId, limit: usize) {
        for _ in 0..limit {
            if self.sim.has_tag(ScopeTarget::Entity(self.unit), tag) {
                return;
            }
            self.sim.step(&[]).unwrap();
        }
        assert!(self.sim.has_tag(ScopeTarget::Entity(self.unit), tag));
    }
}

#[test]
fn ground_unit_takes_off_moves_and_lands_after_status_expiry() {
    let mut f = fixture("GroundUnit");
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Ground);
    f.switch(1);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    f.sim
        .step(&[Command::Move {
            house: HouseId(0),
            entities: vec![f.unit],
            target: cell(5, 3),
            append: false,
        }])
        .unwrap();
    for _ in 0..5 {
        f.sim.step(&[]).unwrap();
    }
    let airborne = f.sim.spatial_pose(f.unit).unwrap();
    assert!(airborne.position.x > position(3, 3).x);
    assert!(airborne.z > SimFixed::from_int(0));
    f.advance_until_tag(f.landed, 40);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Ground);
}

#[test]
fn occupied_landing_area_reports_blocked_without_displacing_occupants() {
    let mut f = fixture("GroundUnit");
    f.switch(1);
    let fill: Vec<_> = (0..7)
        .flat_map(|y| {
            (0..7).map(move |x| Command::Spawn {
                template: f.blocker,
                house: HouseId(0),
                position: position(x, y),
            })
        })
        .collect();
    f.sim.step(&fill).unwrap();
    let occupants: Vec<_> = f.sim.entities().filter(|&id| id != f.unit).collect();
    assert_eq!(occupants.len(), 49);
    f.advance_until_tag(f.blocked, 40);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, SimFixed::from_int(0));
    for (index, occupant) in occupants.iter().enumerate() {
        assert_eq!(
            f.sim.position(*occupant),
            Some(position(index as i32 % 7, index as i32 / 7))
        );
    }
}

#[test]
fn ballistic_override_descends_and_can_be_removed_before_landing() {
    let mut f = fixture("FallUnit");
    let initial = f.sim.spatial_pose(f.unit).unwrap();
    f.switch(1);
    let falling = f.sim.spatial_pose(f.unit).unwrap();
    assert!(falling.z < initial.z && falling.z > SimFixed::from_int(0));
    f.switch(-1);
    for _ in 0..4 {
        f.sim.step(&[]).unwrap();
    }
    let recovered = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(recovered.layer, Layer::Air);
    assert!(recovered.z > falling.z);
    assert!(!f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed));
}

#[test]
fn ballistic_override_lands_and_stays_parked() {
    let mut f = fixture("FallUnit");
    f.switch(1);
    f.advance_until_tag(f.landed, 30);
    let landed = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(landed.layer, Layer::Ground);
    for _ in 0..4 {
        f.sim.step(&[]).unwrap();
        assert_eq!(f.sim.spatial_pose(f.unit), Some(landed));
    }
    f.switch(-1);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
}

#[test]
fn ground_override_lands_drives_and_expires_into_flight() {
    let mut f = fixture("GroundedPlane");
    f.switch(1);
    f.advance_until_tag(f.landed, 30);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Ground);
    let before = f.sim.position(f.unit).unwrap();
    f.sim
        .step(&[Command::Move {
            house: HouseId(0),
            entities: vec![f.unit],
            target: cell(5, 3),
            append: false,
        }])
        .unwrap();
    for _ in 0..4 {
        f.sim.step(&[]).unwrap();
    }
    assert!(f.sim.position(f.unit).unwrap().x > before.x);
    f.switch(-1);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
}

#[test]
fn omitted_ground_speed_provides_descent_when_flight_lift_rate_is_zero() {
    let mut f = fixture("ZeroLiftPlane");
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, SimFixed::from_int(3));
    f.switch(1);
    let descent = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(descent.layer, Layer::Air);
    assert!(descent.z < SimFixed::from_int(3));
    f.advance_until_tag(f.landed, 10);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Ground);
}

#[test]
fn switched_flight_profile_supplies_descent_rate() {
    let mut f = fixture("SwapPlane");
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(f.unit),
            counter: f.conflict,
            delta: 1,
        }])
        .unwrap();
    let before = f.sim.spatial_pose(f.unit).unwrap().z.to_bits();
    f.switch(1);
    let after = f.sim.spatial_pose(f.unit).unwrap().z.to_bits();
    assert_eq!(before - after, 1_i64 << 29);
    f.advance_until_tag(f.landed, 40);
}

#[test]
fn native_aircraft_recovers_flight_after_an_implicit_ballistic_impulse() {
    for return_to_flight in [false, true] {
        let mut f = fixture("FallUnit");
        f.switch(1);
        f.sim
            .step(&[Command::AddCounter {
                target: ScopeTarget::Entity(f.unit),
                counter: f.kick,
                delta: 1,
            }])
            .unwrap();
        if return_to_flight {
            f.switch(-1);
        }
        f.sim
            .step(&[Command::AddCounter {
                target: ScopeTarget::Entity(f.unit),
                counter: f.ground_switch,
                delta: 1,
            }])
            .unwrap();
        f.advance_until_tag(f.landed, 40);
        assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Ground);
    }
}

#[test]
fn temporary_ballistic_kick_preserves_ground_units_flight_fallback() {
    let mut f = fixture("HoverFallUnit");
    f.switch(1);
    for _ in 0..4 {
        f.sim.step(&[]).unwrap();
    }
    assert!(f.sim.spatial_pose(f.unit).unwrap().z > SimFixed::from_int(0));
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(f.unit),
            counter: f.conflict,
            delta: 1,
        }])
        .unwrap();
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(f.unit),
            counter: f.kick,
            delta: 1,
        }])
        .unwrap();
    for _ in 0..16 {
        f.sim.step(&[]).unwrap();
    }
    let clamped = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(clamped.layer, Layer::Air);
    assert_eq!(clamped.z, SimFixed::from_int(0));
    assert_eq!(f.sim.status_count(f.unit), Some(1));
    f.advance_until_tag(f.landed, 20);
    assert_eq!(f.sim.status_count(f.unit), Some(0));
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Ground);
}

#[test]
fn fixed_wing_gains_minimum_horizontal_speed_on_ground_override_removal() {
    let mut f = fixture("FixedPlane");
    f.switch(1);
    f.advance_until_tag(f.landed, 30);
    let before = f.sim.position(f.unit).unwrap();
    f.switch(-1);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    for _ in 0..3 {
        f.sim.step(&[]).unwrap();
    }
    assert_ne!(f.sim.position(f.unit), Some(before));
}

#[test]
fn flight_applied_during_explicit_impulse_takes_off_after_landing() {
    let mut f = fixture("ImpulseUnit");
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(f.unit),
            counter: f.kick,
            delta: 1,
        }])
        .unwrap();
    let before = f.sim.spatial_pose(f.unit).unwrap();
    f.switch(1);
    assert!(f.sim.spatial_pose(f.unit).unwrap().z > before.z);
    f.advance_until_tag(f.landed, 40);
    for _ in 0..4 {
        if f.sim.spatial_pose(f.unit).unwrap().layer == Layer::Air {
            break;
        }
        f.sim.step(&[]).unwrap();
    }
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
}

#[test]
fn expired_flight_during_explicit_impulse_does_not_take_off_after_landing() {
    let mut f = fixture("ImpulseTimed");
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(f.unit),
            counter: f.kick,
            delta: 1,
        }])
        .unwrap();
    f.switch(1);
    f.advance_until_tag(f.landed, 40);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Ground);
    for _ in 0..5 {
        f.sim.step(&[]).unwrap();
        assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Ground);
    }
}

#[test]
fn unit_without_native_locomotor_lands_after_temporary_flight() {
    let mut f = fixture("NoBaseUnit");
    f.switch(1);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    f.advance_until_tag(f.landed, 50);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Ground);
}

#[test]
fn timed_ground_override_expiring_on_landing_frame_hands_off_once() {
    let mut expired = fixture("TimedGroundPlane");
    expired
        .sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(expired.unit),
            counter: expired.timer_switch,
            delta: 1,
        }])
        .unwrap();
    for frame in 0..12 {
        expired.sim.step(&[]).unwrap();
        if frame == 3 {
            let pose = expired.sim.spatial_pose(expired.unit).unwrap();
            assert_eq!(pose.layer, Layer::Air);
            assert_eq!(pose.z, SimFixed::from_bits(1_i64 << 31));
        }
    }
    assert_eq!(
        expired
            .sim
            .counter(ScopeTarget::Entity(expired.unit), expired.landings),
        Some(0),
        "expiry processed on the would-be landing frame cancels the handoff"
    );
    assert!(
        !expired
            .sim
            .has_tag(ScopeTarget::Entity(expired.unit), expired.landed)
    );
    assert_eq!(
        expired.sim.spatial_pose(expired.unit).unwrap().layer,
        Layer::Air
    );

    let mut overwritten = fixture("TimedGroundPlane");
    overwritten
        .sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(overwritten.unit),
            counter: overwritten.timer_switch,
            delta: 1,
        }])
        .unwrap();
    for _ in 0..3 {
        overwritten.sim.step(&[]).unwrap();
    }
    overwritten
        .sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(overwritten.unit),
            counter: overwritten.overwrite,
            delta: 1,
        }])
        .unwrap();
    let mut landed_frame = None;
    for frame in 0..4 {
        if overwritten
            .sim
            .spatial_pose(overwritten.unit)
            .unwrap()
            .layer
            == Layer::Ground
        {
            landed_frame = Some(frame);
            break;
        }
        overwritten.sim.step(&[]).unwrap();
    }
    assert!(
        landed_frame.is_some(),
        "same-frame replacement controller must complete the single legal handoff"
    );
    assert_eq!(
        overwritten
            .sim
            .counter(ScopeTarget::Entity(overwritten.unit), overwritten.landings),
        Some(1)
    );
    let settled = overwritten.sim.spatial_pose(overwritten.unit).unwrap();
    for _ in 0..5 {
        overwritten.sim.step(&[]).unwrap();
        assert_eq!(
            overwritten.sim.spatial_pose(overwritten.unit),
            Some(settled)
        );
    }
    assert_eq!(
        overwritten
            .sim
            .counter(ScopeTarget::Entity(overwritten.unit), overwritten.landings),
        Some(1),
        "landing must not be queued or committed twice"
    );
}

#[test]
fn refreshing_flight_status_does_not_restart_timeout_age() {
    let mut control = fixture("TimedPlane");
    let mut control_timeout_at = None;
    for frame in 0..30 {
        control.sim.step(&[]).unwrap();
        if control
            .sim
            .counter(ScopeTarget::Entity(control.unit), control.timeouts)
            == Some(1)
        {
            control_timeout_at = Some(frame);
            break;
        }
    }
    assert_eq!(control_timeout_at, Some(13));
    for _ in 0..5 {
        control.sim.step(&[]).unwrap();
    }
    assert_eq!(
        control
            .sim
            .counter(ScopeTarget::Entity(control.unit), control.timeouts),
        Some(1),
        "timeout must fire only once"
    );

    let mut refreshed = fixture("TimedPlane");
    for frame in 0..30 {
        if frame == 5 {
            refreshed
                .sim
                .step(&[Command::AddCounter {
                    target: ScopeTarget::Entity(refreshed.unit),
                    counter: refreshed.refresh,
                    delta: 1,
                }])
                .unwrap();
        } else {
            refreshed.sim.step(&[]).unwrap();
        }
        if refreshed
            .sim
            .counter(ScopeTarget::Entity(refreshed.unit), refreshed.timeouts)
            == Some(1)
        {
            assert_eq!(
                frame, 13,
                "refreshing the active controller must not reset flight age"
            );
            return;
        }
    }
    panic!("flight timeout did not fire after refreshing the active controller");
}

#[test]
fn flight_timeout_fires_once_at_fifteen_motion_frames() {
    let mut f = fixture("TimedPlane");
    for _ in 0..13 {
        f.sim.step(&[]).unwrap();
        assert_eq!(
            f.sim.counter(ScopeTarget::Entity(f.unit), f.timeouts),
            Some(0)
        );
    }
    f.sim.step(&[]).unwrap();
    assert_eq!(
        f.sim.counter(ScopeTarget::Entity(f.unit), f.timeouts),
        Some(1)
    );
    for _ in 0..5 {
        f.sim.step(&[]).unwrap();
    }
    assert_eq!(
        f.sim.counter(ScopeTarget::Entity(f.unit), f.timeouts),
        Some(1)
    );
}

#[test]
fn conflicting_flight_override_pauses_and_resumes_without_restarting_timeout() {
    let mut f = fixture("TimedPlane");
    for _ in 0..5 {
        f.sim.step(&[]).unwrap();
    }
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(f.unit),
            counter: f.conflict,
            delta: 1,
        }])
        .unwrap();
    assert!(f.sim.movement_diagnostics().iter().any(|diagnostic| {
        diagnostic.kind == MovementDiagnosticKind::ConflictingLocomotorOverrides
            && diagnostic.entity == Some(f.unit)
    }));
    let paused = f.sim.spatial_pose(f.unit).unwrap();
    for _ in 0..5 {
        f.sim.step(&[]).unwrap();
        assert_eq!(f.sim.spatial_pose(f.unit), Some(paused));
    }
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(f.unit),
            counter: f.conflict,
            delta: -1,
        }])
        .unwrap();
    for _ in 0..10 {
        if f.sim.counter(ScopeTarget::Entity(f.unit), f.timeouts) == Some(1) {
            break;
        }
        f.sim.step(&[]).unwrap();
    }
    assert_eq!(
        f.sim.counter(ScopeTarget::Entity(f.unit), f.timeouts),
        Some(1)
    );
}

#[test]
fn incompatible_dynamic_controller_reports_once_and_recovers_after_expiry() {
    let mut f = fixture("Shared");
    let original = f.sim.position(f.unit);
    f.switch(1);
    assert_eq!(
        f.sim
            .movement_diagnostics()
            .iter()
            .filter(|d| d.entity == Some(f.unit)
                && d.kind == MovementDiagnosticKind::ConflictingLocomotorOverrides)
            .count(),
        1
    );
    let order = Command::Move {
        house: HouseId(0),
        entities: vec![f.unit],
        target: cell(5, 3),
        append: false,
    };
    f.sim.step(std::slice::from_ref(&order)).unwrap();
    assert_eq!(f.sim.position(f.unit), original);
    for _ in 0..4 {
        f.sim.step(&[]).unwrap();
    }
    f.sim.step(&[order]).unwrap();
    for _ in 0..10 {
        f.sim.step(&[]).unwrap();
    }
    assert_eq!(f.sim.position(f.unit).unwrap().cell_floor(), cell(5, 3));
}
