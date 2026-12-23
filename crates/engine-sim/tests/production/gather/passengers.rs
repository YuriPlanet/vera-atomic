// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn ferry() -> String {
    String::from(
        r#"
[Entity:Worker]
Events=Enter,Rest,Leave
[Tag:DepotReady]
[Filter:OwnDepot]
RequireTags=DepotReady
Condition=Cond_SameOwner(Self,Target)
[Locomotor:Ground]
Mode=Ground
SpeedPerTick=1
[Entity:Depot]
Vitality.MaxHP=10
Container.Capacity=2
Footprint=Rect(2,2)
Tags=DepotReady
Abilities=Pack
[Ability:Pack]
TriggerMode=Active
Effects=Eff_TransformEntity(Self,Cruise,Inherit=Contents|HealthRatio)
[Entity:Cruise]
Locomotor=Ground
Vitality.MaxHP=20
Container.Capacity=2
Abilities=Dock
[Ability:Dock]
TriggerMode=Active
Effects=Eff_TransformEntity(Self,Station,Inherit=Contents)
[Entity:Station]
Blueprint=yes
Container.Capacity=2
Footprint=Rect(2,2)
[SearchArea:Home]
Radius=12
MaxTargets=1
TargetFilter=OwnDepot
IndexTag=DepotReady
[Event:Enter]
Event=OnSpawn
Effect=Eff_SearchArea(Self,Home,Board)
[Effect:Board]
Op=Eff_EnterContainer(Self,Target)
[Event:Rest]
Event=OnEnterContainer
Effect=Eff_SignalAfter(Self,Leave,10)
[Event:Leave]
Event=OnCustomSignal(Leave)
Effect=Eff_ExitContainer(Self)
"#,
    )
}

#[test]
fn passengers_stay_off_map_and_keep_timers_without_boarding_again() {
    let ini = ferry();
    for bad in [
        "Contents|Contents",
        "Contents|",
        "Seats",
        "Contents,Inherit=HealthRatio",
    ] {
        assert!(compile_ini("bad.ini", &ini.replace("Contents|HealthRatio", bad)).is_err());
    }
    let (mut sim, symbols) = setup(&ini);
    let home = sim
        .entities()
        .find(|&e| sim.template(e) == symbols.template("Depot") && sim.owner(e) == Some(HouseId(0)))
        .unwrap();
    // The worker from setup spawns before the depot. Board two fresh passengers.
    let old = sim.entities().next().unwrap();
    sim.step(&[Command::Despawn { entity: old }]).unwrap();
    let spawn = |x| Command::Spawn {
        house: HouseId(0),
        template: symbols.template("Worker").unwrap(),
        position: pos(x, 4),
    };
    sim.step(&[spawn(6), spawn(7)]).unwrap();
    let boarded = sim.frame();
    let crew = sim
        .entities()
        .filter(|&e| sim.template(e) == symbols.template("Worker"))
        .collect::<Vec<_>>();
    assert_eq!(
        sim.container_templates(home).count(),
        2,
        "{:?}",
        sim.diagnostics()
    );
    let morph = |caster: engine_sim::EntityId, a: &str| Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: symbols.ability(a).unwrap(),
    };
    sim.step(&[morph(home, "Pack")]).unwrap();
    let mobile = sim
        .entities()
        .find(|&e| sim.template(e) == symbols.template("Cruise"))
        .unwrap();
    assert_eq!(sim.container_templates(mobile).count(), 2);
    sim.step(&[morph(mobile, "Dock")]).unwrap();
    let station = sim
        .entities()
        .find(|&e| sim.template(e) == symbols.template("Station"))
        .unwrap();
    assert_eq!(sim.is_blueprint_pending(station), Some(false));
    while sim.frame() < boarded + 10 {
        assert_eq!(sim.container_templates(station).count(), 2);
        assert!(crew.iter().all(|&e| sim.spatial_pose(e).is_none()));
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.container_templates(station).count(), 0);
    assert!(crew.iter().all(|&e| sim.spatial_pose(e).is_some()));
}

#[test]
fn replacement_needs_explicit_inheritance_and_enough_space() {
    let loaded = ferry()
        .replace("[Entity:Worker]", "[Entity:Worker]\nCargoSize=3")
        .replace("Container.Capacity=2", "Container.Capacity=6");
    for ini in [
        // The replacement has enough seats by count but fails the total
        // capacity or the per-passenger constraint. Both preserve the host.
        loaded.replace("20\nContainer.Capacity=6", "20\nContainer.Capacity=5"),
        loaded.replace("Abilities=Dock", "Container.SizeLimit=2\nAbilities=Dock"),
        ferry().replace("Contents|HealthRatio", "HealthRatio"),
        ferry().replace("20\nContainer.Capacity=2", "20\nContainer.Capacity=1"),
    ] {
        let (mut sim, symbols) = setup(&ini);
        let home = sim
            .entities()
            .find(|&e| {
                sim.template(e) == symbols.template("Depot") && sim.owner(e) == Some(HouseId(0))
            })
            .unwrap();
        let spawn = |x| Command::Spawn {
            house: HouseId(0),
            template: symbols.template("Worker").unwrap(),
            position: pos(x, 4),
        };
        sim.step(&[spawn(6), spawn(7)]).unwrap();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: home.into(),
            ability: symbols.ability("Pack").unwrap(),
        }])
        .unwrap();
        assert_eq!(sim.template(home), symbols.template("Depot"));
        assert_eq!(sim.container_templates(home).count(), 2);
    }
}

#[test]
fn contents_are_addressed_by_host_without_a_map_search_or_a_second_passenger_list() {
    let ini = ferry()
        .replace("Abilities=Pack", "Abilities=Pack,Open")
        .replace("Events=Enter,Rest,Leave", "Events=Enter,Leave")
        + r#"
[Ability:Open]
TriggerMode=Active
Effects=Eff_VisitContents(Self,Notify)
[Effect:Notify]
Op=Eff_SignalAfter(Target,Leave,1)
"#;
    assert!(
        compile_ini(
            "loop.ini",
            &ini.replace(
                "Eff_SignalAfter(Target,Leave,1)",
                "Eff_VisitContents(Target,Notify)"
            )
        )
        .is_err()
    );
    let (mut sim, symbols) = setup(&ini);
    let host = |house| {
        sim.entities()
            .find(|&e| {
                sim.owner(e) == Some(HouseId(house)) && sim.template(e) == symbols.template("Depot")
            })
            .unwrap()
    };
    let (ours, theirs) = (host(0), host(1));
    let worker = |h, x| Command::Spawn {
        house: HouseId(h),
        template: symbols.template("Worker").unwrap(),
        position: pos(x, 4),
    };
    sim.step(&[worker(0, 6), worker(0, 7), worker(1, 8)])
        .unwrap();
    assert_eq!(sim.container_templates(ours).count(), 2);
    assert_eq!(sim.container_templates(theirs).count(), 1);
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ours.into(),
        ability: symbols.ability("Open").unwrap(),
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.container_templates(ours).count(),
        0,
        "{:?}",
        sim.diagnostics()
    );
    assert_eq!(sim.container_templates(theirs).count(), 1);
}
