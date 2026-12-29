// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const DECISIONS: &str = "
ControlFunds=Economy_Credits
ControlGarrison=Ability_EmbarkCarrier,YAPOWR
ControlHunt=Match_Asset
ControlLowFunds=0
ControlLowHealth=2500
ControlPoor=0,100,0,0
ControlShortage=0,0,100,0
ControlWounded=0,0,0,100
ControlNormal=100,0,0,0
ControlPower=Power_Supply,Power_Demand
ControlProcess=Recycling_Enter,YAGRND
ControlUnits=Control_Susceptible";

fn capture(
    h: &mut SessionHost,
    mode: &str,
    kind: &str,
    site: Option<&str>,
    options: &str,
) -> (EntityId, EntityId, Option<EntityId>) {
    start_team(h, "YURI", "Hold", &format!("OnControl={mode}"), options);
    h.start_recording().unwrap();
    deploy_yard(h);
    h.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: h.symbols().counter("Power_Supply").unwrap(),
        delta: 500,
    }])
    .unwrap();
    let plant = site.map(|kind| place_at(h, kind, 8, 1));
    let leader = spawn_at(h, "YURI", PLAYER, map_cell(19, 12));
    for _ in 0..36 {
        h.step(&[]).unwrap();
    }
    assert_eq!(h.ai_missions()[0].members, 1);
    let cell = map_cell(22, 12);
    let center = |n: i32| SimFixed::from_bits((i64::from(n) << 32) + (1 << 31));
    h.step(&[Command::Spawn {
        template: h.symbols().template(kind).unwrap(),
        house: HouseId(1),
        position: Position {
            x: center(cell.x),
            y: center(cell.y),
        },
    }])
    .unwrap();
    let victim = h
        .sim()
        .entities()
        .find(|&id| {
            h.sim().template(id) == h.symbols().template(kind)
                && h.sim().position(id).is_some_and(|v| v.cell_floor() == cell)
        })
        .expect("new target");
    for _ in 0..40 {
        if h.sim().owner(victim) == Some(PLAYER) {
            break;
        }
        h.step(&[]).unwrap();
    }
    assert_eq!(h.sim().owner(victim), Some(PLAYER), "{kind} {mode}");
    assert!(
        matches!(h.sim().owner_binding(victim),Some(engine_sim::OwnerBinding::Temporary{source,..}) if source==leader)
    );
    (leader, victim, plant)
}

fn verify(h: &mut SessionHost) {
    let recording = h.finish_recording().unwrap();
    assert_eq!(
        h.verify(&recording).unwrap().last(),
        Some(&h.sim().state_hash())
    );
}

#[test]
fn m11_l3_join_is_extra_and_control_loss_revokes_the_order() {
    for mode in ["Join", "Choose", "Hold"] {
        let mut s = session();
        let h = &mut s.host;
        let (leader, victim, _) = capture(h, mode, "FV", None, DECISIONS);
        let mut guarded = false;
        for _ in 0..10 {
            h.step(&[]).unwrap();
            guarded |= h.ai_commands().any(|(cmd,error)|error.is_none() && matches!(cmd,Command::Guard{entities,..} if entities.contains(&leader)&&entities.contains(&victim)));
        }
        assert_eq!(guarded, mode != "Hold", "{mode} {:?}", h.ai_missions());
        assert_eq!(h.ai_missions()[0].members, 1 + usize::from(guarded));
        h.step(&[Command::Despawn { entity: leader }]).unwrap();
        for _ in 0..20 {
            h.step(&[]).unwrap();
            assert!(h.ai_commands().next().is_none());
        }
        assert_eq!(h.sim().owner(victim), Some(HouseId(1)));
        assert!(h.ai_missions().iter().all(|m| m.members == 0));
        verify(h);
    }
}

#[test]
fn m11_l3_control_process_consumes_a_real_unit_and_pays_the_new_owner() {
    for mode in ["Process", "Choose"] {
        let mut s = session();
        let h = &mut s.host;
        let options = DECISIONS.replace("ControlLowFunds=0", "ControlLowFunds=1000000");
        let (_, victim, _) = capture(h, mode, "FV", Some("YAGRND"), &options);
        let money = h.symbols().counter("Economy_Credits").unwrap();
        let funds = |h: &SessionHost| h.sim().counter(ScopeTarget::House(PLAYER), money).unwrap();
        let before = funds(h);
        for _ in 0..600 {
            h.step(&[]).unwrap();
            if !h.sim().is_alive(victim) {
                break;
            }
        }
        assert!(
            !h.sim().is_alive(victim),
            "{mode} {:?}",
            h.sim().position(victim)
        );
        assert!(funds(h) > before);
        verify(h);
    }
}

#[test]
fn m11_l3_control_hunts_an_enemy_when_ordered_or_without_a_processor() {
    for mode in ["Hunt", "Process"] {
        let mut s = session();
        let h = &mut s.host;
        let (_, victim, _) = capture(h, mode, "MTNK", None, DECISIONS);
        let foe = spawn_at(h, "HTNK", HouseId(1), map_cell(25, 12));
        let hp = h.sim().health(foe).unwrap().0;
        let mut ordered = false;
        for _ in 0..100 {
            h.step(&[]).unwrap();
            ordered|=h.ai_commands().any(|(cmd,error)| error.is_none()&&matches!(cmd,Command::Attack{entities,target,..} if entities==&[victim] && *target==foe));
            if ordered && h.sim().health(foe).is_none_or(|v| v.0 < hp) {
                break;
            }
        }
        assert!(
            ordered && h.sim().health(foe).is_none_or(|v| v.0 < hp),
            "{mode} {ordered}"
        );
        verify(h);
    }
}

#[test]
fn m11_l3_control_reactor_releases_the_link_and_supplies_the_host_until_exit() {
    let mut s = session();
    let h = &mut s.host;
    let (leader, victim, plant) = capture(h, "Garrison", "INIT", Some("YAPOWR"), DECISIONS);
    let plant = plant.unwrap();
    let power = h.symbols().counter("Power_Supply").unwrap();
    let supply = |h: &SessionHost| h.sim().counter(ScopeTarget::House(PLAYER), power).unwrap();
    let before = supply(h);
    for _ in 0..600 {
        h.step(&[]).unwrap();
        if h.sim().seat_handle(plant, 0) == Some(victim) {
            break;
        }
    }
    assert_eq!(
        h.sim().seat_handle(plant, 0),
        Some(victim),
        "{:?}",
        h.sim().position(victim)
    );
    assert_eq!(h.sim().owner_link_count(leader), 0);
    assert_eq!(h.sim().owner(victim), Some(HouseId(1)));
    assert_eq!(supply(h), before + 100);
    h.step(&[request(h, plant, "Ability_ExitCarrier")]).unwrap();
    for _ in 0..5 {
        h.step(&[]).unwrap();
    }
    assert_eq!(supply(h), before);
    assert!(h.sim().position(victim).is_some());
    assert_eq!(h.sim().owner(victim), Some(HouseId(1)));
    verify(h);
}
