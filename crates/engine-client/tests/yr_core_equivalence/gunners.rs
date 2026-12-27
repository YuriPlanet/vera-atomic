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
        ("SPY", "SeatRifle"),
        ("PTROOP", "SeatSeal"),
        ("CCOMAND", "SeatSeal"),
        ("CIVAN", "SeatBlast"),
        ("YURI", "SeatWave"),
        ("YURIPR", "SeatPsi"),
        ("CLEG", "SeatChrono"),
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
        assert!(mode(&m.sims[0], gate), "{name} {gate}");
        let gun = matches!(gate, "SeatRifle" | "SeatFlak" | "SeatSeal" | "SeatSniper");
        let repair = gate == "SeatRepair";
        assert_eq!(
            [
                mode(&m.sims[0], "SeatGun"),
                mode(&m.sims[0], "SeatRepair"),
                mode(&m.sims[0], "SeatSpecial")
            ],
            [gun, repair, !gun && !repair],
            "{name} turret selector"
        );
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
InheritFirepower=no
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
        if native.contains("InheritFirepower=no") {
            let inherited = compile(&native.replace("InheritFirepower=no\n", ""))
                .unwrap()
                .rules
                .to_bytes();
            assert_ne!(inherited, expected);
            for text in [
                format!("{compact}\nStage.InheritPower=yes"),
                explicit.replace("Rearm=10)", "Rearm=10,InheritPower=yes)"),
            ] {
                assert_eq!(compile(&text).unwrap().rules.to_bytes(), inherited);
            }
        }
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

const BLUE: HouseId = HouseId(0);
const RED: HouseId = HouseId(1);

fn rig() -> (Match, Symbols) {
    rig_with_fog(None)
}

fn rig_with_fog(fog: Option<engine_schema::FogMode>) -> (Match, Symbols) {
    let packs = inputs();
    let s = packs[0].symbols.clone();
    let mut m = Match {
        sims: packs.map(|input| new_match_with_fog(input, fog)),
        frame: 0,
    };
    m.sims[2].set_presentation_enabled(true);
    (m, s)
}

fn by_name(m: &Match, s: &Symbols, name: &str) -> EntityId {
    let t = s.template(name).unwrap();
    m.sims[0]
        .entities()
        .find(|&e| m.sims[0].template(e) == Some(t))
        .unwrap_or_else(|| panic!("missing {name} on frame {}", m.frame))
}

fn order(s: &Symbols, id: EntityId, skill: &str) -> Command {
    Command::RequestAbility {
        house: BLUE,
        caster: id.into(),
        ability: s.ability(skill).unwrap(),
    }
}

fn target_order(m: &mut Match, s: &Symbols, id: EntityId, skill: &str, target: EntityId) {
    m.step(&[order(s, id, skill)]);
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: BLUE,
        caster: id.into(),
        cast: m.sims[0].cast_sessions(id)[0].id,
        target: AbilityTarget::Entity(target),
    }]);
}

fn mounted(crew: &str) -> (Match, Symbols, EntityId, EntityId) {
    mount(crew, rig())
}

fn mount(crew: &str, (mut m, s): (Match, Symbols)) -> (Match, Symbols, EntityId, EntityId) {
    m.step(&[spawn(&s, BLUE, "FV", 10, 10), spawn(&s, BLUE, crew, 9, 10)]);
    let host = by_name(&m, &s, "FV");
    let rider = by_name(&m, &s, crew);
    target_order(&mut m, &s, rider, "EmbarkCarrier", host);
    m.until(8);
    assert_eq!(
        m.sims[0].container_templates(host).collect::<Vec<_>>(),
        [s.template(crew).unwrap()]
    );
    (m, s, host, rider)
}

fn weapon(m: &Match, shooter: EntityId) -> Option<engine_schema::AbilityId> {
    m.sims[2]
        .presentation_events()
        .iter()
        .find_map(|ev| match ev {
            engine_sim::PresentationEvent::WeaponFired {
                source, ability, ..
            } if *source == shooter => Some(*ability),
            _ => None,
        })
}

fn volley(m: &mut Match, s: &Symbols, shooter: EntityId, key: &str, delay: u64) -> u64 {
    let limit = m.frame + 60;
    while weapon(m, shooter).is_none() && m.frame < limit {
        m.step(&[]);
    }
    let gun = s.ability(key).unwrap();
    assert_eq!(
        weapon(m, shooter),
        Some(gun),
        "{key} at {}: {:?}",
        m.frame,
        m.sims[0].diagnostics()
    );
    let due = m.sims[0].ability_cooldown_until(shooter, gun).unwrap();
    assert_eq!(due, m.sims[0].frame() + delay, "{key}");
    due
}

fn count(m: &Match, s: &Symbols, id: EntityId, name: &str) -> i64 {
    m.sims[0]
        .counter(ScopeTarget::Entity(id), s.counter(name).unwrap())
        .unwrap()
}

#[test]
fn two_mind_gunners_emit_distinct_host_centered_pulses_without_control() {
    for (crew, skill, delay, armor_loss) in
        [("YURI", "FVWave", 10, 0), ("YURIPR", "FVPulse", 50, 117)]
    {
        let (mut m, s, host, rider) = mounted(crew);
        m.step(&[
            spawn(&s, RED, "AMCV", 12, 10),
            spawn(&s, BLUE, "YENGINEER", 11, 11),
        ]);
        let tank = by_name(&m, &s, "AMCV");
        let friend = by_name(&m, &s, "YENGINEER");
        let hp = m.sims[0].health(tank).unwrap().0;
        let friend_hp = m.sims[0].health(friend);
        for _ in 0..12 {
            m.step(&[]);
            assert_eq!(weapon(&m, host), None, "beyond contact");
        }
        m.step(&[
            spawn(&s, RED, "ENGINEER", 11, 10),
            spawn(&s, RED, "SENGINEER", 6, 10),
        ]);
        let due = volley(&mut m, &s, host, skill, delay);
        assert_eq!(m.sims[0].owner_link_count(host), 0);
        assert_eq!(m.sims[0].owner_link_count(rider), 0);
        assert_eq!(m.sims[0].health(friend), friend_hp);
        assert_eq!(m.sims[0].owner(tank), Some(RED));
        assert_eq!(m.sims[0].health(tank).unwrap().0, hp - armor_loss);
        assert_eq!(
            m.sims[0].ability_cooldown_until(host, s.ability("FVPrimary").unwrap()),
            Some(due)
        );
        for (name, alive) in [("ENGINEER", false), ("SENGINEER", crew == "YURI")] {
            assert_eq!(
                m.sims[0]
                    .entities()
                    .any(|e| m.sims[0].template(e) == s.template(name)),
                alive,
                "{crew} against {name}"
            );
        }
    }
}

#[test]
fn neither_end_of_an_active_owner_link_can_board() {
    let (mut m, s) = rig();
    m.step(&[
        spawn(&s, BLUE, "YURI", 9, 10),
        spawn(&s, RED, "ENGINEER", 10, 11),
    ]);
    m.until(12);
    let source = by_name(&m, &s, "YURI");
    let thrall = by_name(&m, &s, "ENGINEER");
    m.step(&[spawn(&s, BLUE, "FV", 10, 10)]);
    let host = by_name(&m, &s, "FV");
    assert_eq!(m.sims[0].owner_link_count(source), 1);
    assert_eq!(m.sims[0].owner(thrall), Some(BLUE));
    for actor in [source, thrall] {
        assert_ne!(
            m.sims[0].context_cast(BLUE, actor, host),
            s.ability("EmbarkCarrier")
        );
        target_order(&mut m, &s, actor, "EmbarkCarrier", host);
        assert_eq!(m.sims[0].container_templates(host).count(), 0);
    }
    m.step(&[Command::Despawn { entity: thrall }]);
    assert_eq!(m.sims[0].owner_link_count(source), 0);
    target_order(&mut m, &s, source, "EmbarkCarrier", host);
    m.until(m.frame + 5);
    assert_eq!(m.sims[0].container_templates(host).count(), 1);
}

#[test]
fn silent_rifle_and_virus_seats_do_not_disclose_the_vehicle() {
    for (crew, skill, delay, revealed) in [
        ("SNIPE", "FVSniper", 60, false),
        ("VIRUS", "FVVirus", 80, false),
        ("SPY", "FVRifle", 15, true),
        ("PTROOP", "FVSeal", 10, true),
    ] {
        let (mut m, s, host, _) = mount(
            crew,
            rig_with_fog(Some(engine_schema::FogMode::ShroudAndFog)),
        );
        m.step(&[spawn(&s, RED, "CMIN", 16, 10)]);
        let victim = by_name(&m, &s, "CMIN");
        assert!(
            m.sims[0]
                .visibility_access(BLUE, victim, &mut 256)
                .unwrap()
                .visible
        );
        volley(&mut m, &s, host, skill, delay);
        assert_eq!(
            m.sims[0]
                .visibility_access(RED, host, &mut 512)
                .unwrap()
                .visible,
            revealed,
            "{crew}"
        );
        m.step(&[]);
        assert!(
            !m.sims[0]
                .visibility_access(RED, host, &mut 512)
                .unwrap()
                .visible
        );
    }
}

#[test]
fn chrono_gunner_holds_one_channel_and_releases_on_dismount_without_resetting_clock() {
    let (mut m, s, host, crew) = mounted("CLEG");
    m.step(&[spawn(&s, RED, "AMCV", 16, 10)]);
    let target = by_name(&m, &s, "AMCV");
    let due = volley(&mut m, &s, host, "FVEraser", 120);
    let initial = m.sims[0].health(target);
    let at = m.sims[0].position(target);
    let deploy = Command::RequestAbility {
        house: RED,
        caster: target.into(),
        ability: s.ability("Deploy").unwrap(),
    };
    let movement = Command::Move {
        house: RED,
        entities: vec![target],
        target: CellCoord { x: 20, y: 10 },
        append: false,
    };
    for tick in 0..=125 {
        if tick > 0 {
            m.step(match tick {
                1 => std::slice::from_ref(&movement),
                2 => std::slice::from_ref(&deploy),
                _ => &[],
            });
            assert_eq!(m.sims[0].position(target), at);
            assert_eq!(weapon(&m, host), None, "repeated shot on tick {tick}");
        }
        assert_eq!(
            m.sims[0].sustained_target(Some(BLUE), host),
            Some((s.ability("FVEraser").unwrap(), target))
        );
        assert_eq!(m.sims[0].sustained_target(Some(HouseId(2)), host), None);
        assert_eq!(count(&m, &s, target, "Displacement"), 5 * tick);
        assert_eq!(m.sims[0].health(target), initial);
        if tick == 20 {
            assert_eq!(
                m.sims[0].ability_cooldown_until(host, s.ability("FVPrimary").unwrap()),
                Some(due)
            );
        }
    }
    m.step(&[order(&s, host, "ExitCarrier")]);
    m.until(m.frame + 5);
    assert!(m.sims[0].position(crew).is_some());
    assert_eq!(m.sims[0].sustained_target(None, host), None);
    assert_eq!(count(&m, &s, target, "Displacement"), 0);
    m.step(&[deploy]);
    assert_eq!(m.sims[0].owner(by_name(&m, &s, "GACNST")), Some(RED));
}

#[test]
fn chrono_gunners_share_one_victim_and_only_the_live_primary_earns_the_price() {
    for lose_primary in [false, true] {
        let (mut m, s, host, _) = mounted("CLEG");
        m.step(&[spawn(&s, RED, "ENGINEER", 13, 10)]);
        let target = by_name(&m, &s, "ENGINEER");
        let due = volley(&mut m, &s, host, "FVEraser", 120);
        let reward = count(&m, &s, target, "StandardPrice");
        assert!(reward > 0);
        m.step(&[spawn(&s, BLUE, "CLEG", 12, 10)]);
        let helper = m.sims[0]
            .entities()
            .find(|&e| {
                m.sims[0].template(e) == s.template("CLEG") && m.sims[0].position(e).is_some()
            })
            .unwrap();
        volley(&mut m, &s, helper, "NeutronRifle", 120);
        let initial = count(&m, &s, target, "Displacement");
        m.step(&[]);
        assert_eq!(count(&m, &s, target, "Displacement"), initial + 13);
        if lose_primary {
            m.step(&[Command::Despawn { entity: host }]);
            assert_eq!(count(&m, &s, target, "Displacement"), initial + 21);
        }
        while m.sims[0].is_alive(target) && m.sims[0].frame() < due {
            m.step(&[]);
        }
        assert!(!m.sims[0].is_alive(target));
        assert_eq!(
            count(&m, &s, helper, "CombatXP"),
            if lose_primary { reward } else { 0 }
        );
        if !lose_primary {
            assert_eq!(count(&m, &s, host, "CombatXP"), reward);
        }
        assert_eq!(
            m.sims[0]
                .entities()
                .filter(|&id| m.sims[0].template(id) == s.template("WarpAway"))
                .count(),
            1
        );
    }
}

#[test]
fn a_sling_or_change_of_owner_cancels_a_held_vehicle_channel() {
    for sling in [true, false] {
        let (mut m, s, host, _) = mounted("CLEG");
        m.step(&[spawn(&s, RED, "AMCV", 16, 10)]);
        let target = by_name(&m, &s, "AMCV");
        volley(&mut m, &s, host, "FVEraser", 120);
        m.until(m.frame + 6);
        assert_eq!(count(&m, &s, target, "Displacement"), 30);
        if sling {
            m.step(&[spawn(&s, BLUE, "HIND", 9, 10)]);
            let hind = by_name(&m, &s, "HIND");
            target_order(&mut m, &s, hind, "PickUpSling", host);
            m.until(m.frame + 8);
            assert!(m.sims[0].spatial_pose(hind).is_some());
            assert_eq!(m.sims[0].spatial_pose(host), m.sims[0].spatial_pose(hind));
        } else {
            m.step(&[spawn(&s, RED, "YURI", 9, 10)]);
            m.until(m.frame + 10);
            assert_eq!(m.sims[0].owner(host), Some(RED));
        }
        assert_eq!(m.sims[0].sustained_target(None, host), None);
        assert_eq!(count(&m, &s, target, "Displacement"), 0);
        assert_eq!(m.sims[0].owner(target), Some(RED));
    }
}

#[test]
fn elite_rifle_doubles_progress_but_never_fires_each_tick() {
    let (mut m, s) = rig();
    m.step(&[spawn(&s, BLUE, "CLEG", 10, 10)]);
    let shooter = by_name(&m, &s, "CLEG");
    m.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(shooter),
        counter: s.counter("CombatXP").unwrap(),
        delta: 9000,
    }]);
    m.step(&[spawn(&s, RED, "AMCV", 14, 10)]);
    let victim = by_name(&m, &s, "AMCV");
    let elite = s.ability("NeutronRifleE").unwrap();
    let limit = m.frame + 30;
    while weapon(&m, shooter).is_none() && m.frame < limit {
        m.step(&[]);
    }
    assert_eq!(weapon(&m, shooter), Some(elite));
    let due = m.sims[0].ability_cooldown_until(shooter, elite).unwrap();
    assert_eq!(
        m.sims[0].ability_cooldown_until(shooter, s.ability("NeutronRifle").unwrap()),
        Some(due)
    );
    for tick in 1..=12 {
        m.step(&[]);
        assert_eq!(weapon(&m, shooter), None);
        assert_eq!(count(&m, &s, victim, "Displacement"), 16 * tick);
    }
}
