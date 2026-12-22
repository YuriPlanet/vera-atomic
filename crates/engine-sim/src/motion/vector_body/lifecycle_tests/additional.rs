// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn removing_flight_override_returns_same_body_to_inertial_motion() {
    let ini = RULES.replace(
        "Eff_RemoveStatus(Self,Flying),Eff_ApplyStatus(Self,Falling)",
        "Eff_RemoveStatus(Self,Flying)",
    );
    let mut f = fixture(&ini);
    let handle = f.sim.registry.get(f.unit).unwrap();
    let ground = f.sim.spatial_pose(f.unit).unwrap();
    increment(&mut f.sim, f.unit, f.launch);
    increment(&mut f.sim, f.unit, f.switch);
    assert!(matches!(
        f.sim
            .entities
            .vector_bodies
            .get(handle.slot)
            .unwrap()
            .guidance,
        VectorGuidance::Waypoints(_)
    ));
    assert_eq!(
        f.sim
            .entities
            .vector_bodies
            .get(handle.slot)
            .unwrap()
            .ground_contact,
        GroundContactPolicy::HoverClamp
    );
    let before = f.sim.spatial_pose(f.unit).unwrap();
    increment(&mut f.sim, f.unit, f.switch);
    let after = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(f.sim.registry.get(f.unit), Some(handle));
    let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
    assert_eq!(body.guidance, VectorGuidance::Inertial);
    assert_eq!(body.ground_contact, GroundContactPolicy::LandToGrid);
    assert!(after.z >= before.z);
    check_membership(&f.sim, f.unit, handle, false);
    for _ in 0..40 {
        if f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed) {
            break;
        }
        f.sim.step(&[]).unwrap();
    }
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed));
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, ground.z);
    assert!(f.sim.entities.vector_bodies.get(handle.slot).is_none());
    check_membership(&f.sim, f.unit, handle, true);
}

#[test]
fn blocked_landing_precedes_timeout_when_both_occur_in_one_frame() {
    let ini = RULES
        .replace("Gravity=0.25\nLifetime=30", "Gravity=1\nLifetime=3")
        .replace("0.5,0,4,0", "0,0,2,0")
        .replace(
            "Events=Kick,BeginFlight,BeginFall,Landing",
            "Events=Kick,BeginFlight,BeginFall,Landing,Blocked,Timeout",
        )
        + "[Tag:BlockedFirst]\n[Tag:TimeoutAfterBlocked]\n\
           [Event:Blocked]\nEvent=OnLandingBlocked\nEffect=Eff_SetTag(Self,BlockedFirst,true)\n\
           [Event:Timeout]\nEvent=OnMotionTimeout\nCondition=Cond_HasTag(Self,BlockedFirst,true)\nEffect=Eff_SetTag(Self,TimeoutAfterBlocked,true)\n";
    let compiled = compile_ini("blocked-timeout.ini", &ini).unwrap();
    let blocked = compiled.symbols.tag("BlockedFirst").unwrap();
    let timeout = compiled.symbols.tag("TimeoutAfterBlocked").unwrap();
    let mut f = fixture(&ini);
    let handle = f.sim.registry.get(f.unit).unwrap();
    increment(&mut f.sim, f.unit, f.launch);
    let fill: Vec<_> = (0..6)
        .flat_map(|y| {
            (0..12).filter_map(move |x| {
                ((x, y) != (1, 2)).then_some(Command::Spawn {
                    template: f.blocker,
                    house: HouseId(0),
                    position: position(x, y),
                })
            })
        })
        .collect();
    f.sim.step(&fill).unwrap();
    assert!(!f.sim.has_tag(ScopeTarget::Entity(f.unit), blocked));
    assert!(!f.sim.has_tag(ScopeTarget::Entity(f.unit), timeout));
    f.sim.step(&[]).unwrap();
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), blocked));
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), timeout));
    assert_eq!(f.sim.registry.get(f.unit), Some(handle));
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    assert!(!f.sim.movement.has_anchor(handle));
}

#[test]
fn authored_hover_clamps_at_terrain_without_false_wall_contact() {
    let ini = RULES.replace(
        "SpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=6\nLiftRate=0.5",
        "SpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=1\nLiftRate=0.25\nGravity=1\nBlockedByTerrain=yes",
    );
    let mut f = fixture(&ini);
    let handle = f.sim.registry.get(f.unit).unwrap();
    let ground = f.sim.spatial_pose(f.unit).unwrap().z;
    increment(&mut f.sim, f.unit, f.launch);
    increment(&mut f.sim, f.unit, f.switch);
    let mut touched = false;
    for _ in 0..40 {
        let pose = f.sim.spatial_pose(f.unit).unwrap();
        let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
        assert_eq!(pose.layer, Layer::Air);
        assert_eq!(body.ground_contact, GroundContactPolicy::HoverClamp);
        assert!(!body.halted);
        assert!(pose.z >= ground);
        if pose.z == ground {
            touched = true;
            break;
        }
        f.sim.step(&[]).unwrap();
    }
    assert!(touched, "hover must reach the terrain in this profile");
    for _ in 0..3 {
        f.sim.step(&[]).unwrap();
        let pose = f.sim.spatial_pose(f.unit).unwrap();
        let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
        assert_eq!(pose.layer, Layer::Air);
        assert!(pose.z >= ground);
        assert!(!body.halted);
        assert_eq!(body.ground_contact, GroundContactPolicy::HoverClamp);
    }
    check_membership(&f.sim, f.unit, handle, false);
}

#[test]
fn ground_override_after_waypoint_flight_controls_landing_surfaces() {
    for (surfaces, water_allowed) in [
        ("Surfaces=Water", true),
        ("Surfaces=Ground", false),
        ("Surfaces=Ground|Water\nSpeedByLand=Water(0)", false),
    ] {
        let ini = RULES.replace(
            "Eff_RemoveStatus(Self,Flying),Eff_ApplyStatus(Self,Falling)",
            "Eff_RemoveStatus(Self,Flying),Eff_ApplyStatus(Self,Grounded)",
        ) + &format!(
            "[Locomotor:Landing]\nMode=Ground\nSpeedPerTick=0.78125\n{surfaces}\n\
                     [Status:Grounded]\nOverrideLocomotor=Landing\n"
        );
        let mut f = fixture_with_water(&ini, true);
        let handle = f.sim.registry.get(f.unit).unwrap();
        increment(&mut f.sim, f.unit, f.launch);
        increment(&mut f.sim, f.unit, f.switch);
        assert!(matches!(
            f.sim
                .entities
                .vector_bodies
                .get(handle.slot)
                .unwrap()
                .guidance,
            VectorGuidance::Waypoints(_)
        ));
        f.sim
            .step(&[Command::Move {
                house: HouseId(0),
                entities: vec![f.unit],
                target: cell(6, 2),
                append: false,
            }])
            .unwrap();
        for _ in 0..30 {
            let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
            if f.sim.position(f.unit) == Some(position(6, 2))
                && body.motion.velocity.x == 0
                && body.motion.velocity.y == 0
            {
                break;
            }
            f.sim.step(&[]).unwrap();
        }
        assert_eq!(f.sim.position(f.unit), Some(position(6, 2)), "{surfaces}");
        let before = f.sim.spatial_pose(f.unit).unwrap();
        increment(&mut f.sim, f.unit, f.switch);
        let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
        assert_eq!(body.guidance, VectorGuidance::Inertial, "{surfaces}");
        assert_eq!(
            body.ground_contact,
            GroundContactPolicy::LandToGrid,
            "{surfaces}"
        );
        assert_eq!(f.sim.registry.get(f.unit), Some(handle));
        assert_eq!(f.sim.position(f.unit), Some(before.position));
        for _ in 0..40 {
            if f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed) {
                break;
            }
            f.sim.step(&[]).unwrap();
        }
        assert!(
            f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed),
            "{surfaces}"
        );
        assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.persistent));
        assert!(f.sim.entities.vector_bodies.get(handle.slot).is_none());
        check_membership(&f.sim, f.unit, handle, true);
        let landing = f.sim.position(f.unit).unwrap().cell_floor();
        if water_allowed {
            assert_eq!(landing, cell(6, 2), "{surfaces}");
        } else {
            assert!(landing.x < 5, "{surfaces}: {landing:?}");
        }
    }
}
