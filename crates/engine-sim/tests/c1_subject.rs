// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pure INI. No hidden units or static buildings are placed for the player.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{AbilityCaster, AbilityTarget, CastId, FogCell};
use engine_sim::{Command, HouseId, HouseSetup, OperationId, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|x| {
                    (0..16).map(move |y| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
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

fn setup_raw(ini: &str) -> (Sim, Symbols) {
    setup_alliance(ini, 1)
}
fn setup_alliance(ini: &str, other: u32) -> (Sim, Symbols) {
    let compiled = compile_ini("house.ini", ini).unwrap();
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: other,
            },
        ],
        map(),
    )
    .unwrap();
    (sim, compiled.symbols)
}

const SCAN: &str = r#"
[FogOfWar]
Enabled=yes
ShareAllianceVision=no
[Counter:Grant]
Scope=House
Min=0
Max=1
Initial=1
[Ability:Scan]
Subject=House
TriggerMode=Active
StartCondition=Cond_ValueGTE(Counter(OwnerHouse,Grant),1)
Cost=Grant(1)
CostMode=PayOnCast
Cooldown=4
CastSteps=Pick
[CastStep:Pick]
Input=Cell
Effects=Eff_RevealArea(TargetCell,1,3)
"#;
fn issue(symbols: &Symbols, owner: u32, claim: u32) -> Command {
    Command::RequestAbility {
        house: HouseId(owner),
        caster: AbilityCaster::House(HouseId(claim)),
        ability: symbols.ability("Scan").unwrap(),
    }
}
fn select(owner: u32, claim: u32, cast: CastId) -> Command {
    Command::SelectAbilityTarget {
        house: HouseId(owner),
        caster: AbilityCaster::House(HouseId(claim)),
        cast,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Cell(CellCoord { x: 4, y: 4 }),
    }
}
fn cast_id(sim: &Sim, i: u32) -> CastId {
    let casts = sim.cast_sessions(AbilityCaster::House(HouseId(i)));
    assert_eq!(casts.len(), 1);
    casts[0].id
}
#[test]
fn issuer_and_house_are_checked_before_and_after_selecting_a_target() {
    let (mut sim, sym) = setup_raw(SCAN);
    let grant = sym.counter("Grant").unwrap();
    let balance = |s: &Sim, i| s.counter(ScopeTarget::House(HouseId(i)), grant).unwrap();
    let subject = AbilityCaster::House(HouseId(0));
    let cell = CellCoord { x: 4, y: 4 };
    assert_eq!(sim.entities().count(), 0);
    sim.step(&[issue(&sym, 0, 1), issue(&sym, 0, u32::MAX)])
        .unwrap();
    assert!(
        sim.cast_sessions(AbilityCaster::House(HouseId(1)))
            .is_empty()
    );
    sim.step(&[issue(&sym, 0, 0), issue(&sym, 1, 1)]).unwrap();
    let ability = sym.ability("Scan").unwrap();
    assert!(matches!(
        sim.observe_ability(HouseId(1), subject, ability),
        Err(engine_sim::UiObservationError::NotOwner)
    ));
    assert!(matches!(
        sim.observe_ability_admission(HouseId(1), subject, ability, &mut 500),
        Err(engine_sim::UiObservationError::NotOwner)
    ));
    assert_eq!(
        sim.observe_ability(HouseId(0), subject, ability)
            .unwrap()
            .stage,
        Some(0)
    );
    let first = cast_id(&sim, 0);
    let second = cast_id(&sim, 1);
    assert_ne!(first, second);
    sim.step(&[select(1, 0, first), select(0, 0, second)])
        .unwrap();
    assert_eq!(cast_id(&sim, 0), first);
    assert_eq!(cast_id(&sim, 1), second);
    assert_eq!(balance(&sim, 0), 1);
    sim.step(&[select(0, 0, first)]).unwrap();
    assert_eq!(sim.fog_at(HouseId(0), cell), Some(FogCell::Visible));
    assert_ne!(sim.fog_at(HouseId(1), cell), Some(FogCell::Visible));
    assert_eq!((balance(&sim, 0), balance(&sim, 1)), (0, 1));
    assert!(
        sim.ability_cooldown_until(subject, sym.ability("Scan").unwrap())
            .is_some()
    );
    assert!(sim.cast_sessions(subject).is_empty());
    assert_eq!(cast_id(&sim, 1), second);
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[issue(&sym, 0, 0)]).unwrap();
    assert_eq!(sim.fog_at(HouseId(0), cell), Some(FogCell::Fog));
    assert!(sim.cast_sessions(subject).is_empty());
    assert_eq!(sim.entities().count(), 0);
}
#[test]
fn cancellation_revokes_only_the_matching_house_prompt_and_refunds_once() {
    let (mut sim, sym) = setup_raw(&SCAN.replace("PayOnCast", "Prepay"));
    let grant = sym.counter("Grant").unwrap();
    let balance = |s: &Sim| s.counter(ScopeTarget::House(HouseId(0)), grant).unwrap();
    sim.step(&[issue(&sym, 0, 0)]).unwrap();
    let cast = cast_id(&sim, 0);
    assert_eq!(balance(&sim), 0);
    let operation = OperationId::Cast {
        caster: AbilityCaster::House(HouseId(0)),
        cast,
    };
    let cancel = |i| Command::CancelOperation {
        house: HouseId(i),
        operation,
    };
    sim.step(&[cancel(1)]).unwrap();
    assert_eq!(balance(&sim), 0);
    assert_eq!(cast_id(&sim, 0), cast);
    sim.step(&[cancel(0), cancel(0)]).unwrap();
    assert_eq!(balance(&sim), 1);
    sim.step(&[issue(&sym, 0, 0), select(0, 0, cast)]).unwrap();
    assert_ne!(cast_id(&sim, 0), cast);
}
#[test]
fn unbound_subject_cannot_use_an_entity_even_from_a_named_effect() {
    for input in [
        SCAN.replace("Subject=House", "Subject=Unknown"),
        SCAN.replace("Scope=House", "Scope=Entity"),
        SCAN.replace("TargetCell", "Self"),
        SCAN.replace("TargetCell", "Source"),
        SCAN.to_string() + "\n[Entity:Ghost]\nAbilities=Scan",
        SCAN.replace(
            "Eff_RevealArea(TargetCell,1,3)",
            "Bad\n[Effect:Bad]\nOp=Eff_DestroyEntity(Self)",
        ),
        SCAN.replace("Subject=House", "Subject=House\nQueueManager=Lane")
            + "\n[QueueManager:Lane]\nCapacity=1",
    ] {
        assert!(compile_ini("bad.ini", &input).is_err(), "{input}");
    }
}

#[test]
fn house_area_uses_the_selected_cell_and_casting_alliance_not_slot_zero() {
    let rules = SCAN.replace("Enabled=yes", "Enabled=no").replace(
        "Eff_RevealArea(TargetCell,1,3)",
        "Eff_SearchArea(TargetCell,Here,Hit)",
    ) + r#"
[Entity:Dummy]
Vitality.MaxHP=100
[Filter:Enemies]
AllowRelation=Enemy
[SearchArea:Here]
Radius=2
TargetFilter=Enemies
MaxTargets=8
[Effect:Hit]
Op=Eff_DealDamage(Target,18)
"#;
    let (mut sim, sym) = setup_raw(&rules);
    let spawn = |i, x: i64| Command::Spawn {
        template: sym.template("Dummy").unwrap(),
        house: HouseId(i),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits((4_i64 << 32) + (1_i64 << 31)),
        },
    };
    sim.step(&[spawn(1, 4_i64), spawn(0, 5_i64), spawn(1, 10_i64)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[issue(&sym, 0, 0)]).unwrap();
    let id = cast_id(&sim, 0);
    sim.step(&[select(0, 0, id)]).unwrap();
    assert_eq!(
        sim.health(ids[0]),
        Some((82, 100)),
        "{:?}",
        sim.ability_diagnostics()
    );
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(sim.health(ids[2]), Some((100, 100)));
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            sym.counter("Grant").unwrap()
        ),
        Some(0)
    );
}

const SIGNAL: &str = r#"
[Counter:Ready]
Scope=House
Min=0
Max=4
Initial=0
[Entity:Node]
Events=Start
[Event:Start]
Event=OnSpawn
Effect=Eff_ResetTimer(OwnerHouse,Grant,3600)
[Event:Grant]
Event=OnCustomSignal(Grant)
Global=yes
Effect=Eff_AddCounter(CasterHouse,Ready,1)
"#;
fn node(ids: &Symbols, house: u32, x: i32) -> Command {
    Command::Spawn {
        house: HouseId(house),
        template: ids.template("Node").unwrap(),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits((5_i64 << 32) + (1_i64 << 31)),
        },
    }
}
fn timeline(ini: &str) -> [Vec<u64>; 2] {
    let (mut sim, ids) = setup_raw(ini);
    let mut history = [vec![], vec![]];
    let ready = ids.counter("Ready").unwrap();
    for frame in 0..=3701 {
        let commands = match frame {
            0 => vec![node(&ids, 0, 3)],
            100 => vec![node(&ids, 1, 4)],
            _ => vec![],
        };
        sim.step(&commands).unwrap();
        for (house, frames) in history.iter_mut().enumerate() {
            let value = sim
                .counter(ScopeTarget::House(HouseId(house as u32)), ready)
                .unwrap();
            if value > frames.len() as i64 {
                frames.push(frame)
            }
        }
    }
    history
}
#[test]
fn global_timer_resets_the_only_deadline() {
    assert_eq!(
        timeline(&SIGNAL.replace("OwnerHouse", "Global")),
        [vec![], vec![3700]]
    );
}
#[test]
fn house_timer_keeps_distinct_deadlines_for_one_signal() {
    assert_eq!(timeline(SIGNAL), [vec![3600], vec![3700]]);
}

const ACCESS: &str = r#"
[Tag:Unlocked]
[Entity:Node]
Events=Open,Reopen
[Event:Open]
Event=OnSpawn
Condition=Cond_HasTag(OwnerHouse,Unlocked,false)
Effect=Eff_SetTag(OwnerHouse,Unlocked,true),Eff_ResetTimer(OwnerHouse,Ready,3600)
[Event:Reopen]
Event=OnOwnerChanged
Condition=Cond_HasTag(OwnerHouse,Unlocked,false)
Effect=Eff_SetTag(OwnerHouse,Unlocked,true),Eff_ResetTimer(OwnerHouse,Ready,3600)
[Event:Ready]
Global=yes
Event=OnCustomSignal(Ready)
Condition=Cond_HasTag(OwnerHouse,Unlocked)
Effect=Eff_SetCounter(OwnerHouse,Grant,1)
[Event:Close]
Global=yes
Event=OnHouseTagChanged(Node,Lost)
Effect=Eff_SetTag(OwnerHouse,Unlocked,false),Eff_CancelTimer(OwnerHouse,Ready),Eff_SetCounter(OwnerHouse,Grant,0)
"#;
fn access() -> String {
    SCAN.replace("Initial=1", "Initial=0")
        .replace("Subject=House", "Subject=House\nGrantTag=Unlocked")
        + ACCESS
}

#[test]
fn last_provider_revokes_aim_and_rebuild_starts_a_fresh_clock() {
    let (mut sim, ids) = setup_raw(&access());
    let player = AbilityCaster::House(HouseId(0));
    let can_cast = |s: &Sim| {
        s.observe_ability_admission(HouseId(0), player, ids.ability("Scan").unwrap(), &mut 256)
            .unwrap()
    };
    for frame in 0..=3600 {
        let commands = match frame {
            0 => vec![node(&ids, 0, 3)],
            3599 => vec![node(&ids, 0, 5)],
            _ => vec![],
        };
        sim.step(&commands).unwrap();
        if frame >= 3598 {
            assert_eq!(can_cast(&sim), frame == 3600, "frame {frame}");
        }
    }
    let nodes: Vec<_> = sim.entities().collect();
    sim.step(&[issue(&ids, 0, 0)]).unwrap();
    let old = cast_id(&sim, 0);
    sim.step(&[Command::Despawn { entity: nodes[0] }]).unwrap();
    assert_eq!(cast_id(&sim, 0), old);
    sim.step(&[Command::Despawn { entity: nodes[1] }]).unwrap();
    assert!(
        sim.cast_sessions(player).is_empty(),
        "lost the last provider"
    );
    sim.step(&[node(&ids, 0, 3), select(0, 0, old)]).unwrap();
    assert!(!can_cast(&sim));
    for _ in 1..3600 {
        sim.step(&[]).unwrap();
    }
    assert!(!can_cast(&sim));
    sim.step(&[]).unwrap();
    assert!(can_cast(&sim));
    sim.step(&[issue(&ids, 0, 0), select(0, 0, old)]).unwrap();
    assert_ne!(cast_id(&sim, 0), old);
    assert_ne!(
        sim.fog_at(HouseId(0), CellCoord { x: 4, y: 4 }),
        Some(FogCell::Visible)
    );
}

#[test]
fn tag_revocation_merges_refund_once_with_other_writes_and_never_grants_implicitly() {
    let rules = SCAN
        .replace(
            "TriggerMode=Active",
            "TriggerMode=Active\nGrantTag=Unlocked",
        )
        .replace("PayOnCast", "Prepay")
        .replace("Cost=Grant(1)", "Cost=Wallet(30)")
        + r#"
[Counter:Wallet]
Scope=House
Min=0
Max=200
Initial=100
[Tag:Unlocked]
[Entity:Node]
Events=Open
[Event:Open]
Event=OnSpawn
Effect=Eff_SetTag(OwnerHouse,Unlocked,true)
[Event:Withdraw]
Event=OnHouseTagChanged(Node,Lost)
Global=yes
Effect=Eff_SetTag(OwnerHouse,Unlocked,false),Eff_AddCounter(OwnerHouse,Wallet,-9)
"#;
    let (mut sim, ids) = setup_raw(&rules);
    let player = AbilityCaster::House(HouseId(0));
    let a = ids.ability("Scan").unwrap();
    let balance = |s: &Sim| {
        s.counter(
            ScopeTarget::House(HouseId(0)),
            ids.counter("Wallet").unwrap(),
        )
        .unwrap()
    };
    sim.step(&[issue(&ids, 0, 0)]).unwrap();
    assert!(sim.observe_ability(HouseId(0), player, a).is_err());
    assert_eq!(balance(&sim), 100);
    sim.step(&[node(&ids, 0, 3)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[issue(&ids, 0, 0)]).unwrap();
    assert_eq!(balance(&sim), 70);
    let id = cast_id(&sim, 0);
    sim.step(&[Command::Despawn { entity }]).unwrap();
    assert!(sim.cast_sessions(player).is_empty());
    assert_eq!(balance(&sim), 91);
    sim.step(&[Command::CancelOperation {
        house: HouseId(0),
        operation: OperationId::Cast {
            caster: player,
            cast: id,
        },
    }])
    .unwrap();
    assert_eq!(balance(&sim), 91);
    assert!(
        compile_ini(
            "entity.ini",
            &rules.replace("Subject=House", "Subject=Entity")
        )
        .is_err()
    );
    assert!(
        compile_ini(
            "unknown.ini",
            &rules.replace("GrantTag=Unlocked", "GrantTag=Missing")
        )
        .is_err()
    );
}
#[test]
fn transient_tag_gate_does_not_revoke_an_accepted_cast() {
    let rules = SCAN.replace(
        "StartCondition=",
        "StartCondition=Cond_HasTag(OwnerHouse,Unlocked),",
    ) + r#"
[Tag:Unlocked]
[Entity:Node]
Events=Open
[Event:Open]
Event=OnSpawn
Effect=Eff_SetTag(OwnerHouse,Unlocked,true)
[Event:Close]
Global=yes
Event=OnHouseTagChanged(Node,Lost)
Effect=Eff_SetTag(OwnerHouse,Unlocked,false)
"#;
    let (mut sim, ids) = setup_raw(&rules);
    sim.step(&[issue(&ids, 0, 0)]).unwrap();
    assert!(
        sim.cast_sessions(AbilityCaster::House(HouseId(0)))
            .is_empty()
    );
    sim.step(&[node(&ids, 0, 3)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[issue(&ids, 0, 0)]).unwrap();
    let old = cast_id(&sim, 0);
    sim.step(&[Command::Despawn { entity }]).unwrap();
    assert_eq!(cast_id(&sim, 0), old);
}

const REACTION: &str = r#"
[Counter:Wallet]
Scope=House
Min=0
Max=100
Initial=65
[Counter:Score]
Scope=House
Min=0
Max=100
Initial=0
[Tag:Granted]
[Entity:Node]
Events=Start
[Event:Start]
Event=OnSpawn
Effect=Eff_SetTag(OwnerHouse,Granted,true),Eff_ResetTimer(OwnerHouse,Tick,2)
[Event:Tick]
Global=yes
Event=OnCustomSignal(Tick)
Effect=Eff_EnqueueAbility(OwnerHouse,Record),Eff_EnqueueAbility(OwnerHouse,Record)
[Ability:Record]
Subject=House
GrantTag=Granted
TriggerMode=Active
ChargeTime=3
Cost=Wallet(30)
CostMode=Prepay
Effects=Eff_AddCounter(OwnerHouse,Score,1)
"#;

#[test]
fn event_and_click_use_the_same_house_authority_and_escrow() {
    let (mut sim, ids) = setup_raw(REACTION);
    let player = AbilityCaster::House(HouseId(0));
    let click = || Command::RequestAbility {
        caster: player,
        ability: ids.ability("Record").unwrap(),
        house: HouseId(0),
    };
    let read = |s: &Sim, house: u32| {
        let get = |name| {
            s.counter(
                ScopeTarget::House(HouseId(house)),
                ids.counter(name).unwrap(),
            )
            .unwrap()
        };
        (get("Wallet"), get("Score"))
    };
    sim.step(&[click(), node(&ids, 0, 4)]).unwrap();
    assert_eq!(read(&sim, 0), (65, 0));
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(read(&sim, 0), (35, 0));
    assert_eq!(sim.cast_sessions(player).len(), 1);
    sim.step(&[click()]).unwrap();
    assert_eq!(read(&sim, 0), (35, 0));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(read(&sim, 0), (35, 1));
    sim.step(&[click()]).unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(read(&sim, 0), (5, 2));
    assert_eq!(read(&sim, 1), (65, 0));
}

#[test]
fn revocation_and_two_event_requests_in_one_bucket_cannot_spend() {
    let raw = REACTION.replace(
        "Effect=Eff_EnqueueAbility(OwnerHouse,Record),",
        "Effect=Eff_SetTag(OwnerHouse,Granted,false),Eff_EnqueueAbility(OwnerHouse,Record),",
    );
    let (mut sim, ids) = setup_raw(&raw);
    sim.step(&[node(&ids, 0, 2)]).unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.cast_sessions(AbilityCaster::House(HouseId(0)))
            .is_empty()
    );
    for (name, n) in [("Wallet", 65), ("Score", 0)] {
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), ids.counter(name).unwrap()),
            Some(n)
        );
    }
}
#[test]
fn event_requests_dispatch_to_real_entity_sessions_only_if_mounted() {
    let rules = REACTION
        .replace("Subject=House\nGrantTag=Granted", "Subject=Entity")
        .replace("Events=Start", "Events=Start\nAbilities=Record")
        .replace(
            "Eff_SetTag(OwnerHouse,Granted,true),Eff_ResetTimer(OwnerHouse,Tick,2)",
            "Eff_ResetTimer(Self,Tick,2)",
        )
        .replace("Global=yes", "")
        .replace("Events=Start", "Events=Start,Tick")
        .replace(
            "Eff_EnqueueAbility(OwnerHouse,Record)",
            "Eff_EnqueueAbility(Self,Record)",
        );
    for (ini, wallet, score) in [
        (&rules, 35, 1),
        (&rules.replace("Abilities=Record", ""), 65, 0),
    ] {
        let (mut sim, ids) = setup_raw(ini);
        sim.step(&[node(&ids, 0, 2)]).unwrap();
        for _ in 0..8 {
            sim.step(&[]).unwrap();
        }
        for (name, n) in [("Wallet", wallet), ("Score", score)] {
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), ids.counter(name).unwrap()),
                Some(n)
            );
        }
    }
}

const PROVIDERS: &str = r#"
[Entity:Node]
Vitality.MaxHP=200
[Counter:Jobs]
Scope=Entity
Min=0
Max=100
Initial=0
[Filter:Provider]
RequireTags=Node
AllowRelation=Ally
Condition=Cond_SameOwner(Target,CasterHouse)
[SearchArea:Candidates]
TargetFilter=Provider
Radius=8
MaxTargets=1
SortMode=Nearest
[Effect:Task]
Op=Eff_AddCounter(Target,Jobs,1)
"#;
#[test]
fn player_pays_once_and_reselects_a_live_owned_provider_at_each_step() {
    let raw = SCAN
        .replace("Enabled=yes", "Enabled=no")
        .replace("CastSteps=Pick", "CastSteps=Pick,Pick")
        .replace(
            "Eff_RevealArea(TargetCell,1,3)",
            "Eff_SearchArea(TargetCell,Candidates,Task)",
        )
        + PROVIDERS;
    let (mut sim, ids) = setup_alliance(&raw, 0);
    // Two equal distances from (4,4). A closer foreign provider cannot be picked.
    sim.step(&[node(&ids, 0, 3), node(&ids, 0, 5), node(&ids, 1, 4)])
        .unwrap();
    let providers: Vec<_> = sim.entities().collect();
    let jobs = |s: &Sim, i: usize| {
        s.counter(
            ScopeTarget::Entity(providers[i]),
            ids.counter("Jobs").unwrap(),
        )
        .unwrap()
    };
    let left = |s: &Sim| {
        s.counter(
            ScopeTarget::House(HouseId(0)),
            ids.counter("Grant").unwrap(),
        )
        .unwrap()
    };
    sim.step(&[issue(&ids, 0, 0)]).unwrap();
    let id = cast_id(&sim, 0);
    sim.step(&[select(0, 0, id)]).unwrap();
    assert_eq!(
        (jobs(&sim, 0), jobs(&sim, 1), jobs(&sim, 2), left(&sim)),
        (1, 0, 0, 0)
    );
    sim.step(&[Command::Despawn {
        entity: providers[0],
    }])
    .unwrap();
    let mut next = select(0, 0, id);
    if let Command::SelectAbilityTarget { stage, .. } = &mut next {
        *stage = 1;
    }
    sim.step(&[next]).unwrap();
    assert_eq!((jobs(&sim, 1), jobs(&sim, 2), left(&sim)), (1, 0, 0));
    assert!(
        sim.cast_sessions(AbilityCaster::House(HouseId(0)))
            .is_empty()
    );
}
#[test]
fn fixed_executor_is_not_rebound_on_loss_or_slot_reuse() {
    let raw = SCAN
        .replace("Subject=House", "Subject=Entity")
        .replace("PayOnCast", "Prepay")
        + "\n[Entity:Node]\nAbilities=Scan\n";
    let (mut sim, ids) = setup_raw(&raw);
    sim.step(&[node(&ids, 0, 3), node(&ids, 0, 5)]).unwrap();
    let executor = sim.entities().next().unwrap();
    let caster = AbilityCaster::Entity(executor);
    let ability = ids.ability("Scan").unwrap();
    let left = |s: &Sim| {
        s.counter(
            ScopeTarget::House(HouseId(0)),
            ids.counter("Grant").unwrap(),
        )
        .unwrap()
    };
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster,
        ability,
    }])
    .unwrap();
    let old = sim.cast_sessions(caster)[0].id;
    assert_eq!(left(&sim), 0);
    sim.step(&[Command::Despawn { entity: executor }, node(&ids, 0, 3)])
        .unwrap();
    let mut late = select(0, 0, old);
    if let Command::SelectAbilityTarget { caster: actor, .. } = &mut late {
        *actor = caster;
    }
    sim.step(&[late]).unwrap();
    assert_eq!(left(&sim), 1);
    assert!(sim.entities().all(|e| sim.cast_sessions(e).is_empty()));
    assert_ne!(
        sim.fog_at(HouseId(0), CellCoord { x: 4, y: 4 }),
        Some(FogCell::Visible)
    );
}

#[path = "c1_subject/emission.rs"]
mod emission;
