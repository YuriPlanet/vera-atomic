// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const COLUMN: &str = "
[Locomotor:Walk]
Mode=Ground
SpeedPerTick=0.125
[Entity:Caster]
Locomotor=Walk
Vision.Radius=5
Vitality.MaxHP=100
Targeting.Acquire=Stationary
Abilities=Shot
[Entity:Other]
Vitality.MaxHP=100
[Entity:Victim]
Vitality.MaxHP=100
[Entity:Scout]
Locomotor=Walk
[Ability:Shot]
TriggerMode=Auto
SearchArea=Range
Cooldown=30
Effects=Eff_DealDamage(Target,11)
[SearchArea:Range]
Radius=2
";

fn patrol(world: &str, fields: &str, pair: bool) -> SessionHost {
    let mut h = duel(world);
    let mut profile = PROGRAM
        .replace("0=Hold", "0=Approach,Victim,Near,1\n1=Hold")
        .replace("Transfer=yes", fields)
        .replace("StallTimeout=5", "StallTimeout=60");
    profile.push_str("\n[TargetSet:Leaders]\nTags=Caster\n[TargetSet:Others]\nTags=Other\n");
    if pair {
        profile = profile.replace("Count(Caster,1)", "Count(Caster,1),Count(Scout,1)");
        profile.push_str("\n[TargetSet:Slow]\nTags=Caster\n");
    }
    let plan = AiPlan::compile("column", &profile, h.rules(), h.symbols(), 2).unwrap();
    h.configure_ai(Some(plan)).unwrap();
    h
}

fn unit(h: &SessionHost, kind: &str) -> EntityId {
    h.sim()
        .entities()
        .find(|&id| h.sim().template(id) == h.symbols().template(kind))
        .unwrap()
}

#[test]
fn m11_l3_engagement_changes_damage_during_the_approach() {
    for (options, fires) in [
        ("EngageOnMove=yes", true),
        ("EngageOnMove=no", false),
        ("EngageOnMove=yes\nIgnoreDiversions=yes", false),
    ] {
        let mut h = patrol(COLUMN, options, false);
        let lead = unit(&h, "Caster");
        let enemy = unit(&h, "Other");
        let mut commands = Vec::new();
        for _ in 0..13 {
            h.step(&[]).unwrap();
            commands.extend(h.ai_commands().map(|(c, r)| (c.clone(), r)));
        }
        let hp = h.sim().health(enemy).unwrap().0;
        let x = h.sim().position(lead).unwrap().cell_floor().x;
        assert_eq!(hp < 100, fires, "{options} x={x}, hp={hp} {commands:?}");
        if !fires {
            assert!(x >= 1, "{commands:?}");
        }
    }
}

#[test]
fn m11_l3_enemy_fire_interrupts_only_a_responsive_column() {
    let world = COLUMN.replace("[Entity:Other]", "[Entity:Other]\nAbilities=Shot");
    for (fields, reacts) in [
        ("RegroupOnHit=yes", true),
        ("RegroupOnHit=no", false),
        ("RegroupOnHit=@Leaders", true),
        ("RegroupOnHit=@Others", false),
        ("RegroupOnHit=yes\nIgnoreDiversions=yes", false),
    ] {
        let mut h = patrol(&world, fields, false);
        let lead = unit(&h, "Caster");
        let mut orders = Vec::new();
        for _ in 0..15 {
            h.step(&[]).unwrap();
            for (cmd, rejection) in h.ai_commands() {
                if let Command::Guard { entities, .. } = cmd {
                    orders.push((entities.len(), rejection))
                }
            }
        }
        assert!(h.sim().health(lead).unwrap().0 < 100, "{fields} {orders:?}");
        assert_eq!(
            orders.iter().any(|(x, r)| *x < 2 && r.is_none()),
            reacts,
            "{fields} {orders:?}"
        );
    }
}

#[test]
fn m11_l3_weighted_center_recalls_a_fast_outlier() {
    for (weight, center) in [(1, 1), (2, 1), (4, 0)] {
        let mut h = patrol(COLUMN, &format!("Cohesion=Slow,{weight},3"), true);
        h.step(&[spawn_friendly(&h, "Scout", 2)]).unwrap();
        let scout = unit(&h, "Scout");
        let mut moves = Vec::new();
        for _ in 0..16 {
            h.step(&[]).unwrap();
            for (cmd, r) in h.ai_commands() {
                if let Command::Move { target, .. } = cmd {
                    moves.push((target.x, r))
                }
            }
        }
        assert_eq!(moves.first(), Some(&(center, None)), "{weight} {moves:?}");
        if weight == 2 {
            assert!(
                h.sim().position(scout).unwrap().cell_floor().x < 2,
                "{moves:?}"
            );
        }
    }
}

#[test]
fn m11_l3_escort_reward_is_a_map_fact_even_with_no_commander() {
    let world = format!(
        "{COLUMN}
[Counter:Reward]
Scope=House
Min=0
Max=100
Initial=0
[Event:Delivered]
Global=yes
Event=OnWatch
Watch.Scope=Entity
Watch.Edge=Enter
Watch.Rect=1,0,2,0
Watch.Limit=1
Condition=Cond_HasTag(Self,Caster)
Effect=Eff_AddCounter(OwnerHouse,Reward,1)
"
    );
    let mut h = duel(&world);
    h.start_recording().unwrap();
    let lead = unit(&h, "Caster");
    let reward = h.symbols().counter("Reward").unwrap();
    for x in [2, 0, 2] {
        h.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![lead],
            target: CellCoord { x, y: 0 },
            append: false,
        }])
        .unwrap();
        for _ in 0..32 {
            h.step(&[]).unwrap();
        }
        assert_eq!(h.sim().position(lead).unwrap().cell_floor().x, x);
        assert_eq!(
            h.sim().counter(ScopeTarget::House(HouseId(0)), reward),
            Some(1)
        );
        assert_eq!(
            h.sim().counter(ScopeTarget::House(HouseId(1)), reward),
            Some(0)
        );
    }
    let replay = h.finish_recording().unwrap();
    assert_eq!(
        h.verify(&replay).unwrap().last(),
        Some(&h.sim().state_hash())
    );
}

#[test]
fn m11_l3_neutral_counts_never_qualify_an_opponent_or_hostile_gate() {
    let world = "
[Tag:Unaligned]
[Entity:Caster]
Vision.Radius=5
[Entity:Victim]
Events=SetSide
[Entity:Other]
[Event:SetSide]
Event=OnSpawn
Effect=Eff_SetTag(OwnerHouse,Unaligned,true)
";
    for (gate, qualifies) in [
        ("Neutral,Victim,GE,1", true),
        ("Hostile,Victim,GE,1", false),
        ("Opponent", false),
    ] {
        let mut h = duel(world);
        let profile = PROGRAM
            .replace("Require=Always", &format!("Require={gate}"))
            .replace("Tactics=*", "Tactics=Idle\nNeutral=Unaligned");
        let plan = AiPlan::compile("neutral", &profile, h.rules(), h.symbols(), 2).unwrap();
        h.configure_ai(Some(plan)).unwrap();
        h.step(&[]).unwrap();
        assert_eq!(!h.ai_missions().is_empty(), qualifies, "{gate}");
    }
}

#[test]
fn m11_l3_charge_gate_crosses_the_authored_threshold() {
    let world = "
[Tag:Other]
[Entity:Caster]
Events=Start,Ready
Abilities=Activate
[Event:Start]
Event=OnSpawn
Effect=Eff_ResetTimer(Self,Ready,10)
[Event:Ready]
Event=OnCustomSignal(Ready)
Effect=Eff_SetTag(Self,Armed,true)
[Tag:Armed]
[Ability:Activate]
TriggerMode=Active
Effects=Eff_ResetTimer(Self,Ready,10)
";
    let mut h = duel(world);
    let ability = h.symbols().ability("Activate").unwrap();
    let actor = unit(&h, "Caster");
    let profile = PROGRAM
        .replace("Require=Always", "Require=Charged,Activate,7000")
        .replace("Tactics=*", "Tactics=Idle");
    let plan = AiPlan::compile("charge", &profile, h.rules(), h.symbols(), 2).unwrap();
    h.configure_ai(Some(plan)).unwrap();
    for _ in 0..10 {
        let (remaining, total, paused) = h
            .sim()
            .observe_ability_timer(HouseId(0), actor, ability, std::num::NonZeroU8::MIN)
            .unwrap();
        assert!(!paused);
        assert_eq!(total, 10);
        h.step(&[]).unwrap();
        assert_eq!(!h.ai_missions().is_empty(), remaining <= 3, "{remaining}");
        if remaining == 3 {
            return;
        }
    }
    panic!("threshold was never crossed")
}

#[test]
fn m11_l3_rejected_search_alternates_without_peeking_at_occupancy() {
    let profile = PROGRAM.replace("0=Hold", "0=Attack,Victim,Near");
    // This case needs a stationary caster with no movement component so
    // the ordinary movement receipt rejects the first attempted destination.
    let mut h = duel(WORLD);
    let plan = AiPlan::compile("denied", &profile, h.rules(), h.symbols(), 2).unwrap();
    h.configure_ai(Some(plan)).unwrap();
    let mut attempts = Vec::new();
    for _ in 0..4 {
        h.step(&[]).unwrap();
        for (cmd, rejection) in h.ai_commands() {
            if let Command::AttackMove { target, .. } = cmd {
                attempts.push((*target, rejection));
            }
        }
    }
    assert!(
        attempts.len() > 1 && attempts[0].1.is_some(),
        "{attempts:?}"
    );
    assert_ne!(attempts[0].0, attempts[1].0);
}

#[test]
fn m11_l3_invalid_squad_bindings_fail_during_compilation() {
    let h = duel(WORLD);
    for option in [
        "OnControl=Invalid",
        "OnControl=Join",
        "Cohesion=Missing,2,3",
        "RegroupOnHit=@Missing",
        "EngageOnMove=17",
        "IgnoreDiversions=sometimes",
        "Cohesion=Unit,0,1",
        "Cohesion=Unit,1,257",
    ] {
        let profile = PROGRAM.replace("Transfer=yes", option) + "\n[TargetSet:Unit]\nTags=Caster\n";
        assert!(
            AiPlan::compile("invalid", &profile, h.rules(), h.symbols(), 2).is_err(),
            "{option}"
        );
    }
}

#[test]
fn m11_l3_a_later_team_revisits_a_reported_site_even_after_hidden_loss() {
    let mut streams = Vec::new();
    for destroy in [false, true] {
        let mut h = duel(&format!("{WORLD}[Entity:Observer]\nVision.Radius=2\n"));
        let profile = PROGRAM.replace("0=Hold", "0=Attack,Observer,Near").replace(
            "TeamInterval=1",
            "TeamInterval=1\nInitialDelay=7\nRemember=Other",
        );
        let plan = AiPlan::compile("reports", &profile, h.rules(), h.symbols(), 2).unwrap();
        h.configure_ai(Some(plan)).unwrap();
        h.step(&[spawn_friendly(&h, "Observer", 1)]).unwrap();
        let observer = unit(&h, "Observer");
        let site = unit(&h, "Other");
        assert_eq!(h.sim().visible_to(HouseId(0), site, &mut 512), Ok(true));
        h.step(&[]).unwrap();
        h.step(&[Command::Despawn { entity: observer }]).unwrap();
        assert_eq!(h.sim().visible_to(HouseId(0), site, &mut 512), Ok(false));
        h.step(
            destroy
                .then_some(Command::Despawn { entity: site })
                .as_slice(),
        )
        .unwrap();
        assert!(h.ai_missions().is_empty());
        let mut stream = Vec::new();
        for _ in 0..3 {
            h.step(&[]).unwrap();
            for (cmd, _) in h.ai_commands() {
                let Command::AttackMove { target, .. } = cmd else {
                    panic!("{cmd:?}")
                };
                stream.push((*target, h.ai_work()));
            }
        }
        assert_eq!(stream.first().map(|s| s.0), Some(CellCoord { x: 3, y: 0 }));
        streams.push(stream);
    }
    assert_eq!(streams[0], streams[1]);
}

#[test]
fn m11_l3_hits_are_events_and_team_or_current_target_cannot_divert_a_column() {
    for (source, recall) in [("Other", true), ("Victim", false), ("Caster", false)] {
        let mut world = COLUMN
            .replace(
                "[Entity:Caster]",
                "[Entity:Caster]\nEvents=Repair,Start,Wound",
            )
            .replace("Radius=2", "Radius=2.5");
        if source != "Caster" {
            let name = format!("[Entity:{source}]");
            world = world.replace(&name, &format!("{name}\nAbilities=Shot"));
        }
        world.push_str(
            "
[Event:Repair]
Event=OnPostTakeDamage
Effect=Eff_Heal(Self,11)
[Event:Start]
Event=OnSpawn
Effect=Eff_ResetTimer(Self,Wound,5)
[Event:Wound]
Event=OnCustomSignal(Wound)
Effect=Eff_DealDamage(Self,11)
",
        );
        let mut h = patrol(&world, "RegroupOnHit=yes", false);
        let lead = unit(&h, "Caster");
        let actor = unit(&h, source);
        let mut reported = false;
        let mut guarded = false;
        h.start_recording().unwrap();
        for _ in 0..14 {
            h.step(&[]).unwrap();
            reported |= h
                .sim()
                .observed_impacts(HouseId(0))
                .any(|v| v == (lead, Some(actor)));
            guarded |= h
                .ai_commands()
                .any(|(cmd, e)| e.is_none() && matches!(cmd, Command::Guard { .. }));
            assert_eq!(h.sim().health(lead).unwrap().0, 100);
        }
        assert!(reported, "{source}");
        assert_eq!(guarded, recall, "{source}");
        let replay = h.finish_recording().unwrap();
        assert_eq!(
            h.verify(&replay).unwrap().last(),
            Some(&h.sim().state_hash())
        );
    }
}

#[test]
fn m11_l3_stationary_orders_retain_the_squad_response_and_replay_it() {
    for ignore in ["yes", "no"] {
        let mut h = duel(COLUMN);
        let profile = PROGRAM.replace("Transfer=yes", &format!("IgnoreDiversions={ignore}"));
        let plan = AiPlan::compile("sentry", &profile, h.rules(), h.symbols(), 2).unwrap();
        h.configure_ai(Some(plan)).unwrap();
        h.start_recording().unwrap();
        h.step(&[]).unwrap();
        assert!(h.ai_commands().any(|(cmd, e)| e.is_none()
            && matches!(cmd,Command::Guard{retaliate,..} if *retaliate==(ignore=="no"))));
        let replay = h.finish_recording().unwrap();
        assert_eq!(
            h.verify(&replay).unwrap().last(),
            Some(&h.sim().state_hash())
        );
    }
}

#[test]
fn m11_l3_spacing_is_bounded_and_sets_must_resolve() {
    let h = duel(COLUMN);
    for bad in [
        "AirMoveScale=0",
        "Stray=0",
        "RelaxedStray=65537",
        "LagScale=Unknown,3",
        "ExcludeAnchor=Absent",
        "LagScale=Slow,0",
    ] {
        let profile = format!("{PROGRAM}\n{bad}\n[TargetSet:Slow]\nTags=Scout\n");
        assert!(
            AiPlan::compile("spacing", &profile, h.rules(), h.symbols(), 2).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn m11_threat_uses_public_grid_and_stable_ties() {
    for (order, weights, expected) in [
        ("LeastThreat", "Victim:12,Other:2", "Other"),
        ("MostThreat", "Victim:12,Other:2", "Victim"),
        ("LeastThreat", "Victim:4,Other:4", "Victim"),
        ("Near", "Victim:4,Other:4", "Other"),
        ("Far", "Victim:4,Other:4", "Victim"),
    ] {
        let mut h = duel(COLUMN);
        let profile = PROGRAM
            .replace("0=Hold", &format!("0=Attack,@Sites,{order}"))
            .replace("Transfer=yes", "Transfer=no")
            + &format!(
                "\nThreatGrid=1,2,4\nThreatWeights={weights}\n[TargetSet:Sites]\nTags=Victim,Other\n"
            );
        let plan = AiPlan::compile("threat", &profile, h.rules(), h.symbols(), 2).unwrap();
        h.configure_ai(Some(plan)).unwrap();
        h.step(&[]).unwrap();
        assert_eq!(
            h.ai_missions()[0].target,
            Some(unit(&h, expected)),
            "{order}"
        );
    }
}

#[test]
fn m11_invalid_projection_and_stock_are_diagnosed() {
    let h = duel(COLUMN);
    for bad in [
        "ThreatGrid=0,2,4\nThreatWeights=Victim:1",
        "ThreatGrid=1,1,1\nThreatWeights=Victim:1,Victim:2",
        "ThreatGrid=4,0,1",
        "AttackStock=Caster,Unknown",
    ] {
        assert!(
            AiPlan::compile(
                "threat",
                &format!("{PROGRAM}\n{bad}"),
                h.rules(),
                h.symbols(),
                2
            )
            .is_err()
        );
    }
}
