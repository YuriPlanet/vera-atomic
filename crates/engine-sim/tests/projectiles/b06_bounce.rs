// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-4 B06: configurable ballistic bounce uses a bounded contact normal and remaining lifetime.

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};

fn rules(bounce: &str) -> String {
    format!(
        r#"
[Locomotor:Bounce]
Mode=Ballistic
SpeedPerTick=1
Lifetime=40
BlockedByTerrain=yes
{bounce}
[Tag:Target]
[Entity:Shooter]
Vision.Radius=20
Abilities=Fire
[Entity:Shot]
Locomotor=Bounce
Events=Expire,Reach
[Entity:Dummy]
Vitality.MaxHP=1000
Tags=Target
[Filter:Enemy]
AllowRelation=Enemy
RequireTags=Target
[SearchArea:Range]
Radius=20
TargetFilter=Enemy
[Ability:Fire]
TriggerMode=Auto
SearchArea=Range
Cooldown=1000
Effects=Eff_SpawnEntity(Shot)
[Event:Expire]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)
[Event:Reach]
Event=OnReachTarget
Effect=Eff_DestroyEntity(Self)
"#
    )
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: if x == 5 { 2 } else { 0 },
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn run(bounce: &str) -> (Vec<i64>, bool) {
    let compiled = compile_ini("b06.ini", &rules(bounce)).unwrap();
    let s = compiled.symbols;
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: s.template("Shooter").unwrap(),
            house: HouseId(0),
            position: pos(1, 2),
        },
        Command::Spawn {
            template: s.template("Dummy").unwrap(),
            house: HouseId(1),
            position: pos(8, 2),
        },
    ])
    .unwrap();
    let shot_template = s.template("Shot").unwrap();
    let mut shot: Option<EntityId> = None;
    let mut xs = Vec::new();
    for _ in 0..55 {
        sim.step(&[]).unwrap();
        if shot.is_none() {
            shot = sim
                .entities()
                .find(|&id| sim.template(id) == Some(shot_template));
            continue;
        }
        if let Some(p) = shot.and_then(|id| sim.position(id)) {
            xs.push(p.x.to_bits());
        }
    }
    let alive = shot.is_some_and(|id| sim.is_alive(id));
    (xs, alive)
}

#[test]
fn bounce_reflects_once_off_closed_wall_and_expires_on_lifetime() {
    let (xs, alive) =
        run("Bounce.Count=2\nBounce.Restitution=0.5\nBounce.Loss=0.125\nBounce.MinSpeed=0.25");
    assert!(
        !alive,
        "total lifetime still terminates bounced projectile: {xs:?}"
    );
    let first = *xs.first().expect("shot launched");
    let furthest = *xs.iter().max().expect("positions");
    let peak = xs.iter().position(|&x| x == furthest).expect("peak");
    assert!(
        peak > 1,
        "projectile approaches wall before contact: {xs:?}"
    );
    assert!(furthest > first, "projectile moves toward wall");
    let after = &xs[peak..];
    assert!(after.len() > 3);
    assert!(
        after.windows(2).all(|w| w[1] <= w[0]),
        "no second bounce off same wall: {xs:?}"
    );
    let incoming = xs[peak] - xs[peak - 1];
    let outgoing = xs[peak] - xs[peak + 1];
    assert!(
        outgoing > 0 && outgoing < incoming,
        "restitution and loss reduce speed: {xs:?}"
    );
    assert!(
        !after.windows(2).any(|w| w[0] < 0 && w[1] > 0),
        "reflected velocity stays leftward: {xs:?}"
    );
}

#[test]
fn zero_bounce_or_exhausted_speed_never_reflects() {
    for bounce in [
        "",
        "Bounce.Count=1\nBounce.Restitution=0.1\nBounce.Loss=0.2\nBounce.MinSpeed=0.5",
    ] {
        let (xs, alive) = run(bounce);
        assert!(!alive);
        let first = *xs.first().unwrap();
        assert!(
            xs.windows(2).all(|w| w[1] >= w[0]),
            "no reversal for {bounce}: {xs:?}"
        );
        assert!(*xs.last().unwrap() > first || xs.len() > 1);
    }
}

#[test]
fn invalid_bounce_configuration_is_rejected() {
    for bad in [
        "Bounce.Count=17",
        "Bounce.Loss=0.1",
        "Bounce.Count=1\nBounce.Restitution=1.5",
        "Bounce.Count=1\nBounce.Loss=-0.1",
        "Bounce.Count=1\nBounce.MinSpeed=-0.1",
    ] {
        let ini = format!(
            "[Locomotor:B]\nMode=Ballistic\nSpeedPerTick=1\nLifetime=8\n{bad}\n[Entity:E]\nLocomotor=B\n"
        );
        assert!(compile_ini("bad-bounce.ini", &ini).is_err(), "{bad}");
    }
    let ground =
        "[Locomotor:B]\nMode=Ground\nSpeedPerTick=1\nBounce.Count=1\n[Entity:E]\nLocomotor=B\n";
    assert!(compile_ini("ground-bounce.ini", ground).is_err());
}
