// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 C3: host-fire authorization, nested carriers, range/damage and ports.
use std::{path::Path, sync::Arc};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, IniLayer, RuleSources, TemplateId, compile_layers};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, InitialScene, Position,
    PresentationEvent, Sim,
};

const LAYER: &str = r#"
[Entity:C3Target]
Vitality.MaxHP=100000
Vitality.Armor=None
Vision.Radius=1
Tags=Combatant,MatchAsset

[Entity:C3Outer]
Vitality.MaxHP=100000
Vitality.Armor=Heavy
Vision.Radius=12
@Preset=YRMotorUnit(Motion=Drive4Turn5),YRVehiclePassenger(Size=6)
Container.Capacity=10
Container.SizeLimit=6
Container.FireFromHost=yes
Container.NestedFire=yes
Container.RangeBonus=4
Tags=Machine,TroopCarrier,OpenCarrier
Abilities=ExitCarrier

[Entity:C3ClosedOuter]
Vitality.MaxHP=100000
Vitality.Armor=Heavy
Vision.Radius=12
@Preset=YRMotorUnit(Motion=Drive4Turn5),YRVehiclePassenger(Size=6)
Container.Capacity=10
Container.SizeLimit=6
Container.FireFromHost=yes
Container.RangeBonus=4
Tags=Machine,TroopCarrier,OpenCarrier
Abilities=ExitCarrier
"#;

fn position_cells(x: f64, y: f64) -> Position {
    Position {
        x: SimFixed::from_bits((x * 4_294_967_296.0).round() as i64),
        y: SimFixed::from_bits((y * 4_294_967_296.0).round() as i64),
    }
}

fn center(at: CellCoord) -> Position {
    position_cells(f64::from(at.x) + 0.5, f64::from(at.y) + 0.5)
}

fn scenario() -> (Sim, engine_schema::Symbols) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack/rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    let mut layers: Vec<_> = sources.layers().collect();
    layers.push(IniLayer {
        name: "c3-hostfire.ini",
        text: LAYER,
    });
    let compiled = compile_layers(&layers).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..32)
                .flat_map(|y| (0..32).map(move |x| (CellCoord { x, y }, terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 5,
                alliance: 1,
            },
        ],
        map,
        &InitialScene::default(),
        &[],
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    (sim, compiled.symbols)
}

fn spawn_at(sim: &mut Sim, template: TemplateId, house: u32, position: Position) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(house),
        position,
    }])
    .unwrap();
    sim.entities()
        .find(|id| !before.contains(id))
        .expect("spawned entity")
}

fn spawn(sim: &mut Sim, template: TemplateId, house: u32, at: CellCoord) -> EntityId {
    spawn_at(sim, template, house, center(at))
}

fn request_targeted(
    sim: &mut Sim,
    house: HouseId,
    caster: EntityId,
    ability: AbilityId,
    target: EntityId,
) -> bool {
    sim.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let Some(cast) = sim
        .cast_sessions(caster)
        .into_iter()
        .find(|session| session.ability == ability)
        .map(|session| session.id)
    else {
        return false;
    };
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    true
}

fn load(sim: &mut Sim, house: HouseId, host: EntityId, passenger: EntityId) -> bool {
    if sim.position(passenger).is_none() {
        return true;
    }
    let Some(ability) = sim.context_cast(house, passenger, host) else {
        return false;
    };
    if !request_targeted(sim, house, passenger, ability, host) {
        return false;
    }
    for _ in 0..120 {
        sim.step(&[]).unwrap();
        if sim.position(passenger).is_none() {
            return true;
        }
    }
    false
}

fn pick_up_sling(sim: &mut Sim, house: HouseId, hind: EntityId, vehicle: EntityId) -> bool {
    let Some(ability) = sim.context_cast(house, hind, vehicle) else {
        return false;
    };
    if !request_targeted(sim, house, hind, ability, vehicle) {
        return false;
    }
    for _ in 0..240 {
        sim.step(&[]).unwrap();
        if sim.spatial_pose(vehicle).is_some()
            && sim.spatial_pose(vehicle) == sim.spatial_pose(hind)
            && sim.cast_sessions(hind).is_empty()
        {
            return true;
        }
    }
    false
}

fn fired(sim: &Sim, source: EntityId, ability: AbilityId) -> bool {
    sim.presentation_events().iter().any(|event| {
        matches!(
            event,
            PresentationEvent::WeaponFired {
                source: event_source,
                ability: event_ability,
                ..
            } if *event_source == source && *event_ability == ability
        )
    })
}

fn wait_health_below(sim: &mut Sim, target: EntityId, hp: i64, frames: usize) -> Option<i64> {
    for frame in 0..=frames {
        if let Some((current, _)) = sim.health(target)
            && current < hp
        {
            return Some(current);
        }
        if frame == frames {
            break;
        }
        sim.step(&[]).unwrap();
    }
    None
}

#[test]
fn gi_fires_only_through_a_direct_authorized_carrier_and_bonuses_apply_once() {
    // A direct port adds two cells to the deployed machine gun's five.
    {
        let (mut sim, symbols) = scenario();
        let house = HouseId(0);
        let bfrt = spawn(
            &mut sim,
            symbols.template("BFRT").unwrap(),
            0,
            CellCoord { x: 10, y: 10 },
        );
        let gi = spawn(
            &mut sim,
            symbols.template("GI").unwrap(),
            0,
            CellCoord { x: 11, y: 10 },
        );
        assert!(
            load(&mut sim, house, bfrt, gi),
            "{:?}",
            sim.ability_diagnostics()
        );
        // BFRT's six-cell sight ends before the mounted weapon's reach.
        spawn(
            &mut sim,
            symbols.template("C3Outer").unwrap(),
            0,
            CellCoord { x: 17, y: 13 },
        );
        let target = spawn_at(
            &mut sim,
            symbols.template("C3Target").unwrap(),
            1,
            center(CellCoord { x: 17, y: 10 }),
        );
        let hp = wait_health_below(&mut sim, target, 100_000, 30).expect("GI reaches 6.75 via +2");
        assert_eq!(
            hp,
            100_000 - 29,
            "25 scaled once by 1.2 with fixed-point truncation"
        );
        assert!(fired(
            &sim,
            bfrt,
            symbols.ability("GIDeployedPrimary").unwrap()
        ));
        assert!(!fired(&sim, bfrt, symbols.ability("GIPrimary").unwrap()));
    }
    // Standalone GI without the host bonus cannot reach 5.75.
    {
        let (mut sim, symbols) = scenario();
        let gi = spawn_at(
            &mut sim,
            symbols.template("GI").unwrap(),
            0,
            position_cells(10.5, 10.5),
        );
        let target = spawn_at(
            &mut sim,
            symbols.template("C3Target").unwrap(),
            1,
            center(CellCoord { x: 16, y: 10 }),
        );
        for _ in 0..30 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(target), Some((100_000, 100_000)));
        assert!(!fired(&sim, gi, symbols.ability("GIPrimary").unwrap()));
    }
    // Nested outer with +4 only passes through the direct BFRT: no double bonus.
    for (nested, target_x, expect_hit) in [(true, 16, true), (true, 19, false), (false, 16, false)]
    {
        let (mut sim, symbols) = scenario();
        let house = HouseId(0);
        let outer_name = if nested { "C3Outer" } else { "C3ClosedOuter" };
        let outer = spawn(
            &mut sim,
            symbols.template(outer_name).unwrap(),
            0,
            CellCoord { x: 10, y: 10 },
        );
        let bfrt = spawn(
            &mut sim,
            symbols.template("BFRT").unwrap(),
            0,
            CellCoord { x: 12, y: 10 },
        );
        let gi = spawn(
            &mut sim,
            symbols.template("GI").unwrap(),
            0,
            CellCoord { x: 13, y: 10 },
        );
        assert!(load(&mut sim, house, bfrt, gi), "nested={nested}");
        assert!(load(&mut sim, house, outer, bfrt), "nested={nested}");
        let target = spawn_at(
            &mut sim,
            symbols.template("C3Target").unwrap(),
            1,
            center(CellCoord { x: target_x, y: 10 }),
        );
        let start = 100_000;
        let changed = wait_health_below(&mut sim, target, start, 30);
        if expect_hit {
            assert_eq!(changed, Some(start - 29), "outer bonuses must not stack");
        } else {
            assert_eq!(changed, None, "nested={nested}, target_x={target_x}");
            assert_eq!(sim.health(target), Some((start, 100_000)));
        }
        assert!(
            !fired(&sim, bfrt, symbols.ability("BFRTPrimary").unwrap()),
            "a container body does not borrow its host port"
        );
    }
}

#[test]
fn nested_hind_sling_allows_inner_gi_but_direct_hind_passengers_and_vehicle_gunners_are_refused() {
    // GI -> BFRT -> HIND sling: the direct BFRT authorizes the GI.
    {
        let (mut sim, symbols) = scenario();
        let house = HouseId(0);
        let hind = spawn(
            &mut sim,
            symbols.template("HIND").unwrap(),
            0,
            CellCoord { x: 6, y: 12 },
        );
        let bfrt = spawn(
            &mut sim,
            symbols.template("BFRT").unwrap(),
            0,
            CellCoord { x: 8, y: 12 },
        );
        let gi = spawn(
            &mut sim,
            symbols.template("GI").unwrap(),
            0,
            CellCoord { x: 9, y: 12 },
        );
        let _target = spawn_at(
            &mut sim,
            symbols.template("C3Target").unwrap(),
            1,
            center(CellCoord { x: 11, y: 12 }),
        );
        assert!(
            load(&mut sim, house, bfrt, gi),
            "{:?}",
            sim.ability_diagnostics()
        );
        assert!(
            pick_up_sling(&mut sim, house, hind, bfrt),
            "{:?}",
            sim.ability_diagnostics()
        );
        let mut saw_gi = false;
        let mut saw_body = false;
        for _ in 0..60 {
            sim.step(&[]).unwrap();
            saw_gi |= fired(&sim, bfrt, symbols.ability("GIDeployedPrimary").unwrap());
            saw_body |= fired(&sim, bfrt, symbols.ability("BFRTPrimary").unwrap());
        }
        assert!(
            saw_gi,
            "GI fires through nested BFRT host: {:?}",
            sim.weapon_diagnostics()
        );
        assert!(
            !saw_body,
            "BFRT's own BFRTPrimary must not fire while slung"
        );
    }
    // GI directly aboard HIND: HIND has no FireFromHost.
    {
        let (mut sim, symbols) = scenario();
        let house = HouseId(0);
        let hind = spawn(
            &mut sim,
            symbols.template("HIND").unwrap(),
            0,
            CellCoord { x: 6, y: 12 },
        );
        let gi = spawn(
            &mut sim,
            symbols.template("GI").unwrap(),
            0,
            CellCoord { x: 7, y: 12 },
        );
        spawn_at(
            &mut sim,
            symbols.template("C3Target").unwrap(),
            1,
            position_cells(9.5, 12.5),
        );
        assert!(
            load(&mut sim, house, hind, gi),
            "{:?}",
            sim.ability_diagnostics()
        );
        for _ in 0..40 {
            sim.step(&[]).unwrap();
            assert!(!fired(&sim, gi, symbols.ability("GIPrimary").unwrap()));
            assert!(!fired(
                &sim,
                hind,
                symbols.ability("GIDeployedPrimary").unwrap()
            ));
        }
    }
    // Empty FV and crewed FV inside BFRT: vehicle gun never uses the outer port.
    for crew in [false, true] {
        let (mut sim, symbols) = scenario();
        let house = HouseId(0);
        let outer = spawn(
            &mut sim,
            symbols.template("C3Outer").unwrap(),
            0,
            CellCoord { x: 10, y: 10 },
        );
        let fv = spawn(
            &mut sim,
            symbols.template("FV").unwrap(),
            0,
            CellCoord { x: 11, y: 10 },
        );
        if crew {
            let gi = spawn(
                &mut sim,
                symbols.template("GI").unwrap(),
                0,
                CellCoord { x: 12, y: 10 },
            );
            assert!(
                load(&mut sim, house, fv, gi),
                "{:?}",
                sim.ability_diagnostics()
            );
        }
        let _target = spawn_at(
            &mut sim,
            symbols.template("C3Target").unwrap(),
            1,
            center(CellCoord { x: 15, y: 10 }),
        );
        assert!(
            load(&mut sim, house, outer, fv),
            "{:?}",
            sim.ability_diagnostics()
        );
        for _ in 0..60 {
            sim.step(&[]).unwrap();
            assert!(
                !sim.presentation_events().iter().any(|event| matches!(
                    event,
                    PresentationEvent::WeaponFired { source, .. } if *source == fv
                )),
                "crew={crew}: FV own gun must not fire from inside a carrier"
            );
        }
    }
}

// Rotate the host through all eight facings and verify the five alternate
// ports on the direct carrier, including altitude while slung by HIND.
#[test]
fn five_alternate_ports_follow_eight_host_facings_and_altitude() {
    let (mut sim, symbols) = scenario();
    let house = HouseId(0);
    let bfrt_t = symbols.template("BFRT").unwrap();
    let gi_t = symbols.template("GI").unwrap();
    let target_t = symbols.template("C3Target").unwrap();
    let gi_ability = symbols.ability("GIDeployedPrimary").unwrap();
    let bfrt = spawn(&mut sim, bfrt_t, 0, CellCoord { x: 12, y: 12 });
    let mut gunners = Vec::new();
    for at in [
        CellCoord { x: 10, y: 11 },
        CellCoord { x: 10, y: 12 },
        CellCoord { x: 10, y: 13 },
        CellCoord { x: 11, y: 11 },
        CellCoord { x: 11, y: 12 },
    ] {
        gunners.push(spawn(&mut sim, gi_t, 0, at));
    }
    for &gi in &gunners {
        assert!(
            load(&mut sim, house, bfrt, gi),
            "{:?}",
            sim.ability_diagnostics()
        );
    }
    spawn_at(&mut sim, target_t, 1, center(CellCoord { x: 16, y: 12 }));
    let mut ports = [false; 5];
    let mut seen_facings = std::collections::BTreeSet::new();
    let mut verify_event = |sim: &Sim, event: PresentationEvent, ports: &mut [bool; 5]| {
        let PresentationEvent::WeaponFired {
            port: Some(port),
            source,
            ability,
            source_pose,
            facing,
            ..
        } = event
        else {
            return;
        };
        if source != bfrt || ability != gi_ability {
            return;
        }
        assert!((port as usize) < 5, "port {port} out of range");
        ports[port as usize] = true;
        if facing % 8192 == 0 {
            seen_facings.insert(facing);
        }
        let base = sim.spatial_pose(bfrt).expect("host pose");
        let alt = [
            (45_i64, 190_i64, 90_i64),
            (45, -190, 90),
            (-120, 200, 80),
            (-120, -200, 80),
            (220, 0, 130),
        ];
        let (forward, left, height) = alt[port as usize];
        let expected = muzzle(base, facing, forward, left, height);
        assert_eq!(
            source_pose.z.to_bits(),
            expected.z.to_bits(),
            "port {port} height"
        );
        let dx = i128::from(source_pose.position.x.to_bits())
            - i128::from(expected.position.x.to_bits());
        let dy = i128::from(source_pose.position.y.to_bits())
            - i128::from(expected.position.y.to_bits());
        assert!(
            dx.abs() <= 1_i128 << 24 && dy.abs() <= 1_i128 << 24,
            "port {port} facing {facing}: expected {expected:?}, got {source_pose:?} (dx={dx}, dy={dy})"
        );
    };
    let destinations = [
        (CellCoord { x: 13, y: 12 }, 0_u16),
        (CellCoord { x: 14, y: 13 }, 8192),
        (CellCoord { x: 14, y: 14 }, 16384),
        (CellCoord { x: 13, y: 15 }, 24576),
        (CellCoord { x: 12, y: 15 }, 32768),
        (CellCoord { x: 11, y: 14 }, 40960),
        (CellCoord { x: 11, y: 13 }, 49152),
        (CellCoord { x: 12, y: 12 }, 57344),
    ];
    for &(destination, expected_facing) in &destinations {
        sim.step(&[Command::Move {
            house,
            entities: vec![bfrt],
            target: destination,
            append: false,
        }])
        .unwrap();
        let mut arrived = false;
        for _ in 0..120 {
            sim.step(&[]).unwrap();
            for &event in sim.presentation_events() {
                verify_event(&sim, event, &mut ports);
            }
            if sim.position(bfrt) == Some(center(destination)) {
                arrived = true;
                break;
            }
        }
        assert!(
            arrived,
            "BFRT reached {destination:?} (expected heading {expected_facing}), pos={:?}, facing={:?}",
            sim.position(bfrt),
            sim.facing(bfrt)
        );
        let mut fired_at_destination = false;
        for _ in 0..40 {
            sim.step(&[]).unwrap();
            for &event in sim.presentation_events() {
                verify_event(&sim, event, &mut ports);
                if matches!(event, PresentationEvent::WeaponFired { source, ability, .. }
                    if source == bfrt && ability == gi_ability)
                {
                    fired_at_destination = true;
                }
            }
            if fired_at_destination {
                break;
            }
        }
        assert!(
            fired_at_destination,
            "shot at {destination:?} after facing {expected_facing}"
        );
    }
    assert_eq!(ports, [true; 5], "all five ports rotate");
    assert!(
        seen_facings.len() >= 8,
        "eight host facings observed: {seen_facings:?}"
    );

    // Altitude: GI inside BFRT slung by a flying HIND adds its port height to
    // the slung BFRT's current z.
    let (mut sim, symbols) = scenario();
    let house = HouseId(0);
    let hind = spawn(
        &mut sim,
        symbols.template("HIND").unwrap(),
        0,
        CellCoord { x: 6, y: 12 },
    );
    let bfrt = spawn(
        &mut sim,
        symbols.template("BFRT").unwrap(),
        0,
        CellCoord { x: 8, y: 12 },
    );
    let gi = spawn(
        &mut sim,
        symbols.template("GI").unwrap(),
        0,
        CellCoord { x: 9, y: 12 },
    );
    spawn_at(
        &mut sim,
        symbols.template("C3Target").unwrap(),
        1,
        center(CellCoord { x: 11, y: 12 }),
    );
    assert!(
        load(&mut sim, house, bfrt, gi),
        "{:?}",
        sim.ability_diagnostics()
    );
    assert!(
        pick_up_sling(&mut sim, house, hind, bfrt),
        "{:?}",
        sim.ability_diagnostics()
    );
    let gi_ability = symbols.ability("GIDeployedPrimary").unwrap();
    let mut airborne = false;
    sim.step(&[Command::Move {
        house,
        entities: vec![hind],
        target: CellCoord { x: 12, y: 12 },
        append: false,
    }])
    .unwrap();
    for _ in 0..180 {
        sim.step(&[]).unwrap();
        let Some(host_pose) = sim.spatial_pose(bfrt) else {
            continue;
        };
        if host_pose.z.to_bits() == 0 {
            continue;
        }
        for &event in sim.presentation_events() {
            if let PresentationEvent::WeaponFired {
                port: Some(port),
                source,
                ability,
                source_pose,
                facing,
                ..
            } = event
                && source == bfrt
                && ability == gi_ability
            {
                let alt_z = [90_i64, 90, 80, 80, 130][usize::from(port) % 5] << 24;
                assert_eq!(
                    source_pose.z.to_bits(),
                    host_pose.z.to_bits() + alt_z,
                    "slung altitude adds to the BFRT base z"
                );
                let _ = facing;
                airborne = true;
            }
        }
        if airborne {
            break;
        }
    }
    assert!(
        airborne,
        "GI fired while slung at altitude: {:?}",
        sim.weapon_diagnostics()
    );
}

fn facing_components(facing: u16) -> (f64, f64) {
    let raw = match facing {
        0 => (1_i64 << 32, 0_i64),
        8192 => (1_i64 << 32, 1_i64 << 32),
        16384 => (0_i64, 1_i64 << 32),
        24576 => (-(1_i64 << 32), 1_i64 << 32),
        32768 => (-(1_i64 << 32), 0_i64),
        40960 => (-(1_i64 << 32), -(1_i64 << 32)),
        49152 => (0_i64, -(1_i64 << 32)),
        57344 => (1_i64 << 32, -(1_i64 << 32)),
        _ => {
            let mut angle = i32::from(facing as i16);
            let mut sign = 1_i64;
            if angle > 16384 {
                angle -= 32768;
                sign = -1;
            }
            if angle < -16384 {
                angle += 32768;
                sign = -1;
            }
            let (mut x, mut y) = (2_608_131_496_i64, 0_i64);
            for (shift, turn) in [
                8192, 4836, 2555, 1297, 651, 326, 163, 81, 41, 20, 10, 5, 3, 1, 1,
            ]
            .into_iter()
            .enumerate()
            {
                let direction = if angle >= 0 { 1_i64 } else { -1 };
                let next_x = x - direction * (y >> shift);
                y += direction * (x >> shift);
                x = next_x;
                angle -= direction as i32 * turn;
            }
            (x * sign, y * sign)
        }
    };
    let length = ((raw.0 as f64).powi(2) + (raw.1 as f64).powi(2)).sqrt();
    (raw.0 as f64 / length, raw.1 as f64 / length)
}

fn muzzle(
    base: engine_sim::SpatialPose,
    facing: u16,
    forward: i64,
    left: i64,
    height: i64,
) -> engine_sim::SpatialPose {
    let (fx, fy) = facing_components(facing);
    let scale = f64::from(1_u32 << 24); // one lepton in Q32.32 world bits
    let dx = ((forward as f64 * fx + left as f64 * fy) * scale).round() as i64;
    let dy = ((forward as f64 * fy - left as f64 * fx) * scale).round() as i64;
    engine_sim::SpatialPose {
        position: Position {
            x: SimFixed::from_bits(base.position.x.to_bits() + dx),
            y: SimFixed::from_bits(base.position.y.to_bits() + dy),
        },
        z: SimFixed::from_bits(base.z.to_bits() + (height << 24)),
        ..base
    }
}
