// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{AreaShape, EventOp, LocomotorMode, RouteCycleSource, compile_ini};

#[test]
fn area_shapes_have_typed_parameters_and_reject_misplaced_fields() {
    let ini = "[SearchArea:Cone]\nRadius=8\nShape=Cone\nCosHalfAngle=0.5\n[SearchArea:Line]\nRadius=7\nShape=Line\nHalfWidth=0.25\n[SearchArea:Sphere]\nRadius=2\nShape=Sphere\n";
    let rules = compile_ini("area.ini", ini).unwrap().rules;
    assert_eq!(
        rules.search_areas[0].shape,
        AreaShape::Cone {
            cos_half_angle: 1_i64 << 31
        }
    );
    assert_eq!(
        rules.search_areas[1].shape,
        AreaShape::Line {
            half_width: 1_i64 << 30,
            stop_at_target: false
        }
    );
    assert_eq!(rules.search_areas[2].shape, AreaShape::Sphere);
    for input in [
        "[Locomotor:L]\nMode=Teleport\nSurfaces=Air\n",
        "Shape=Cone",
        "Shape=Line",
        "Shape=Sphere\nStopAtTarget=no",
        "Shape=Line\nHalfWidth=1\nStopAtTarget=garbage",
        "Shape=Cone\nCosHalfAngle=-0.1",
        "Shape=Cone\nCosHalfAngle=1.1",
        "Shape=Line\nHalfWidth=65",
        "Shape=Sphere\nHalfWidth=1",
        "Shape=Line\nHalfWidth=1\nCosHalfAngle=0.5",
    ] {
        assert!(
            compile_ini(
                "invalid.ini",
                &format!("[SearchArea:A]\nRadius=4\n{input}\n")
            )
            .is_err(),
            "{input}"
        );
    }
}

#[test]
fn flight_teleport_contact_and_collision_fields_are_typed() {
    let ini = "[Tag:Solid]\n[Tag:Crushable]\n[Filter:Enemies]\nAllowRelation=Enemy\n[Locomotor:Aircraft]\nMode=Flight\nSpeedPerTick=0.78125\nCirclingRadius=3\nBlockedByTags=Solid\nBlockedByTerrain=yes\n[Locomotor:Tank]\nMode=Ground\n[Locomotor:Warp]\nMode=Teleport\n[Entity:Wall]\nCollider.Height=2\n[Event:Contact]\nEvent=OnContact\n";
    let rules = compile_ini("motion.ini", ini).unwrap().rules;
    let flight = rules
        .locomotors
        .iter()
        .find(|l| l.mode == Some(LocomotorMode::Flight))
        .unwrap()
        .vector_motion
        .as_ref()
        .unwrap();
    assert_eq!(flight.circling_radius, 3_i64 << 32);
    assert_eq!(flight.blocked_by_tags.len(), 1);
    assert!(flight.blocked_by_terrain);
    assert!(
        rules
            .locomotors
            .iter()
            .any(|l| l.mode == Some(LocomotorMode::Teleport))
    );
    assert_eq!(rules.entities[0].collision_height, 2_i64 << 32);
    assert!(
        rules
            .events
            .iter()
            .any(|event| event.event == EventOp::Contact)
    );
    let changed = ini.replace("Collider.Height=2", "Collider.Height=3");
    assert_ne!(
        rules.to_bytes(),
        compile_ini("motion.ini", &changed)
            .unwrap()
            .rules
            .to_bytes()
    );
    for input in [
        "[Locomotor:L]\nMode=Ballistic\nCirclingRadius=2\n",
        "[Locomotor:L]\nMode=Flight\nCirclingRadius=65\n",
        "[Tag:T]\n[Locomotor:L]\nMode=Flight\nBlockedByTags=T,T\n",
        "[Locomotor:L]\nMode=Ground\nCrushTags=F\n",
        "[Entity:E]\nCollider.Height=-1\n",
    ] {
        assert!(compile_ini("invalid.ini", input).is_err(), "{input}");
    }
    let tags = (0..9).map(|n| format!("[Tag:T{n}]\n")).collect::<String>();
    let names = (0..9)
        .map(|n| format!("T{n}"))
        .collect::<Vec<_>>()
        .join(",");
    let too_many = format!("{tags}[Locomotor:L]\nMode=Flight\nBlockedByTags={names}\n");
    assert!(compile_ini("invalid.ini", &too_many).is_err());
}

const ROUTE: &str = "[Counter:Cargo]\nScope=Entity\nMin=0\nMax=3\nInitial=0\n[Filter:Source]\n[Filter:Depot]\n[Event:Fill]\nEvent=OnCustomSignal(Fill)\n[Event:Unload]\nEvent=OnCustomSignal(Unload)\n[Entity:Worker]\nCounters=Cargo\nEvents=Fill,Unload\nRouteCycle.SourceFilter=Source\nRouteCycle.SourceSignal=Fill\nRouteCycle.Counters=Cargo\nRouteCycle.DepotFilter=Depot\nRouteCycle.Signal=Unload\nRouteCycle.Period=1\n";

#[test]
fn route_entity_source_is_exclusive_and_requires_mounted_signal() {
    let rules = compile_ini("route.ini", ROUTE).unwrap().rules;
    assert!(matches!(
        rules.entities[0].route_cycle.as_ref().unwrap().source,
        RouteCycleSource::EntityFilter { .. }
    ));
    assert!(
        compile_ini(
            "route.ini",
            &ROUTE.replace("Events=Fill,Unload", "Events=Unload")
        )
        .is_err()
    );
    assert!(
        compile_ini(
            "route.ini",
            &ROUTE.replace("RouteCycle.SourceSignal=Fill\n", "")
        )
        .is_err()
    );
    let mixed =
        format!("{ROUTE}RouteCycle.Resources=Ore\n[TileResource:Ore]\nCapacity=1\nInterval=1\n");
    assert!(compile_ini("route.ini", &mixed).is_err());
    for (key, value) in [("SearchRadius", "4"), ("RescanAfterUnload", "yes")] {
        let ini = format!("{ROUTE}RouteCycle.{key}={value}\n");
        let diagnostics = compile_ini("route.ini", &ini).unwrap_err();
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains(key) && d.message.contains("Resources")),
            "{key}: {diagnostics:?}"
        );
    }
}
