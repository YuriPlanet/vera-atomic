// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{ConditionId, RuleKind, StatusId, UiButtonId, compile_ini};
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, Position, ScopeTarget, Sim, UiButtonContext,
    UiObservationError,
};
use std::sync::Arc;

fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    }
}

#[test]
fn active_status_drives_visibility_and_remaining_time() {
    let ini = "[Counter:Off]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:Unit]\nStatuses=Timed\n[Status:Timed]\nDuration=5\nDisableValidator=Enabled\n\
[Condition:Enabled]\nOp=Cond_ValueLT(Counter(Self,Off),1)\n\
[UiButton:Timed]\nVisibleCondition=Cond_HasStatus(Self,Timed)\n";
    let c = compile_ini("status-observe.ini", ini).unwrap();
    let template = c.symbols.template("Unit").unwrap();
    let off = c.symbols.counter("Off").unwrap();
    let status = StatusId(
        c.symbols
            .iter()
            .find(|s| s.kind == RuleKind::Status)
            .unwrap()
            .id,
    );
    let button = UiButtonId(
        c.symbols
            .iter()
            .find(|s| s.kind == RuleKind::UiButton)
            .unwrap()
            .id,
    );
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: position(0),
    }])
    .unwrap();
    let unit = sim.entities().next().unwrap();
    assert!(
        sim.observe_ui_button(HouseId(0), UiButtonContext::Entity(unit), button, &mut 100)
            .unwrap()
            .visible
    );
    let (remaining, total) = sim.observe_status_remaining(unit, status).unwrap();
    assert_eq!(total, 5);
    assert!(remaining > 0 && remaining <= total);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(unit),
        counter: off,
        delta: 1,
    }])
    .unwrap();
    assert!(
        !sim.observe_ui_button(HouseId(0), UiButtonContext::Entity(unit), button, &mut 100)
            .unwrap()
            .visible
    );
    assert_eq!(sim.observe_status_remaining(unit, status), None);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(unit),
        counter: off,
        delta: -1,
    }])
    .unwrap();
    assert!(
        sim.observe_ui_button(HouseId(0), UiButtonContext::Entity(unit), button, &mut 100)
            .unwrap()
            .visible
    );
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.observe_status_remaining(unit, status), None);
    assert!(
        !sim.observe_ui_button(HouseId(0), UiButtonContext::Entity(unit), button, &mut 100)
            .unwrap()
            .visible
    );
}

#[test]
fn house_observation_is_bounded_and_read_only() {
    let ini =
        "[Condition:Yes]\nOp=Cond_Always\n[Condition:EntityOnly]\nOp=Cond_EntityAlive(Self)\n";
    let c = compile_ini("house-condition.ini", ini).unwrap();
    let id = |name| {
        ConditionId(
            c.symbols
                .iter()
                .find(|s| s.kind == RuleKind::Condition && s.name == name)
                .unwrap()
                .id,
        )
    };
    let yes = id("Yes");
    let entity_only = id("EntityOnly");
    let sim = Sim::new(c.rules, 2);
    let hash = sim.state_hash();
    assert_eq!(
        sim.observe_house_condition(HouseId(0), yes, &mut 100),
        Ok(true)
    );
    assert_eq!(
        sim.observe_house_condition(HouseId(1), entity_only, &mut 100),
        Err(UiObservationError::Unsupported)
    );
    assert_eq!(
        sim.observe_house_condition(HouseId(0), yes, &mut 0),
        Err(UiObservationError::BudgetExceeded)
    );
    assert_eq!(
        sim.observe_house_condition(HouseId(4), yes, &mut 100),
        Err(UiObservationError::InvalidHouse)
    );
    assert_eq!(sim.state_hash(), hash);
}

#[test]
fn area_priority_adds_template_and_tag_weights_then_uses_distance() {
    let ini = "[Tag:Valuable]\n[Tag:Penalty]\n[Tag:Chosen]\n\
[Entity:Host]\nVitality.MaxHP=100\nEvents=Pulse\n\
[Entity:A]\nVitality.MaxHP=100\nTags=Penalty\n\
[Entity:B]\nVitality.MaxHP=100\nTags=Valuable\n\
[Entity:C]\nVitality.MaxHP=100\n\
[Filter:Enemies]\nAllowRelation=Enemy\n\
[SearchArea:Targets]\nRadius=5\nMaxTargets=1\nTargetFilter=Enemies\nSortMode=HighestPriority\nPriorityTemplates=A(10)\nPriorityTags=Penalty(-1),Valuable(9)\n\
[Event:Pulse]\nEvent=OnSpawn\nEffect=Search\n[Effect:Search]\nOp=Eff_SearchArea(Self,Targets,Mark)\n[Effect:Mark]\nOp=Eff_SetTag(Target,Chosen,true)\n";
    let c = compile_ini("priority-runtime.ini", ini).unwrap();
    let templates = ["Host", "A", "B", "C"].map(|name| c.symbols.template(name).unwrap());
    let chosen = c.symbols.tag("Chosen").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    let mut sim = Sim::try_new_on_map(c.rules, houses, map).unwrap();
    let commands: Vec<_> = templates
        .into_iter()
        .zip([0, 3, 2, 1])
        .enumerate()
        .map(|(i, (template, x))| Command::Spawn {
            template,
            house: HouseId(u32::from(i != 0)),
            position: position(x),
        })
        .collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    assert!(!sim.has_tag(ScopeTarget::Entity(entities[1]), chosen));
    assert!(sim.has_tag(ScopeTarget::Entity(entities[2]), chosen));
    assert!(!sim.has_tag(ScopeTarget::Entity(entities[3]), chosen));
}

#[test]
fn priority_weight_budget_failure_commits_no_partial_results() {
    let names: Vec<_> = (0..2000).map(|n| format!("T{n:04}")).collect();
    let tags = names
        .iter()
        .map(|name| format!("[Tag:{name}]\n"))
        .collect::<String>();
    let weights = names
        .iter()
        .map(|name| format!("{name}(1)"))
        .collect::<Vec<_>>()
        .join(",");
    let ini = format!(
        "{tags}[Tag:Chosen]\n[Entity:Host]\nVitality.MaxHP=100\nEvents=Pulse\n\
[Entity:Target]\nVitality.MaxHP=100\n[Filter:Enemies]\nAllowRelation=Enemy\n\
[SearchArea:A]\nRadius=40\nMaxTargets=4\nTargetFilter=Enemies\nSortMode=HighestPriority\nPriorityTags={weights}\n\
[Event:Pulse]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,A,Mark)\n[Effect:Mark]\nOp=Eff_SetTag(Target,Chosen,true)\n"
    );
    let c = compile_ini("priority-budget.ini", &ini).unwrap();
    let host = c.symbols.template("Host").unwrap();
    let target = c.symbols.template("Target").unwrap();
    let chosen = c.symbols.tag("Chosen").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..35)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    let mut sim = Sim::try_new_on_map(c.rules, houses, map).unwrap();
    let mut commands = vec![Command::Spawn {
        template: host,
        house: HouseId(0),
        position: position(0),
    }];
    commands.extend((1..=33).map(|x| Command::Spawn {
        template: target,
        house: HouseId(1),
        position: position(x),
    }));
    sim.step(&commands).unwrap();
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::AreaWorkLimit)
    );
    assert!(
        sim.entities()
            .all(|entity| !sim.has_tag(ScopeTarget::Entity(entity), chosen))
    );
}

#[test]
fn equal_priority_and_distance_choose_lowest_handle() {
    let ini = "[Tag:Chosen]\n[Entity:Host]\nVitality.MaxHP=100\nEvents=Pulse\n\
[Entity:Target]\nVitality.MaxHP=100\n[Filter:Enemies]\nAllowRelation=Enemy\n\
[SearchArea:A]\nRadius=3\nMaxTargets=1\nTargetFilter=Enemies\nSortMode=HighestPriority\n\
[Event:Pulse]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,A,Mark)\n[Effect:Mark]\nOp=Eff_SetTag(Target,Chosen,true)\n";
    let c = compile_ini("priority-tie.ini", ini).unwrap();
    let host = c.symbols.template("Host").unwrap();
    let target = c.symbols.template("Target").unwrap();
    let chosen = c.symbols.tag("Chosen").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    let mut sim = Sim::try_new_on_map(c.rules, houses, map).unwrap();
    sim.step(&[
        Command::Spawn {
            template: host,
            house: HouseId(0),
            position: position(3),
        },
        Command::Spawn {
            template: target,
            house: HouseId(1),
            position: position(2),
        },
        Command::Spawn {
            template: target,
            house: HouseId(1),
            position: position(4),
        },
    ])
    .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    assert!(sim.has_tag(ScopeTarget::Entity(entities[1]), chosen));
    assert!(!sim.has_tag(ScopeTarget::Entity(entities[2]), chosen));
}
