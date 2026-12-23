// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const INI: &str = "\
[Tag:Passive]\n\
[Counter:Money]\nScope=House\nMin=0\nMax=100000\nInitial=0\n\
[Counter:Departures]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Arrivals]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Restore]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:NeutralMarker]\nEvents=Mark\n\
[Entity:Deposit]\nFootprint=Rect(2,2)\nEvents=Remember,Start,First,Departed,Arrived,RestoreOwner\n\
[Status:Income]\nPeriod=100\nPulse=Tick\n\
[Condition:HasIncome]\nOp=Cond_HasStatus(Self,Income)\n\
[Condition:NoIncome]\nNot=HasIncome\n\
[Entity:Captor]\nAbilities=Capture\n\
[Ability:Capture]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse)\n\
[Event:Mark]\nEvent=OnSpawn\nEffect=Eff_SetTag(OwnerHouse,Passive,true)\n\
[Event:Remember]\nEvent=OnSpawn\nEffect=Eff_RecordOwner(Self)\n\
[Event:Start]\nEvent=OnSpawn\nCondition=Cond_HasTag(OwnerHouse,Passive,false)\nEffect=Eff_ApplyStatus(Self,Income)\n\
[Event:First]\nEvent=OnOwnerChanged\nCondition=Cond_HasTag(PreviousOwner,Passive,true),Cond_HasTag(NewOwner,Passive,false),NoIncome\nEffect=Eff_ApplyStatus(Self,Income),Eff_AddCounter(NewOwner,Money,1000)\n\
[Event:Departed]\nEvent=OnOwnerChanged\nEffect=Eff_AddCounter(PreviousOwner,Departures,1)\n\
[Event:Arrived]\nEvent=OnOwnerChanged\nEffect=Eff_AddCounter(NewOwner,Arrivals,1)\n\
[Event:Tick]\nEvent=OnCustomSignal(Tick)\nCondition=Cond_HasTag(OwnerHouse,Passive,false)\nEffect=Eff_AddCounter(OwnerHouse,Money,20)\n\
[Event:RestoreOwner]\nEvent=OnCounterChanged(Restore)\nEffect=Eff_RestoreOwner(Self)\n";

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..9).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
        },
    }
}

fn capture(sim: &mut Sim, symbols: &Symbols, house: u32, caster: EntityId, target: EntityId) {
    sim.step(&[Command::RequestAbility {
        house: HouseId(house),
        caster: caster.into(),
        ability: symbols.ability("Capture").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(house),
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
}

fn money(sim: &Sim, symbols: &Symbols, house: u32) -> i64 {
    sim.counter(
        ScopeTarget::House(HouseId(house)),
        symbols.counter("Money").unwrap(),
    )
    .unwrap()
}

#[test]
fn capture_notifies_snapshots_and_due_payment_uses_same_frame_new_owner() {
    let c = compile_ini("owner-changed.ini", INI).unwrap();
    let symbols = c.symbols;
    let houses = (0..3)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    let mut sim = Sim::try_new_on_map(c.rules, houses, map()).unwrap();
    sim.step(&[
        spawn(&symbols, "NeutralMarker", 2, 0, 0),
        spawn(&symbols, "Deposit", 2, 3, 1),
        spawn(&symbols, "Captor", 0, 0, 2),
        spawn(&symbols, "Captor", 1, 1, 2),
    ])
    .unwrap();
    let deposit = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Deposit"))
        .unwrap();
    let a = sim
        .entities()
        .find(|&id| {
            sim.template(id) == symbols.template("Captor") && sim.owner(id) == Some(HouseId(0))
        })
        .unwrap();
    let b = sim
        .entities()
        .find(|&id| {
            sim.template(id) == symbols.template("Captor") && sim.owner(id) == Some(HouseId(1))
        })
        .unwrap();
    capture(&mut sim, &symbols, 0, a, deposit);
    let captured = sim.frame();
    assert_eq!(money(&sim, &symbols, 0), 1000);
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(2)),
            symbols.counter("Departures").unwrap()
        ),
        Some(1)
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Arrivals").unwrap()
        ),
        Some(1)
    );
    while sim.frame() < captured + 98 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[Command::RequestAbility {
        house: HouseId(1),
        caster: b.into(),
        ability: symbols.ability("Capture").unwrap(),
    }])
    .unwrap();
    assert_eq!(money(&sim, &symbols, 0), 1000);
    assert_eq!(money(&sim, &symbols, 1), 0);
    let cast = sim.cast_sessions(b).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(1),
        caster: b.into(),
        cast,
        target: AbilityTarget::Entity(deposit),
    }])
    .unwrap();
    assert_eq!(sim.frame(), captured + 100);
    assert_eq!(sim.owner(deposit), Some(HouseId(1)));
    assert_eq!(money(&sim, &symbols, 0), 1000);
    assert_eq!(money(&sim, &symbols, 1), 20);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(deposit),
        counter: symbols.counter("Restore").unwrap(),
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.owner(deposit), Some(HouseId(2)));
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(1)),
            symbols.counter("Departures").unwrap()
        ),
        Some(1)
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(2)),
            symbols.counter("Arrivals").unwrap()
        ),
        Some(1)
    );
    capture(&mut sim, &symbols, 0, a, deposit);
    assert_eq!(money(&sim, &symbols, 0), 1000);
    while sim.frame() < captured + 200 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(money(&sim, &symbols, 0), 1020);
}

#[test]
fn active_spawn_arms_without_startup_and_despawn_cancels_old_generation() {
    use engine_sim::StepError;
    let c = compile_ini("owner-active.ini", INI).unwrap();
    let symbols = c.symbols;
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(&symbols, "Deposit", 0, 3, 1)]).unwrap();
    let old = sim.entities().next().unwrap();
    assert_eq!(money(&sim, &symbols, 0), 0);
    for (x, y) in [(3, 1), (4, 1), (3, 2), (4, 2)] {
        let check = compile_ini("owner-footprint.ini", INI).unwrap();
        let mut occupied = Sim::try_new_on_map(
            check.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(),
        )
        .unwrap();
        occupied
            .step(&[spawn(&check.symbols, "Deposit", 0, 3, 1)])
            .unwrap();
        assert!(matches!(
            occupied.step(&[spawn(&check.symbols, "Captor", 0, x, y)]),
            Err(StepError::InvalidPosition)
        ));
    }
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(money(&sim, &symbols, 0), 20);
    sim.step(&[Command::Despawn { entity: old }]).unwrap();
    sim.step(&[spawn(&symbols, "Deposit", 0, 3, 1)]).unwrap();
    let replacement = sim.entities().next().unwrap();
    assert_ne!(old, replacement);
    assert_eq!(sim.owner(old), None);
    for _ in 0..99 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(money(&sim, &symbols, 0), 20);
    sim.step(&[]).unwrap();
    assert_eq!(money(&sim, &symbols, 0), 40);
    sim.step(&[Command::Despawn {
        entity: replacement,
    }])
    .unwrap();
    sim.step(&[(3, 1), (4, 1), (3, 2), (4, 2)].map(|(x, y)| spawn(&symbols, "Captor", 0, x, y)))
        .unwrap();
    assert_eq!(sim.entities().count(), 4);
}

#[test]
fn captured_owner_selectors_require_owner_change_context_even_through_named_nodes() {
    let base = "[Tag:T]\n[Counter:C]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Unit]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\n";
    for suffix in [
        "Effect=Alias\n[Effect:Alias]\nOp=Eff_AddCounter(PreviousOwner,C,1)\n",
        "Condition=Check\nEffect=Eff_SetTag(Self,T,true)\n[Condition:Check]\nOp=Cond_HasTag(NewOwner,T,true)\n",
        "Effect=Eff_AddCounter(OwnerHouse,C,Amount)\n[ValueExpr:Amount]\nExpr=Counter(PreviousOwner,C)\n",
    ] {
        let c = compile_ini("unbound-owner.ini", &format!("{base}{suffix}")).unwrap();
        assert!(Sim::try_new(c.rules, 1).is_err(), "{suffix}");
    }
}

#[test]
fn rejected_periodic_bucket_keeps_the_next_status_deadline() {
    use engine_sim::{DiagnosticKind, MAX_FRAME_DERIVED_EVENTS};
    let ini = "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Burn]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:Clock]\nEvents=Start\n[Entity:Worker]\nEvents=Work\n\
[Status:Income]\nPeriod=100\nPulse=Tick\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Income)\n\
[Event:Tick]\nEvent=OnCustomSignal(Tick)\nEffect=Eff_AddCounter(OwnerHouse,Money,20)\n\
[Event:Work]\nEvent=OnSpawn\nEffect=Eff_AddCounter(Self,Burn,1)\n";
    let c = compile_ini("owner-status-budget.ini", ini).unwrap();
    let symbols = c.symbols;
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[spawn(&symbols, "Clock", 0, 0, 0)]).unwrap();
    for _ in 0..99 {
        sim.step(&[]).unwrap();
    }
    let workers = vec![spawn(&symbols, "Worker", 0, 0, 0); MAX_FRAME_DERIVED_EVENTS + 1];
    sim.step(&workers).unwrap();
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::FrameEventLimit)
    );
    assert_eq!(money(&sim, &symbols, 0), 0);
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(money(&sim, &symbols, 0), 20);
}

#[test]
fn conflicting_owner_writes_reject_notifications_and_other_writes() {
    use engine_sim::DiagnosticKind;
    let ini = "\
[Tag:T]\n[Counter:Notice]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Unit]\nEvents=Start,Changed\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_RecordOwner(Self),Eff_TransferOwner(Self,OwnerHouse),Eff_SetTag(Self,T,true)\n\
[Event:Changed]\nEvent=OnOwnerChanged\nEffect=Eff_AddCounter(NewOwner,Notice,1)\n";
    let c = compile_ini("owner-conflict.ini", ini).unwrap();
    let symbols = c.symbols;
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[spawn(&symbols, "Unit", 0, 0, 0)]).unwrap();
    let unit = sim.entities().next().unwrap();
    assert_eq!(sim.owner(unit), Some(HouseId(0)));
    assert!(!sim.has_tag(ScopeTarget::Entity(unit), symbols.tag("T").unwrap()));
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Notice").unwrap()
        ),
        Some(0)
    );
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::InvalidTopology)
    );
}

#[test]
fn owner_change_notification_reserves_budget_only_when_subscribed() {
    use engine_sim::{AbilityDiagnosticKind, DiagnosticKind, MAX_DERIVED_EVENTS};
    let counters = (0..MAX_DERIVED_EVENTS)
        .map(|i| format!("[Counter:C{i:03}]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n"))
        .collect::<String>();
    let changes = (0..MAX_DERIVED_EVENTS)
        .map(|i| format!("Eff_AddCounter(Target,C{i:03},1)"))
        .collect::<Vec<_>>()
        .join(",");
    for subscribed in [false, true] {
        let events = if subscribed { "Events=Changed\n" } else { "" };
        let ini = format!(
            "{counters}[Entity:Deposit]\n{events}[Entity:Captor]\nAbilities=Capture\n\
[Ability:Capture]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse),{changes}\n\
[Event:Changed]\nEvent=OnOwnerChanged\nEffect=Eff_AddCounter(NewOwner,Notice,1)\n\
[Counter:Notice]\nScope=House\nMin=0\nMax=1\nInitial=0\n"
        );
        let c = compile_ini("owner-budget.ini", &ini).unwrap();
        let symbols = c.symbols;
        let mut sim = Sim::try_new_on_map(
            c.rules,
            (0..2)
                .map(|alliance| HouseSetup { side: 0, alliance })
                .collect(),
            map(),
        )
        .unwrap();
        sim.step(&[
            spawn(&symbols, "Deposit", 0, 3, 1),
            spawn(&symbols, "Captor", 1, 0, 1),
        ])
        .unwrap();
        let deposit = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Deposit"))
            .unwrap();
        let captor = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Captor"))
            .unwrap();
        capture(&mut sim, &symbols, 1, captor, deposit);
        let expected_house = if subscribed { 0 } else { 1 };
        let expected_counter = if subscribed { 0 } else { 1 };
        assert_eq!(
            sim.owner(deposit),
            Some(HouseId(expected_house)),
            "subscribed={subscribed}"
        );
        assert_eq!(
            sim.counter(
                ScopeTarget::Entity(deposit),
                symbols.counter("C000").unwrap()
            ),
            Some(expected_counter)
        );
        assert_eq!(
            sim.counter(
                ScopeTarget::House(HouseId(1)),
                symbols.counter("Notice").unwrap()
            ),
            Some(0)
        );
        assert_eq!(
            sim.ability_diagnostics()
                .iter()
                .any(|diagnostic| diagnostic.kind
                    == AbilityDiagnosticKind::EffectFailure(DiagnosticKind::EventLimit)),
            subscribed
        );
    }
}

#[test]
fn renamed_owner_change_rules_keep_one_shared_prestate() {
    let ini = "\
[Tag:Flag]\n[Entity:Deposit]\nTags=Flag\nEvents=First,Second\n\
[Entity:Captor]\nAbilities=Capture\n[Ability:Capture]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse)\n\
[Event:First]\nEvent=OnOwnerChanged\nCondition=Cond_HasTag(Self,Flag,true)\nEffect=Eff_SetTag(Self,Flag,true)\n\
[Event:Second]\nEvent=OnOwnerChanged\nCondition=Cond_HasTag(Self,Flag,true)\nEffect=Eff_SetTag(Self,Flag,false)\n";
    for source in [
        ini.to_owned(),
        ini.replace("First", "Zulu").replace("Second", "Alpha"),
    ] {
        let c = compile_ini("owner-bucket-order.ini", &source).unwrap();
        let symbols = c.symbols;
        let mut sim = Sim::try_new_on_map(
            c.rules,
            (0..2)
                .map(|alliance| HouseSetup { side: 0, alliance })
                .collect(),
            map(),
        )
        .unwrap();
        sim.step(&[
            spawn(&symbols, "Deposit", 0, 3, 1),
            spawn(&symbols, "Captor", 1, 0, 1),
        ])
        .unwrap();
        let deposit = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Deposit"))
            .unwrap();
        let captor = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Captor"))
            .unwrap();
        capture(&mut sim, &symbols, 1, captor, deposit);
        assert_eq!(sim.owner(deposit), Some(HouseId(1)));
        assert!(!sim.has_tag(ScopeTarget::Entity(deposit), symbols.tag("Flag").unwrap()));
    }
}

#[test]
fn sequence_keeps_captured_houses_after_a_later_owner_change() {
    let ini = "\
[Tag:Origin]\n[Counter:Notice]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Marker]\nEvents=Mark\n[Entity:Deposit]\nEvents=Changed\n\
[Entity:Captor]\nAbilities=Capture\n[Ability:Capture]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse)\n\
[Event:Mark]\nEvent=OnSpawn\nEffect=Eff_SetTag(OwnerHouse,Origin,true)\n\
[Event:Changed]\nEvent=OnOwnerChanged\nCondition=Cond_HasTag(PreviousOwner,Origin,true)\nEffect=UndoAndMark\n\
[Effect:UndoAndMark]\nSequence=Undo,MarkNew\n\
[Effect:Undo]\nOp=Eff_TransferOwner(Self,PreviousOwner)\n\
[Effect:MarkNew]\nOp=Eff_AddCounter(NewOwner,Notice,1)\n";
    let c = compile_ini("owner-snapshots.ini", ini).unwrap();
    let symbols = c.symbols;
    let mut sim = Sim::try_new_on_map(
        c.rules,
        (0..2)
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect(),
        map(),
    )
    .unwrap();
    sim.step(&[
        spawn(&symbols, "Marker", 0, 0, 0),
        spawn(&symbols, "Deposit", 0, 3, 1),
        spawn(&symbols, "Captor", 1, 0, 1),
    ])
    .unwrap();
    let deposit = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Deposit"))
        .unwrap();
    let captor = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Captor"))
        .unwrap();
    capture(&mut sim, &symbols, 1, captor, deposit);
    assert_eq!(sim.owner(deposit), Some(HouseId(0)));
    let notice = symbols.counter("Notice").unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), notice), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), notice), Some(1));
}
