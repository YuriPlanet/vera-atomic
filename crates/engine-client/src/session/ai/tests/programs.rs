// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const PROGRAM: &str = "
[Force:Pair]
Members=Count(Caster,1)
[Script:Protect]
0=Hold
[Squad:Reserve]
Force=Pair
Script=Protect
Max=1
Priority=1
Transfer=yes
[Squad:Counter]
Force=Pair
Script=Protect
Max=1
Priority=2
Recruit=yes
[Tactic:Idle]
Primary=Reserve
Tech=1
Difficulties=7
Minimum=1
Weight=5
Maximum=20
Priority=0
Require=Always
[Tactic:Alarm]
Primary=Counter
Tech=1
Difficulties=2
Minimum=1
Weight=1
Maximum=20
Priority=1
Require=Own,Other,GE,1
[Commander:0]
Period=1
Work=2000
Tech=1
Difficulty=1
Tactics=*
TeamInterval=1
Retry=1
StallTimeout=5
TeamLimit=3
FillEarliest=100
Reach=1
SuccessDelta=4
FailureDelta=-2
HistoryFactor=1
";

const WORLD: &str =
    "[FogOfWar]\nEnabled=yes\n[Entity:Caster]\nVision.Radius=1\n[Entity:Other]\n[Entity:Victim]\n";

fn configured(program: &str) -> SessionHost {
    // A valid local guard requires a mobile unit with an actual post.
    let mut h = duel(&WORLD.replace(
        "[Entity:Caster]",
        "[Locomotor:Patrol]\nMode=Ground\nSpeedPerTick=0.125\n[Entity:Caster]\nLocomotor=Patrol",
    ));
    let plan = AiPlan::compile("ai", program, h.rules(), h.symbols(), 2).unwrap();
    h.configure_ai(Some(plan)).unwrap();
    h
}

#[test]
fn m11_high_priority_needs_both_permissions_and_a_free_member() {
    for (change, replacement, expected) in [
        ("Priority=2", "Priority=2", true),
        ("Priority=2", "Priority=1", false),
        ("Transfer=yes", "Transfer=no", false),
        ("Recruit=yes", "Recruit=no", false),
        ("Difficulty=1", "Difficulty=2", false),
    ] {
        let mut h = configured(&PROGRAM.replace(change, replacement));
        h.step(&[]).unwrap();
        assert_eq!(h.ai_missions()[0].squad, "Reserve");
        h.step(&[Command::Spawn {
            template: h.symbols().template("Other").unwrap(),
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(3 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }])
        .unwrap();
        h.step(&[]).unwrap();
        let teams = h.ai_missions();
        assert_eq!(teams.iter().map(|m| m.members).sum::<usize>(), 1);
        assert_eq!(
            teams.iter().any(|m| m.squad == "Counter" && m.members == 1),
            expected,
            "{change} {replacement} {teams:?}"
        );
    }
}

#[test]
fn m11_hidden_changes_preserve_work_commands_and_tactic_choices() {
    let policy = PROGRAM.replace("Own,Other", "Hostile,Other");
    let mut a = configured(&policy);
    let mut b = configured(&policy);
    let hidden = b
        .sim()
        .entities()
        .find(|&id| b.sim().template(id) == b.symbols().template("Other"))
        .unwrap();
    assert_eq!(b.sim().visible_to(HouseId(0), hidden, &mut 1024), Ok(false));
    b.step(&[Command::Despawn { entity: hidden }]).unwrap();
    a.step(&[]).unwrap();
    // A human scenario command precedes AI in the merged frame.
    assert_eq!(
        a.controller.as_ref().unwrap().generated,
        b.controller.as_ref().unwrap().combined[1..]
    );
    for _ in 0..20 {
        assert_eq!(a.ai_work(), b.ai_work());
        assert_eq!(a.ai_missions(), b.ai_missions());
        assert_eq!(a.ai_missions()[0].squad, "Reserve");
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(
            a.controller.as_ref().unwrap().generated,
            b.controller.as_ref().unwrap().generated
        );
    }
}

#[test]
fn m11_same_template_checks_max_again_when_creating_the_second_team() {
    let same = PROGRAM.replace("Primary=Reserve", "Primary=Reserve\nSecondary=Reserve");
    let mut h = configured(&same);
    for _ in 0..3 {
        h.step(&[]).unwrap();
        let missions = h.ai_missions();
        assert_eq!(missions.len(), 1);
        assert!(missions[0].primary);
        assert_eq!(missions[0].members, 1);
    }
}

#[test]
fn m11_secondary_cannot_reuse_the_only_member_or_downgrade_to_primary() {
    let mut h =
        configured(&PROGRAM.replace("Primary=Reserve", "Primary=Reserve\nSecondary=Counter"));
    h.step(&[]).unwrap();
    assert!(h.ai_missions().is_empty());
}

#[test]
fn m11_library_is_distinct_from_live_team_limits_and_rejects_bad_graphs() {
    let h = duel(WORLD);
    let compile = |s: &str| AiPlan::compile("ai", s, h.rules(), h.symbols(), 2);
    for invalid in [
        PROGRAM.replace("0=Hold", "0=Jump,1\n1=Jump,0"),
        PROGRAM.replace("0=Hold", "0=Success\n1=Jump,0"),
        PROGRAM.replace("0=Hold", "1=Hold"),
        PROGRAM.replace("0=Hold", "0=Board,Missing"),
        PROGRAM.replace("Script=Protect", "Script=Unknown"),
        PROGRAM.replace("Tactics=*", "Tactics=Idle,Idle"),
        PROGRAM.replace("Difficulties=7", "Difficulties=8"),
        PROGRAM.replace("TeamLimit=3", "TeamLimit=65"),
        PROGRAM.replace("Weight=5", "Weight=21"),
        PROGRAM.replace("Always", "Neutral,Other,EQ,0"),
    ] {
        assert!(compile(&invalid).is_err(), "{invalid}")
    }
    let mut s = PROGRAM.to_owned();
    for i in 0..100 {
        s.push_str(&format!("\n[Tactic:T{i}]\nPrimary=Counter\nTech=1\nDifficulties=7\nMinimum=1\nWeight=1\nMaximum=10\nPriority=1\nRequire=Always\n"));
    }
    let mut h = configured(&s);
    h.step(&[]).unwrap();
    assert_eq!(h.ai_missions().len(), 1);
    assert_eq!(h.ai_missions()[0].squad, "Counter");
}

#[test]
fn m11_provider_loss_requires_a_real_provider_then_a_quiet_interval() {
    let mut h = duel(
        "[Entity:Caster]\nVitality.MaxHP=10\nAbilities=Sell\n[Ability:Sell]\nTriggerMode=Active\nEffects=Eff_DestroyEntity(Self)\n[Entity:Factory]\n[Entity:Other]\n[Entity:Victim]\n",
    );
    let policy = format!(
        "[TargetSet:Sites]\nTags=Factory\n{PROGRAM}\nProviders=Sites\nQuietTime=3\nStructures=Caster\nSell=Sell\nHunt=Victim"
    );
    let plan = AiPlan::compile("response", &policy, h.rules(), h.symbols(), 2).unwrap();
    h.configure_ai(Some(plan)).unwrap();
    let actor = h.sim().entities().next().unwrap();
    let factory = h.symbols().template("Factory").unwrap();
    let spawn = Command::Spawn {
        template: factory,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(3 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    for _ in 0..6 {
        h.step(&[]).unwrap();
    }
    assert!(h.sim().is_alive(actor));
    h.step(std::slice::from_ref(&spawn)).unwrap();
    for round in 0..2 {
        h.step(&[]).unwrap();
        let id = h
            .sim()
            .entities()
            .find(|&u| h.sim().template(u) == Some(factory))
            .unwrap();
        h.step(&[Command::Despawn { entity: id }]).unwrap();
        for _ in 0..2 {
            h.step(&[]).unwrap();
            assert!(h.sim().is_alive(actor));
        }
        if round == 0 {
            h.step(std::slice::from_ref(&spawn)).unwrap();
        }
    }
    h.step(&[]).unwrap();
    assert!(h.sim().is_alive(actor));
    h.step(&[]).unwrap();
    assert!(!h.sim().is_alive(actor));
    assert_eq!(h.ai_work().admitted, 1);
}

#[test]
fn m11_tactic_history_belongs_to_one_primary_and_explicit_markers_only() {
    let policy = PROGRAM
        .replace("0=Hold", "0=Success")
        .replace("TeamInterval=1", "TeamInterval=30");
    for (op, expected) in [("Success", 9), ("Guard,1", 3)] {
        let mut host = configured(&policy.replace("=Success", &format!("={op}")));
        for _ in 0..10 {
            host.step(&[]).unwrap();
        }
        assert!(host.ai_missions().is_empty());
        let controller = host.controller.as_ref().unwrap();
        assert_eq!(controller.runtime[0].director.history(0), (expected, 1));
        assert_eq!(controller.runtime[0].director.history(1), (1, 0));
    }
}

fn spawn_friendly(h: &SessionHost, name: &str, x: i64) -> Command {
    Command::Spawn {
        template: h.symbols().template(name).unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

#[test]
fn m11_unload_retries_a_blocked_exit_before_marking_success() {
    let mut h = duel(
        "
[Entity:Caster]
Container.Capacity=1
Abilities=Unload
[Entity:Other]
[Entity:Block]
[Entity:Rider]
Abilities=Board
[Ability:Board]
TriggerMode=Active
Dispatch=All
CastSteps=Seat
[CastStep:Seat]
Input=Entity
Context=yes
TargetFilter=Host
Effects=Eff_EnterContainer(Self,Target)
[Filter:Host]
RequireTags=Caster
[Ability:Unload]
TriggerMode=Active
Effects=Eff_VisitContents(Self,Exit)
[Effect:Exit]
Op=Eff_ExitContainer(Target,Blocked=Stay)
",
    );
    let s = PROGRAM
        .replace("Count(Caster,1)", "Count(Caster,1),Count(Rider,1)")
        .replace(
            "0=Hold",
            "0=Board,Board\n1=AwaitCargo\n2=Unload,Unload,Keep\n3=Success\n4=Hold",
        )
        .replace("StallTimeout=5", "StallTimeout=60");
    let plan = AiPlan::compile("blocked", &s, h.rules(), h.symbols(), 2).unwrap();
    h.configure_ai(Some(plan)).unwrap();
    let host = h.sim().entities().next().unwrap();
    h.step(&[spawn_friendly(&h, "Rider", 1)]).unwrap();
    let rider = h
        .sim()
        .entities()
        .find(|&id| h.sim().template(id) == h.symbols().template("Rider"))
        .unwrap();
    for _ in 0..6 {
        h.step(&[]).unwrap();
        if h.sim().seat_handle(host, 0) == Some(rider) {
            break;
        }
    }
    assert_eq!(h.sim().seat_handle(host, 0), Some(rider));
    h.step(&[
        spawn_friendly(&h, "Block", 1),
        spawn_friendly(&h, "Block", 2),
        spawn_friendly(&h, "Block", 4),
    ])
    .unwrap();
    let blocker = h
        .sim()
        .entities()
        .find(|&id| h.sim().position(id).is_some_and(|p| p.cell_floor().x == 1))
        .unwrap();
    let mut attempts = 0;
    for _ in 0..8 {
        h.step(&[]).unwrap();
        attempts += h.ai_work().admitted;
        assert_eq!(h.sim().seat_handle(host, 0), Some(rider));
        assert!(!h.ai_missions()[0].success);
    }
    assert!(attempts >= 2);
    h.step(&[Command::Despawn { entity: blocker }]).unwrap();
    for _ in 0..6 {
        h.step(&[]).unwrap();
    }
    assert!(h.ai_missions()[0].success);
    assert_eq!(h.sim().position(rider).unwrap().cell_floor().x, 1);
}

#[test]
fn m11_lost_sight_uses_the_last_cell_even_if_the_target_dies_in_fog() {
    for action in ["Attack,Victim,Near", "Approach,Victim,Near,1"] {
        let mut streams = Vec::new();
        for destroyed in [false, true] {
            let mut h = duel(&format!("{WORLD}[Entity:Observer]\nVision.Radius=3\n"));
            let s = PROGRAM
                .replace("0=Hold", &format!("0={action}\n1=Success"))
                .replace("StallTimeout=5", "StallTimeout=60");
            let plan = AiPlan::compile("lost", &s, h.rules(), h.symbols(), 2).unwrap();
            h.configure_ai(Some(plan)).unwrap();
            h.step(&[spawn_friendly(&h, "Observer", 1)]).unwrap();
            let find = |name| {
                h.sim()
                    .entities()
                    .find(|&id| h.sim().template(id) == h.symbols().template(name))
                    .unwrap()
            };
            let observer = find("Observer");
            let victim = find("Victim");
            assert_eq!(h.sim().visible_to(HouseId(0), victim, &mut 512), Ok(true));
            h.step(&[]).unwrap();
            h.step(&[Command::Despawn { entity: observer }]).unwrap();
            assert_eq!(h.sim().visible_to(HouseId(0), victim, &mut 512), Ok(false));
            let cmd = destroyed.then_some(Command::Despawn { entity: victim });
            h.step(cmd.as_slice()).unwrap();
            let mut stream = Vec::new();
            for _ in 0..4 {
                h.step(&[]).unwrap();
                assert!(!h.ai_missions()[0].success);
                for (cmd, _) in h.ai_commands() {
                    match cmd {
                        Command::AttackMove { target, .. } if action.starts_with("Attack,") => {
                            assert_eq!(*target, CellCoord { x: 4, y: 0 })
                        }
                        Command::Move { target, .. } if action.starts_with("Approach,") => {
                            assert_eq!(*target, CellCoord { x: 2, y: 0 })
                        }
                        _ => panic!("unexpected search for {action}: {cmd:?}"),
                    }
                    stream.push(cmd.clone());
                }
            }
            assert!(!stream.is_empty());
            streams.push(stream);
        }
        assert_eq!(streams[0], streams[1]);
    }
}

#[test]
fn m11_guard_jump_loop_yields_for_the_authored_interval() {
    let mut h = configured(&PROGRAM.replace("0=Hold", "0=Guard,3\n1=Jump,0"));
    let mut ticks = Vec::new();
    for _ in 0..14 {
        h.step(&[]).unwrap();
        for (cmd, rejection) in h.ai_commands() {
            assert_eq!(rejection, None);
            assert!(matches!(cmd, Command::Guard { .. }));
            ticks.push(h.sim().frame());
        }
    }
    // Three guard frames, then one visit for the jump, before issuing again.
    assert_eq!(ticks.len(), 3);
    assert!(ticks.windows(2).all(|w| w[1] - w[0] == 5));
    assert!(!h.ai_missions()[0].success);
}

mod posture;
