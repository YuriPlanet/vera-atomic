// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn crew_follows_committed_seat_across_three_independent_inputs() {
    let packs = inputs();
    let s = packs[0].symbols.clone();
    let mut m = Match {
        sims: packs.map(new_match),
        frame: 0,
    };
    m.sims[1].set_presentation_enabled(true);
    let house = HouseId(0);
    m.step(&[spawn(&s, house, "FV", 6, 6)]);
    let host = m.sims[0].entities().next().unwrap();
    let request = |caster: engine_sim::EntityId, name| Command::RequestAbility {
        house,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    };
    let mode = |sim: &Sim, name: &str| {
        let id = s
            .iter()
            .find(|x| x.kind == RuleKind::Condition && x.name == name)
            .unwrap()
            .id;
        sim.observe_entity_condition(house, host, engine_schema::ConditionId(id), &mut 256)
            .unwrap()
    };
    for (name, gate) in [
        ("E2", "SeatRifle"),
        ("FLAKT", "SeatFlak"),
        ("SHK", "SeatShock"),
        ("DESO", "SeatRay"),
        ("INIT", "SeatJab"),
        ("SNIPE", "SeatSniper"),
        ("TANY", "SeatSeal"),
        ("BORIS", "SeatSeal"),
        ("GHOST", "SeatSeal"),
        ("VIRUS", "SeatVirus"),
        ("IVAN", "SeatBlast"),
        ("TERROR", "SeatCharge"),
        ("SENGINEER", "SeatRepair"),
        ("YENGINEER", "SeatRepair"),
        ("GI", "SeatRifle"),
        ("ENGINEER", "SeatRepair"),
        ("GGI", "SeatGuardian"),
    ] {
        assert!(mode(&m.sims[0], "SeatStandard"));
        m.step(&[spawn(&s, house, name, 5, 6)]);
        let id = m.sims[0]
            .entities()
            .find(|&e| m.sims[0].template(e) == s.template(name))
            .unwrap();
        m.step(&[request(id, "EmbarkCarrier")]);
        m.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house,
            caster: id.into(),
            cast: m.sims[0].cast_sessions(id)[0].id,
            target: AbilityTarget::Entity(host),
        }]);
        m.until(m.frame + 4);
        assert_eq!(m.sims[0].container_templates(host).count(), 1, "{name}");
        assert!(mode(&m.sims[0], gate));
        assert!(!mode(&m.sims[0], "SeatStandard"));
        m.step(&[request(host, "ExitCarrier")]);
        m.until(m.frame + 4);
        assert!(mode(&m.sims[0], "SeatStandard"));
        assert!(m.sims[0].position(id).is_some());
        m.step(&[Command::Despawn { entity: id }]);
    }
}

#[test]
fn repair_passenger_actually_restores_a_friendly_vehicle() {
    let packs = inputs();
    let s = packs[0].symbols.clone();
    let mut m = Match {
        sims: packs.map(new_match),
        frame: 0,
    };
    let house = HouseId(0);
    m.step(&[
        spawn(&s, house, "HTNK", 7, 6),
        spawn(&s, HouseId(1), "E2", 9, 6),
    ]);
    let unit = |sim: &Sim, s: &Symbols, name: &str| {
        sim.entities()
            .find(|&e| sim.template(e) == s.template(name))
            .unwrap()
    };
    let tank = unit(&m.sims[0], &s, "HTNK");
    m.until(15);
    let (hp, full) = m.sims[0].health(tank).unwrap();
    assert!(hp < full);
    let enemy = m.sims[0]
        .entities()
        .find(|&e| m.sims[0].template(e) == s.template("E2"));
    if let Some(entity) = enemy {
        m.step(&[Command::Despawn { entity }]);
    }
    m.step(&[
        spawn(&s, house, "FV", 6, 6),
        spawn(&s, house, "ENGINEER", 5, 6),
    ]);
    let caster = unit(&m.sims[0], &s, "ENGINEER");
    let host = unit(&m.sims[0], &s, "FV");
    m.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability: s.ability("EmbarkCarrier").unwrap(),
    }]);
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast: m.sims[0].cast_sessions(caster)[0].id,
        target: AbilityTarget::Entity(host),
    }]);
    m.until(120);
    assert_eq!(m.sims[0].health(tank), Some((full, full)));
}

#[test]
fn compact_motion_and_gunner_fields_match_native_declarations() {
    let src = RuleSources::read(&pack().join("yr-core/library.ini")).unwrap();
    let base = "[Tag:AttachedToSource]\n[Tag:Operator]\n[Condition:Occupied]\nOp=Cond_ContentTag(Self,0,Operator)\n[Ability:Clock]\nCooldown=10\n";
    let compile = |text: &str| {
        let mut layers = src.layers().collect::<Vec<_>>();
        layers.push(IniLayer {
            name: "common.ini",
            text: base,
        });
        layers.push(IniLayer {
            name: "host.ini",
            text,
        });
        compile_layers(&layers)
    };
    for (native, compact, explicit) in [
        (
            "[Ability:A]\nCooldown=8\nSelectCondition=Occupied\nStartCondition=Occupied\nCooldownKey=Clock",
            "[Ability:A]\nCooldown=8\nGunner.When=Occupied\nGunner.Clock=Clock",
            "[Ability:A]\nCooldown=8\n@Preset=YRGunner(Gate=Occupied,Key=Clock)",
        ),
        (
            r#"[Locomotor:Float]
Mode=Ground
RideHeight=0.46875
RideAcceleration=0.0234375
RideDamping=0.4
StraightFactor=1.5
SpeedPerTick=0.05859375
TurnSpeed=0.01953125
CornerArc=CellArc
CornerSpeedFactor=0.95
CornerArcRadius=0.38
CornerArcCut=0.7
MoveWhileTurningAngle=0
BrakeFloor=0.3
AccelFraction=0.05555555555555
BrakeFraction=0.03703703703703
SlowdownDistance=1
Surfaces=Ground|Water
SpeedByLand=Clear(0.5),Road(0.75),Rough(0.5),Water(1),Beach(0.75),Rock(0),Cliff(0),Ice(1),Paving(0.75)"#,
            "[Locomotor:Float]\nHover.Speed=6\nHover.TurnRate=5",
            "[Locomotor:Float]\n@Preset=YRHover(Speed=6,TurnRate=5)",
        ),
        (
            r#"[Locomotor:Arc]
Mode=Ballistic
SpeedPerTick=0.15625
BlockedByTerrain=yes
LaunchLink=MountArc
LaunchDelay=60
InitialAim=None
LaunchOffset=Vector3(0.5,0,0.25)
TiltDelay=0
ClimbHeight=3
ClimbPitch=0.5
RestPitch=0.25
Thrust=0.00390625
TurnSpeed=0.1
Lifetime=900
[QueueManager:RackArc]
Scope=Entity
Capacity=2
[DataLink:MountArc]
OnSourceLost=Detach
ApplyToChild=Eff_SetTag(Child,AttachedToSource,true)
RetainQueue=RackArc
ReuseDelay=10"#,
            "[Locomotor:Arc]\nStage.Forward=128\nStage.Height=54\nStage.Speed=10\nStage.Accel=1\nStage.Turn=0.6283185307\nStage.Pitch=0.25\nStage.Slots=2\nStage.Rearm=10",
            "[Locomotor:Arc]\n@Preset=YRStagedLaunch(Forward=128,Height=54,Speed=10,Accel=1,Turn=0.6283185307,Pitch=0.25,Slots=2,Rearm=10)",
        ),
    ] {
        let expected = compile(native).unwrap().rules.to_bytes();
        for text in [compact, explicit] {
            let actual = compile(text).unwrap().rules.to_bytes();
            assert!(
                actual == expected,
                "{text} first difference {:?}",
                actual.iter().zip(&expected).position(|(a, b)| a != b)
            );
        }
        let call = explicit.lines().last().unwrap();
        assert!(compile(&format!("{compact}\n{call}")).is_err());
    }
    for invalid in [
        "[Ability:A]\nCooldown=1\nGunner.When=Missing\nGunner.Clock=Clock",
        "[Ability:A]\nCooldownKey=Clock",
        "[Ability:A]\nCooldown=5\nCooldownKey=Missing",
        "[Locomotor:L]\nHover.Speed=8\nHover.TurnRate=129",
        "[Locomotor:L]\n@Preset=YRStagedLaunch(Forward=1,Height=1,Speed=1,Accel=1,Turn=0.1,Pitch=0,Slots=257,Rearm=1)",
    ] {
        assert!(compile(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn dismount_does_not_reset_the_committed_weapon_clock() {
    let packs = inputs();
    let s = packs[0].symbols.clone();
    let mut m = Match {
        sims: packs.map(new_match),
        frame: 0,
    };
    m.sims[2].set_presentation_enabled(true);
    let house = HouseId(0);
    m.step(&[spawn(&s, house, "FV", 6, 6), spawn(&s, house, "GI", 5, 6)]);
    let find = |sim: &Sim, name: &str| {
        sim.entities()
            .find(|&id| sim.template(id) == s.template(name))
            .unwrap()
    };
    let host = find(&m.sims[0], "FV");
    let caster = find(&m.sims[0], "GI");
    assert_eq!(
        m.sims[0].ability_cooldown_until(host, engine_schema::AbilityId(65535)),
        None
    );
    m.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability: s.ability("EmbarkCarrier").unwrap(),
    }]);
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast: m.sims[0].cast_sessions(caster)[0].id,
        target: AbilityTarget::Entity(host),
    }]);
    m.until(8);
    m.step(&[spawn(&s, HouseId(1), "AMCV", 10, 6)]);
    let fired = |sim: &Sim| {
        sim.presentation_events().iter().find_map(|ev| match ev {
            engine_sim::PresentationEvent::WeaponFired {
                source, ability, ..
            } if *source == host => Some(*ability),
            _ => None,
        })
    };
    while fired(&m.sims[2]).is_none() && m.frame < 80 {
        m.step(&[]);
    }
    let rifle = s.ability("FVRifle").unwrap();
    let empty = s.ability("FVPrimary").unwrap();
    assert_eq!(fired(&m.sims[2]), Some(rifle));
    let due = m.sims[0].ability_cooldown_until(host, rifle).unwrap();
    assert_eq!(m.sims[0].ability_cooldown_until(host, empty), Some(due));
    m.step(&[Command::RequestAbility {
        house,
        caster: host.into(),
        ability: s.ability("ExitCarrier").unwrap(),
    }]);
    while m.sims[0].frame() < due {
        assert_eq!(fired(&m.sims[2]), None);
        m.step(&[]);
    }
    assert_eq!(m.sims[0].container_templates(host).count(), 0);
    assert_eq!(m.sims[0].frame(), due);
    assert_eq!(fired(&m.sims[2]), Some(empty));
}
