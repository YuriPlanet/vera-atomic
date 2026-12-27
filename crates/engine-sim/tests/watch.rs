// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Tests operate strictly through INI, public commands and observations.
mod test_support;
use engine_map::CellCoord;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, HouseId, ScopeTarget, Sim};
use test_support::{setup, spawn};

const FUNDS: &str = r#"
[Counter:Balance]
Scope=House
Min=0
Max=1000
Initial=0
[Counter:Supply]
Scope=House
Min=0
Max=1000
Initial=1
[Condition:Power]
Op=Cond_ValueGTE(Counter(OwnerHouse,Supply),1)
[Event:Capital]
Global=yes
Event=OnWatch
Watch.Scope=House
Condition=Cond_ValueGTE(Counter(OwnerHouse,Balance),100)
Effect=Eff_AddCounter(OwnerHouse,Rewards,1)
"#;
fn scene(src: &str, names: &[&str]) -> (Sim, Symbols) {
    let mut ini = src.to_owned();
    for name in names {
        ini.push_str(&format!(
            "\n[Counter:{name}]\nScope=House\nMin=0\nMax=10000\nInitial=0\n"
        ));
    }
    setup(&ini)
}
fn add(ids: &Symbols, h: u32, name: &str, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::House(HouseId(h)),
        counter: ids.counter(name).unwrap(),
        delta,
    }
}
fn count(sim: &Sim, ids: &Symbols, h: u32, name: &str) -> i64 {
    sim.counter(ScopeTarget::House(HouseId(h)), ids.counter(name).unwrap())
        .unwrap()
}
fn tick(sim: &mut Sim, input: &[Command]) {
    sim.step(input).unwrap();
    assert!(
        sim.diagnostics().is_empty(),
        "{} {:?}",
        sim.frame(),
        sim.diagnostics()
    );
}
fn advance(sim: &mut Sim, frames: u32) {
    for _ in 0..frames {
        tick(sim, &[])
    }
}
#[test]
fn deadlines_are_sparse_exact_and_revalidate_after_commands() {
    let (mut sim, s) = scene(
        &format!("{FUNDS}Watch.Hold=45\nWatch.Limit=1\n"),
        &["Rewards"],
    );
    advance(&mut sim, 99);
    assert_eq!(sim.watch_stats().samples, 0);
    tick(
        &mut sim,
        &[add(&s, 0, "Balance", 100), add(&s, 1, "Balance", 100)],
    );
    assert_eq!(sim.watch_stats().deadlines, 2);
    advance(&mut sim, 43);
    assert_eq!(sim.watch_stats().work, 0);
    tick(&mut sim, &[add(&s, 1, "Balance", -1)]);
    assert_eq!(sim.frame(), 144);
    assert_eq!(sim.watch_stats().deadlines, 1);
    assert_eq!(count(&sim, &s, 0, "Rewards"), 0);
    tick(&mut sim, &[add(&s, 1, "Balance", 1)]);
    assert_eq!(count(&sim, &s, 0, "Rewards"), 1);
    advance(&mut sim, 44);
    tick(&mut sim, &[add(&s, 1, "Balance", -1)]);
    assert_eq!(sim.frame(), 190);
    assert_eq!(count(&sim, &s, 1, "Rewards"), 0);
    tick(
        &mut sim,
        &[add(&s, 0, "Balance", -100), add(&s, 1, "Balance", 1)],
    );
    tick(&mut sim, &[add(&s, 0, "Balance", 100)]);
    advance(&mut sim, 45);
    assert_eq!(
        (count(&sim, &s, 0, "Rewards"), count(&sim, &s, 1, "Rewards")),
        (1, 1)
    );
}

#[test]
fn pause_and_reset_account_only_for_eligible_time() {
    for (action, expected) in [("Pause", 10), ("Reset", 12)] {
        let (mut sim, s) = scene(
            &format!("{FUNDS}Watch.Enabled=Power\nWatch.Disable={action}\nWatch.Hold=4\n"),
            &["Rewards"],
        );
        tick(&mut sim, &[add(&s, 0, "Balance", 100)]);
        advance(&mut sim, 1);
        tick(&mut sim, &[add(&s, 0, "Supply", -1)]);
        advance(&mut sim, 4);
        assert_eq!(sim.watch_stats().deadlines, 0);
        tick(&mut sim, &[add(&s, 0, "Supply", 1)]);
        advance(&mut sim, expected - 9);
        assert_eq!(count(&sim, &s, 0, "Rewards"), 0, "{action}");
        advance(&mut sim, 1);
        assert_eq!(count(&sim, &s, 0, "Rewards"), 1, "{action}");
    }
}

#[test]
fn baseline_ignores_initial_facts_and_rearms_only_on_a_new_edge() {
    for edge in ["Rise", "Fall"] {
        let (mut sim, s) = scene(
            &format!("{FUNDS}Watch.Initial=Baseline\nWatch.Edge={edge}\nWatch.Cooldown=6\n"),
            &["Rewards"],
        );
        tick(&mut sim, &[add(&s, 0, "Balance", 100)]);
        advance(&mut sim, 2);
        assert_eq!(count(&sim, &s, 0, "Rewards"), 0);
        for amount in [-100, 100, -100, 100] {
            tick(&mut sim, &[add(&s, 0, "Balance", amount)]);
            advance(&mut sim, 1);
        }
        assert_eq!(count(&sim, &s, 0, "Rewards"), 1);
        advance(&mut sim, 6);
        assert_eq!(count(&sim, &s, 0, "Rewards"), 1);
        for amount in [-100, 100] {
            tick(&mut sim, &[add(&s, 0, "Balance", amount)]);
            advance(&mut sim, 1);
        }
        assert_eq!(count(&sim, &s, 0, "Rewards"), 2);
    }
}

#[test]
fn global_quota_uses_semantic_key_order_and_no_mid_frame_pulse() {
    let (mut sim, s) = scene(
        &format!("{FUNDS}Watch.Quota=Global\nWatch.Limit=1\n"),
        &["Rewards"],
    );
    tick(
        &mut sim,
        &[add(&s, 0, "Balance", 100), add(&s, 0, "Balance", -100)],
    );
    assert_eq!(sim.watch_stats().deadlines, 0);
    tick(
        &mut sim,
        &[add(&s, 1, "Balance", 100), add(&s, 0, "Balance", 100)],
    );
    advance(&mut sim, 1);
    assert_eq!(
        (count(&sim, &s, 0, "Rewards"), count(&sim, &s, 1, "Rewards")),
        (1, 0)
    );
}

const CONTACTS: &str = r#"
[FogOfWar]
Enabled=yes
[Tag:Intel]
[Tag:Scout]
[Entity:Observer]
Vision.Radius=4
[Entity:Sensor]
Vision.IdentityRadius=3
Tags=Intel
[Entity:Guard]
Tags=Scout
Events=LostInAction
[Counter:Loss]
Scope=Entity
Min=0
Max=1
Initial=0
[Event:LostInAction]
Event=OnCounterChanged(Loss)
Effect=Eff_DestroyEntity(Self)
[Entity:Agent]
Events=Suit
Visibility.IdentityDetectorTag=Intel
[Entity:Tree]
[Event:Suit]
Event=OnSpawn
Effect=Eff_SetAppearance(Self,Template(Tree,None))
[Filter:Threat]
RequireTags=Agent
AllowRelation=Enemy
[Filter:Enemy]
AllowRelation=Enemy
"#;
fn contacts() -> (Sim, Symbols) {
    let mut ini = CONTACTS.to_owned();
    for (counter, edge, scope, filter) in [
        ("Seen", "Rise", "Visible", "Enemy"),
        ("Lost", "Fall", "Visible", "Enemy"),
        ("Known", "Rise", "Identified", "Threat"),
        ("Gone", "Death", "Visible", "Enemy"),
    ] {
        ini.push_str(&format!("\n[Event:{counter}]\nGlobal=yes\nEvent=OnWatch\nWatch.Scope={scope}\nWatch.House=0\nWatch.Edge={edge}\nWatch.Filter={filter}\nWatch.Rect=4,4,7,7\nEffect=Eff_AddCounter(OwnerHouse,{counter},1)\n"));
    }
    scene(&ini, &["Seen", "Lost", "Known", "Gone"])
}
fn ledger(sim: &Sim, s: &Symbols) -> [i64; 4] {
    ["Seen", "Lost", "Known", "Gone"].map(|n| count(sim, s, 0, n))
}
#[test]
fn a_stationary_contact_needs_actual_sight_and_shared_detection_is_not_a_second_discovery() {
    let (mut sim, s) = contacts();
    let at = |name: &str, h, x| spawn(s.template(name).unwrap(), h, x, 5);
    tick(&mut sim, &[at("Agent", 1, 5)]);
    advance(&mut sim, 1);
    let agent = sim.entities().next().unwrap();
    assert_eq!(ledger(&sim, &s), [0; 4]);
    tick(&mut sim, &[at("Observer", 0, 7)]);
    advance(&mut sim, 1);
    assert_eq!(ledger(&sim, &s), [0; 4]);
    let lookout = sim.entities().last().unwrap();
    tick(&mut sim, &[at("Sensor", 0, 4)]);
    advance(&mut sim, 1);
    assert_eq!(ledger(&sim, &s), [1, 0, 1, 0]);
    let first = sim.entities().last().unwrap();
    tick(&mut sim, &[at("Sensor", 0, 6)]);
    tick(&mut sim, &[Command::Despawn { entity: first }]);
    advance(&mut sim, 1);
    assert_eq!(ledger(&sim, &s), [1, 0, 1, 0]);
    tick(&mut sim, &[Command::Despawn { entity: lookout }]);
    advance(&mut sim, 1);
    assert_eq!(ledger(&sim, &s), [1, 1, 1, 0]);
    tick(&mut sim, &[Command::Despawn { entity: agent }]);
    advance(&mut sim, 2);
    assert_eq!(ledger(&sim, &s), [1, 1, 1, 0]);
}
#[test]
fn only_an_authorized_death_is_reported_and_reuse_gets_fresh_keys() {
    let (mut sim, s) = contacts();
    let at = |name: &str, h, x| spawn(s.template(name).unwrap(), h, x, 5);
    tick(&mut sim, &[at("Observer", 0, 7), at("Guard", 1, 5)]);
    advance(&mut sim, 1);
    assert_eq!(ledger(&sim, &s), [1, 0, 0, 0]);
    let guard = sim.entities().last().unwrap();
    tick(
        &mut sim,
        &[Command::Despawn { entity: guard }, at("Guard", 1, 5)],
    );
    advance(&mut sim, 2);
    // Administrative removal is not a confirmed death, even under full vision.
    assert_eq!(ledger(&sim, &s), [2, 1, 0, 0]);
    let replacement = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(HouseId(1)))
        .unwrap();
    assert_ne!(replacement, guard);
    tick(
        &mut sim,
        &[Command::AddCounter {
            target: ScopeTarget::Entity(replacement),
            counter: s.counter("Loss").unwrap(),
            delta: 1,
        }],
    );
    advance(&mut sim, 1);
    assert_eq!(ledger(&sim, &s), [2, 2, 0, 1]);
    tick(&mut sim, &[at("Guard", 1, 5)]);
    advance(&mut sim, 1);
    assert_eq!(ledger(&sim, &s), [3, 2, 0, 1]);
}
#[test]
fn spatial_queries_reject_absent_surfaces_observers_and_outside_rectangles() {
    for (field, scope) in [
        ("Watch.Surface=10", "Entity"),
        ("Watch.Rect=-1,0,8,8", "Entity"),
        ("Watch.House=2", "House"),
    ] {
        let ini = FUNDS.replace(
            "Watch.Scope=House",
            &format!("Watch.Scope={scope}\n{field}"),
        ) + "\n[Counter:Rewards]\nScope=House\nMin=0\nMax=123\nInitial=0\n";
        let r = compile_ini("bounds.ini", &ini).unwrap().rules;
        assert!(
            Sim::try_new_on_map(
                r,
                vec![engine_sim::HouseSetup {
                    side: 0,
                    alliance: 0
                }],
                test_support::map()
            )
            .is_err()
        );
    }
}

#[test]
fn a_narrow_zone_reports_real_crossings_not_path_intent() {
    let (mut sim, s) = scene(
        r#"
[Locomotor:Road]
Mode=Ground
SpeedPerTick=0.5
[Entity:Escort]
Locomotor=Road
Events=In,Out
[Event:In]
Event=OnWatch
Watch.Scope=Entity
Watch.Edge=Enter
Watch.Rect=4,0,4,9
Effect=Eff_AddCounter(OwnerHouse,Entered,1)
[Event:Out]
Event=OnWatch
Watch.Scope=Entity
Watch.Edge=Leave
Watch.Rect=4,0,4,9
Effect=Eff_AddCounter(OwnerHouse,Left,1)
"#,
        &["Entered", "Left"],
    );
    tick(&mut sim, &[spawn(s.template("Escort").unwrap(), 0, 1, 2)]);
    let id = sim.entities().next().unwrap();
    tick(
        &mut sim,
        &[Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: CellCoord { x: 7, y: 2 },
            append: false,
        }],
    );
    assert_eq!(count(&sim, &s, 0, "Entered"), 0);
    advance(&mut sim, 25);
    assert_eq!(
        (count(&sim, &s, 0, "Entered"), count(&sim, &s, 0, "Left")),
        (1, 1)
    );
    assert_eq!(sim.watch_stats().live_keys, 0);
}

#[test]
fn hidden_casualty_does_not_publish_a_kill_or_renew_observer_contact() {
    let (mut sim, s) = contacts();
    let unit = |name: &str, h, x| spawn(s.template(name).unwrap(), h, x, 5);
    tick(&mut sim, &[unit("Observer", 0, 7), unit("Guard", 1, 5)]);
    advance(&mut sim, 1);
    let ids: Vec<_> = sim.entities().collect();
    tick(&mut sim, &[Command::Despawn { entity: ids[0] }]);
    advance(&mut sim, 1);
    assert_eq!(ledger(&sim, &s), [1, 1, 0, 0]);
    tick(
        &mut sim,
        &[Command::AddCounter {
            target: ScopeTarget::Entity(ids[1]),
            counter: s.counter("Loss").unwrap(),
            delta: 1,
        }],
    );
    tick(&mut sim, &[unit("Observer", 0, 7)]);
    advance(&mut sim, 2);
    assert_eq!(ledger(&sim, &s), [1, 1, 0, 0]);
}

const REGION: &str = r#"
[Event:Arrived]
Global=yes
Event=OnWatch
Watch.Edge=Enter
Watch.Scope=Entity
Watch.Rect=4,4,6,6
Effect=Eff_AddCounter(OwnerHouse,Arrivals,1)
[Event:Left]
Global=yes
Event=OnWatch
Watch.Edge=Leave
Watch.Scope=Entity
Watch.Rect=4,4,6,6
Effect=Eff_AddCounter(OwnerHouse,Departures,1)
"#;
#[test]
fn pending_plan_neither_enters_the_region_nor_creates_an_exit_on_cancellation() {
    let plan = r#"
[Entity:Plan]
Blueprint=yes
Footprint=Offset(0,0)
Abilities=Place
[Ability:Place]
TriggerMode=Active
CastSteps=Choose
[CastStep:Choose]
Input=Cell
Effects=Eff_PlaceBlueprintAt(Self,TargetCell)
"#;
    let (mut sim, s) = scene(&format!("{REGION}{plan}"), &["Arrivals", "Departures"]);
    let pending = spawn(s.template("Plan").unwrap(), 0, 4, 5);
    tick(&mut sim, std::slice::from_ref(&pending));
    let id = sim.entities().next().unwrap();
    tick(&mut sim, &[Command::Despawn { entity: id }, pending]);
    assert_eq!(count(&sim, &s, 0, "Arrivals"), 0);
    assert_eq!(count(&sim, &s, 0, "Departures"), 0);
    let id = sim.entities().next().unwrap();
    tick(
        &mut sim,
        &[Command::RequestAbility {
            house: HouseId(0),
            caster: id.into(),
            ability: s.ability("Place").unwrap(),
        }],
    );
    let cast = sim.cast_sessions(id).into_iter().next().unwrap().id;
    tick(
        &mut sim,
        &[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: id.into(),
            cast,
            target: engine_sim::AbilityTarget::Cell(CellCoord { x: 6, y: 6 }),
        }],
    );
    assert_eq!(count(&sim, &s, 0, "Arrivals"), 1);
    assert_eq!(count(&sim, &s, 0, "Departures"), 0);
}

#[test]
fn an_in_place_form_change_does_not_create_a_crossing() {
    let forms = r#"
[Entity:Walker]
Abilities=Stop
[Entity:Camp]
[Ability:Stop]
TriggerMode=Active
Effects=Eff_TransformEntity(Self,Camp,Inherit=InPlace)
"#;
    let (mut sim, s) = scene(&format!("{REGION}{forms}"), &["Arrivals", "Departures"]);
    tick(&mut sim, &[spawn(s.template("Walker").unwrap(), 0, 5, 5)]);
    let id = sim.entities().next().unwrap();
    tick(
        &mut sim,
        &[Command::RequestAbility {
            house: HouseId(0),
            caster: id.into(),
            ability: s.ability("Stop").unwrap(),
        }],
    );
    assert_eq!(sim.template(id), s.template("Camp"));
    assert_eq!(count(&sim, &s, 0, "Arrivals"), 1);
    assert_eq!(count(&sim, &s, 0, "Departures"), 0);
}

#[test]
fn teleport_counts_endpoints_without_a_phantom_crossing() {
    let warp = r#"
[Locomotor:Warp]
Mode=Teleport
[Entity:Runner]
Locomotor=Warp
"#;
    let (mut sim, s) = scene(&format!("{REGION}{warp}"), &["Arrivals", "Departures"]);
    tick(&mut sim, &[spawn(s.template("Runner").unwrap(), 0, 2, 5)]);
    let id = sim.entities().next().unwrap();
    for (x, entered, left) in [(9, 0, 0), (4, 1, 0), (7, 1, 1)] {
        tick(
            &mut sim,
            &[Command::Move {
                house: HouseId(0),
                entities: vec![id],
                target: CellCoord { x, y: 5 },
                append: false,
            }],
        );
        advance(&mut sim, 2);
        assert_eq!(
            sim.position(id).unwrap().cell_floor(),
            CellCoord { x, y: 5 }
        );
        assert_eq!(
            (
                count(&sim, &s, 0, "Arrivals"),
                count(&sim, &s, 0, "Departures")
            ),
            (entered, left)
        );
    }
}

#[test]
fn global_dispatch_and_field_dependencies_survive_renaming() {
    let ini = r#"
[Counter:Clock]
Scope=Global
Min=0
Max=8
Initial=0
[Counter:Result]
Scope=Global
Min=0
Max=5
Initial=0
[Event:Zulu]
Event=OnWatch
Global=yes
Watch.Scope=Global
Condition=Cond_ValueGTE(Counter(Global,Clock),1)
Effect=Eff_AddCounter(Global,Result,-2)
[Event:Beta]
Event=OnWatch
Global=yes
Watch.Scope=Global
Condition=Cond_ValueGTE(Counter(Global,Clock),1)
Effect=Eff_AddCounter(Global,Result,3)
"#;
    let run = |src: &str| {
        let c = compile_ini("global.ini", src).unwrap();
        let mut sim = Sim::try_new(c.rules, 2).unwrap();
        tick(
            &mut sim,
            &[Command::AddCounter {
                target: ScopeTarget::Global,
                counter: c.symbols.counter("Clock").unwrap(),
                delta: 1,
            }],
        );
        assert_eq!(sim.watch_stats().deadlines, 2);
        advance(&mut sim, 1);
        assert_eq!(sim.watch_stats().actions, 2);
        advance(&mut sim, 1);
        assert_eq!(sim.watch_stats().work, 0);
        sim.counter(ScopeTarget::Global, c.symbols.counter("Result").unwrap())
            .unwrap()
    };
    let result = run(ini);
    assert_eq!(run(&ini.replace("Zulu", "Alpha")), result);
    assert!([1, 3].contains(&result));
}

#[test]
fn mounted_detectors_react_to_their_power_but_not_unrelated_economy() {
    let rules = CONTACTS.replace(
        "Vision.IdentityRadius=3",
        "Vision.IdentityRadius=3\nVision.ActiveCondition=Online",
    );
    let (mut sim, s) = scene(
        &format!(
            r#"{rules}
[Condition:Online]
Op=Cond_ValueGTE(Counter(OwnerHouse,Power),1)
[Event:Alarm]
Global=yes
Event=OnWatch
Watch.Scope=Identified
Watch.House=0
Watch.Filter=Threat
Watch.Hold=3
Effect=Eff_AddCounter(OwnerHouse,Reward,1)
"#
        ),
        &["Money", "Power", "Reward"],
    );
    tick(
        &mut sim,
        &[
            spawn(s.template("Observer").unwrap(), 0, 3, 5),
            spawn(s.template("Sensor").unwrap(), 0, 4, 5),
            spawn(s.template("Agent").unwrap(), 1, 5, 5),
        ],
    );
    assert_eq!(sim.watch_stats().deadlines, 0);
    tick(&mut sim, &[add(&s, 1, "Power", 1), add(&s, 0, "Money", 10)]);
    assert_eq!(sim.watch_stats().samples, 0);
    tick(&mut sim, &[add(&s, 0, "Power", 1)]);
    assert_eq!(sim.watch_stats().deadlines, 1);
    tick(&mut sim, &[add(&s, 0, "Money", 10)]);
    assert_eq!(sim.watch_stats().work, 0);
    tick(&mut sim, &[add(&s, 0, "Power", -1)]);
    assert_eq!(sim.watch_stats().deadlines, 0);
    advance(&mut sim, 4);
    assert_eq!(count(&sim, &s, 0, "Reward"), 0);
    tick(&mut sim, &[add(&s, 0, "Power", 1)]);
    advance(&mut sim, 3);
    assert_eq!(count(&sim, &s, 0, "Reward"), 1);
}

#[test]
fn a_failed_escort_ends_only_the_owning_mission_after_the_grace_window() {
    let (mut sim, s) = scene(
        r#"
[Entity:Escort]
[Condition:SurvivingEscort]
Op=Cond_OwnerHasEntityWithTag(Escort)
[Event:Stranded]
Global=yes
Event=OnWatch
Watch.Scope=House
Watch.Edge=Fall
Watch.Hold=3
Condition=SurvivingEscort
Effect=Eff_AddCounter(OwnerHouse,Failed,1)
"#,
        &["Failed"],
    );
    let convoy = |h, x| spawn(s.template("Escort").unwrap(), h, x, 2);
    tick(&mut sim, &[convoy(0, 1), convoy(0, 2), convoy(1, 3)]);
    let ids: Vec<_> = sim.entities().collect();
    tick(&mut sim, &[Command::Despawn { entity: ids[0] }]);
    assert_eq!(sim.watch_stats().deadlines, 0);
    tick(
        &mut sim,
        &[
            Command::Despawn { entity: ids[1] },
            Command::Despawn { entity: ids[2] },
        ],
    );
    assert_eq!(sim.watch_stats().deadlines, 2);
    advance(&mut sim, 1);
    tick(&mut sim, &[convoy(0, 4)]);
    advance(&mut sim, 1);
    assert_eq!(
        (count(&sim, &s, 0, "Failed"), count(&sim, &s, 1, "Failed")),
        (0, 1)
    );
}

#[test]
fn expired_cooldown_reclaims_a_transient_key_without_scheduling_a_second_action() {
    let (mut sim, s) = scene(
        &format!(
            "{}[Entity:Runner]\n",
            REGION.replace("Watch.Edge=Enter", "Watch.Edge=Enter\nWatch.Cooldown=4")
        ),
        &["Arrivals", "Departures"],
    );
    tick(&mut sim, &[spawn(s.template("Runner").unwrap(), 0, 4, 4)]);
    assert_eq!(sim.watch_stats().live_keys, 1);
    advance(&mut sim, 3);
    assert_eq!(sim.watch_stats().live_keys, 1);
    advance(&mut sim, 1);
    assert_eq!(sim.watch_stats().live_keys, 0);
    assert_eq!(sim.watch_stats().deadlines, 0);
    assert_eq!(count(&sim, &s, 0, "Arrivals"), 1);
}

#[test]
fn cold_start_without_subscriptions_has_no_watch_or_background_work() {
    let (mut sim, s) = setup("[Entity:Idle]\n");
    tick(&mut sim, &[spawn(s.template("Idle").unwrap(), 0, 1, 1)]);
    advance(&mut sim, 3);
    assert_eq!(sim.watch_stats(), engine_sim::WatchStats::default());
}
