// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

mod acceptance;
mod convoy;
mod team_behavior;

fn prepare_airlift(h: &mut SessionHost, source: &str, recording: bool) -> (EntityId, EntityId) {
    let plan = AiPlan::compile("test", source, h.rules(), h.symbols(), h.houses().len()).unwrap();
    h.configure_ai(Some(plan)).unwrap();
    if recording {
        h.start_recording().unwrap();
    }
    h.step(&[
        request(h, entity(h, "AMCV"), "AMCV_Deploy"),
        Command::RequestAbility {
            house: HouseId(1),
            caster: entity(h, "SMCV").into(),
            ability: h.symbols().ability("SMCV_Deploy").unwrap(),
        },
    ])
    .unwrap();
    place_at(h, "GAPOWR", 8, 1);
    place_at(h, "GAPILE", 11, 1);
    place_at(h, "GAWEAP", 15, 1);
    place_at(h, "GAAIRC", 10, 5);
    for (name, x, y) in [
        ("TANY", 13, 9),
        ("GGI", 14, 9),
        ("E1", 15, 9),
        ("E1", 16, 9),
        ("ORCA", 10, 10),
        ("ORCA", 12, 10),
    ] {
        spawn_at(h, name, PLAYER, map_cell(x, y));
    }
    let other = HouseId(1);
    let cell = CellCoord { x: 150, y: 56 };
    let silo = spawn_at(h, "NAMISL", other, cell);
    h.step(&[Command::RequestAbility {
        house: other,
        caster: silo.into(),
        ability: h.symbols().ability("Ability_PlaceBuilding").unwrap(),
    }])
    .unwrap();
    let cast = h.sim().cast_sessions(silo)[0].id;
    h.step(&[Command::SelectAbilityTarget {
        house: other,
        caster: silo.into(),
        cast,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Cell(cell),
    }])
    .unwrap();
    assert_eq!(h.sim().is_blueprint_pending(silo), Some(false));
    let tank = spawn_at(h, "HTNK", other, map_cell(18, 11));
    (silo, tank)
}

#[test]
fn m11_airlift_recruits_once_waits_for_physical_departure_and_unloads_before_success() {
    let profile = read("testing/ai-airlift.ini");
    verify_insertion(&profile, "Landing");
    // Optional live-import repeat. Keep every original definition and
    // isolate just the draw and starting base for this scenario.
    if let Some(file) = std::env::var_os("VERA_M11_IMPORT") {
        let source = std::fs::read_to_string(file).unwrap();
        let (library, _) = source.split_once("[Order:").unwrap();
        let (_, commander) = profile.split_once("[Commander:0]").unwrap();
        let imported = format!(
            "{library}[Commander:0]\n{}",
            commander.replace("Tactics=*", "Tactics=0CAD0DCC-G")
        );
        verify_insertion(&imported, "08DA125C-G");
    }
}

fn verify_insertion(profile: &str, name: &str) {
    let mut session = session();
    let h = &mut session.host;
    let (silo, tank) = prepare_airlift(h, profile, true);
    let cell = h.sim().position(silo).unwrap().cell_floor();
    let mut loaded = 0;
    let tanya = entity(h, "TANY");
    let mut success = false;
    let mut tethered = false;
    let mut flight = false;
    let mut escorted = false;
    let mut missing = false;
    for _ in 0..3600 {
        h.step(&[]).unwrap();
        let sim = h.sim();
        let active = h.ai_missions();
        let landing = active.iter().find(|m| m.squad == name);
        missing |= landing.is_some_and(|m| m.members == 5 && m.pending == 1);
        let aircraft = sim
            .entities()
            .find(|&id| sim.template(id) == h.symbols().template("SHAD"));
        if let Some(id) = aircraft {
            if sim.exit_tethered(id) {
                tethered = true;
                assert!(landing.is_none_or(|m| m.members < 6 && m.step == 0));
            }
            let aboard = sim.container_templates(id).count();
            loaded = loaded.max(aboard);
            if aboard == 5 {
                assert!(sim.position(tanya).is_none());
                flight |= sim.position(id).is_some_and(|v| v.cell_floor().x > 120);
            }
            if let Some(m) = landing
                && m.success
            {
                assert_eq!(m.members, 5);
                assert_eq!(aboard, 0);
                assert!(
                    sim.position(tanya)
                        .is_some_and(|v| v.cell_floor().x.abs_diff(cell.x) <= 8)
                );
                assert!(sim.is_alive(silo));
                success = true;
                break;
            }
        }
    }
    assert!(
        missing && tethered && flight && loaded == 5 && success,
        "{missing} {tethered} {flight} {loaded} {success} {:?}",
        h.ai_missions()
    );
    let mut replay = h.finish_recording().unwrap();
    let train = h.symbols().ability("SHAD_Train").unwrap();
    let mut requests = 0;
    let mut board = false;
    for index in 0..replay.frame_count() {
        for cmd in replay.frame_commands_mut(index).unwrap() {
            match cmd {
                Command::RequestAbility { ability, .. } if *ability == train => requests += 1,
                Command::Attack {
                    entities, target, ..
                } if *target == tank && entities.len() == 2 && !board => escorted = true,
                Command::DispatchAbility {
                    entities, ability, ..
                } if Some(*ability) == h.symbols().ability("Ability_EmbarkCarrier") => {
                    if !board {
                        assert_eq!(entities.len(), 5)
                    }
                    board = true;
                }
                _ => {}
            }
        }
    }
    assert_eq!(requests, 1);
    assert!(escorted && board, "escort={escorted} board={board}");
    assert_eq!(
        h.verify(&replay).unwrap().last(),
        Some(&h.sim().state_hash())
    );
}

#[test]
fn m11_airlift_loses_carrier_before_boarding_and_rechecks_production_permission() {
    // Identical starting rosters. A new craft may only be ordered by a
    // commander with permission to train the missing slot.
    for allowed in [false, true] {
        let mut session = session();
        let h = &mut session.host;
        let policy = read("testing/ai-airlift.ini").replace(
            "StallTimeout=4500",
            if allowed {
                "StallTimeout=4500\nProduce=yes"
            } else {
                "StallTimeout=480\nProduce=no"
            },
        );
        prepare_airlift(h, &policy, false);
        let first = spawn_at(h, "SHAD", PLAYER, map_cell(19, 9));
        let train = h.symbols().ability("SHAD_Train").unwrap();
        let mut formed = false;
        for _ in 0..380 {
            h.step(&[]).unwrap();
            if h.ai_missions()
                .iter()
                .any(|m| m.squad == "Landing" && m.members == 6 && m.step == 1)
            {
                formed = true;
                break;
            }
        }
        assert!(formed, "{allowed} {:?}", h.ai_missions());
        assert_eq!(h.sim().container_templates(first).count(), 0);
        h.step(&[Command::Despawn { entity: first }]).unwrap();
        let mut orders = 0;
        let mut pending = false;
        let mut replacement = None;
        for _ in 0..1800 {
            h.step(&[]).unwrap();
            for (cmd, rejection) in h.ai_commands() {
                if matches!(cmd, Command::RequestAbility { ability,.. } if *ability==train) {
                    assert!(rejection.is_none());
                    orders += 1;
                }
            }
            if let Some(m) = h.ai_missions().iter().find(|m| m.squad == "Landing") {
                assert!(!m.success);
                assert!(m.step <= 1);
                pending |= m.pending == 1;
                // The previous roster remains observable until the next decision.
                if pending && m.members == 6 {
                    let new = entity(h, "SHAD");
                    assert_ne!(first, new);
                    assert!(!h.sim().exit_tethered(new));
                    replacement = Some(new);
                    break;
                }
            } else if !allowed {
                break;
            }
        }
        assert_eq!(orders, usize::from(allowed));
        assert_eq!(pending, allowed);
        assert_eq!(replacement.is_some(), allowed);
        if !allowed {
            assert!(h.ai_missions().iter().all(|m| m.squad != "Landing"));
        }
    }
}

fn start_single(h: &mut SessionHost, roster: &str, step: &str, options: &str) {
    start_team(h, roster, step, "", options);
}

fn start_team(h: &mut SessionHost, roster: &str, step: &str, squad: &str, options: &str) {
    let profile = format!(
        "
[Force:Section]
Members=Count({roster},1)
[Script:Action]
0={step}
1=Success
2=Hold
[Squad:Team]
{squad}
Force=Section
Script=Action
Defense=yes
Max=1
Priority=1
[Tactic:Test]
Primary=Team
Tech=1
Difficulties=7
Minimum=1
Weight=1
Maximum=1
Priority=0
Require=Always
[Commander:0]
Period=2
Work=20000
Tech=10
Difficulty=1
Tactics=*
TeamInterval=60
InitialDelay=30
Retry=12
StallTimeout=900
TeamLimit=1
DefenseMinimum=1
DefenseLimit=1
FillEarliest=100
Reach=2
SuccessDelta=1
FailureDelta=-1
HistoryFactor=1
{options}"
    );
    let plan =
        AiPlan::compile("orders", &profile, h.rules(), h.symbols(), h.houses().len()).unwrap();
    h.configure_ai(Some(plan)).unwrap();
}

fn deploy_yard(h: &mut SessionHost) {
    h.step(&[request(h, entity(h, "AMCV"), "AMCV_Deploy")])
        .unwrap();
}

#[test]
fn m11_support_commits_one_and_two_stage_casts_with_the_owning_device() {
    for (device, step, charge, stages) in [
        ("NAIRON", "Support,IronCurtainSpecial", "NAIRON_Charge", 1),
        (
            "GACSPH",
            "Support,ChronoSphereSpecial,HTNK",
            "GACSPH_Charge",
            2,
        ),
    ] {
        let mut session = session();
        let h = &mut session.host;
        start_single(h, "MTNK", step, "");
        deploy_yard(h);
        h.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: h.symbols().counter("Power_Supply").unwrap(),
            delta: 500,
        }])
        .unwrap();
        let caster = place_at(h, device, 8, 1);
        let tank = entity(h, "MTNK");
        let start = h.sim().position(tank).unwrap().cell_floor();
        let stock = h.symbols().counter(charge).unwrap();
        h.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(caster),
            counter: stock,
            delta: 1,
        }])
        .unwrap();
        assert_eq!(h.sim().counter(ScopeTarget::Entity(caster), stock), Some(2));
        let mut aims = Vec::new();
        for tick in 0..64 {
            if stages == 2 && tick == 36 {
                // Never reserve the device until a spotter sees an enemy.
                assert!(aims.is_empty());
                assert!(h.sim().cast_sessions(caster).is_empty());
                assert_eq!(h.sim().counter(ScopeTarget::Entity(caster), stock), Some(2));
                spawn_at(h, "E1", PLAYER, CellCoord { x: 136, y: 66 });
            }
            h.step(&[]).unwrap();
            for (cmd, denied) in h.ai_commands() {
                assert_eq!(denied, None, "{step} {cmd:?}");
                if let Command::SelectAbilityTarget {
                    caster: actor,
                    stage,
                    target: AbilityTarget::Cell(cell),
                    ..
                } = cmd
                {
                    assert_eq!(*actor, engine_sim::AbilityCaster::Entity(caster));
                    assert_eq!(usize::from(*stage), aims.len());
                    aims.push(*cell);
                }
            }
        }
        assert_eq!(aims.len(), stages, "{step} {:?}", h.ai_missions());
        assert_eq!(aims[0], start);
        assert_eq!(h.sim().counter(ScopeTarget::Entity(caster), stock), Some(1));
        assert!(h.ai_missions()[0].success);
        if stages == 1 {
            let status = engine_schema::StatusId(named(h, RuleKind::Status, "State_IronCurtain"));
            assert!(h.sim().observe_status_remaining(tank, status).is_some());
        } else {
            let end = h.sim().position(tank).unwrap().cell_floor();
            assert_ne!(start, end);
            assert_eq!(end, aims[1]);
            assert!(
                end.x.abs_diff(139) <= 1 && end.y.abs_diff(66) <= 1,
                "{start:?} {end:?} {aims:?}"
            );
        }
    }
}

#[test]
fn m11_defensive_entry_claims_the_correct_seat_for_each_host() {
    for (occupant, building) in [("E2", "NABNKR"), ("FV", "NATBNK"), ("INIT", "YAPOWR")] {
        let mut session = session();
        let h = &mut session.host;
        start_single(
            h,
            occupant,
            &format!("Enter,Ability_EmbarkCarrier,{building}"),
            "",
        );
        deploy_yard(h);
        let host = place_at(h, building, 8, 1);
        let rider = spawn_at(h, occupant, PLAYER, map_cell(8, 5));
        for _ in 0..240 {
            h.step(&[]).unwrap();
            if h.sim().seat_handle(host, 0) == Some(rider) {
                break;
            }
        }
        assert_eq!(
            h.sim().seat_handle(host, 0),
            Some(rider),
            "{:?}",
            h.ai_missions()
        );
        assert!(h.sim().position(rider).is_none());
    }
}

#[test]
fn m11_engineer_uses_the_ordinary_capture_cast_and_changes_ownership() {
    let mut session = session();
    let h = &mut session.host;
    start_single(
        h,
        "SENGINEER",
        "Attack,NACNST,Near",
        "Interactions=Engineer_Capture",
    );
    deploy_yard(h);
    let rival = HouseId(1);
    h.step(&[Command::RequestAbility {
        house: rival,
        caster: entity(h, "SMCV").into(),
        ability: h.symbols().ability("SMCV_Deploy").unwrap(),
    }])
    .unwrap();
    let yard = entity(h, "NACNST");
    let engineer = spawn_at(h, "SENGINEER", PLAYER, CellCoord { x: 151, y: 56 });
    let mut selected = false;
    for _ in 0..180 {
        h.step(&[]).unwrap();
        for (cmd, rejection) in h.ai_commands() {
            if let Command::SelectAbilityTarget {
                caster,
                target: AbilityTarget::Entity(id),
                ..
            } = cmd
            {
                assert_eq!(rejection, None);
                assert_eq!(*caster, engine_sim::AbilityCaster::Entity(engineer));
                assert_eq!(*id, yard);
                selected = true;
            }
        }
        if !h.sim().is_alive(engineer) {
            break;
        }
    }
    assert!(selected, "{:?}", h.ai_missions());
    assert!(!h.sim().is_alive(engineer));
    assert_eq!(h.sim().owner(yard), Some(PLAYER));
}

#[test]
fn m11_script_deploy_and_scatter_change_the_world() {
    for (member, step) in [
        ("AMCV", "Deploy,SMCV_Deploy,AMCV_Deploy"),
        ("MTNK", "Scatter"),
    ] {
        let mut session = session();
        let h = &mut session.host;
        start_single(h, member, step, "");
        let actor = entity(h, member);
        let origin = h.sim().position(actor);
        let mut issued = false;
        for _ in 0..72 {
            h.step(&[]).unwrap();
            for (command, rejected) in h.ai_commands() {
                assert!(rejected.is_none(), "{step} {command:?}");
                issued |= match command {
                    Command::RequestAbility { ability, .. } => {
                        Some(*ability) == h.symbols().ability("AMCV_Deploy")
                    }
                    Command::Move { entities, .. } => entities == &[actor],
                    _ => false,
                };
            }
        }
        assert!(issued);
        if member == "AMCV" {
            assert!(!h.sim().is_alive(actor));
            assert_eq!(h.sim().owner(entity(h, "GACNST")), Some(PLAYER));
        } else {
            assert!(h.sim().is_alive(actor));
            assert_ne!(h.sim().position(actor), origin);
            assert!(h.ai_missions()[0].success);
        }
    }
}
