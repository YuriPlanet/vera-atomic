// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{RuleKind, UiButtonId, compile_ini};
use engine_sim::{
    Command, HouseId, HouseSetup, Position, Sim, UiButtonContext, UiObservationError,
};
use std::sync::Arc;

#[test]
fn authored_bindings_and_button_conditions_are_bounded_and_read_only() {
    let ini = "[Tag:Factory]\n[Counter:Stock]\nScope=Entity\nMin=0\nMax=30\nInitial=12\n\
[Counter:Funds]\nScope=House\nMin=0\nMax=100\nInitial=20\n\
[Entity:Unit]\nTags=Factory\nCounters=Stock\nUiBindings=A,B,C\n\
[UiSlot:Bar]\n[UiBinding:A]\nSource=EntityCounter(Stock)\nVisualSlot=Bar\n\
[UiBinding:B]\nVisualSlot=Bar\n[UiBinding:C]\nSource=EntityCounter(Stock)\nVisualSlot=Bar\n\
[UiButton:House]\nVisibleCondition=Cond_OwnerHasEntityWithTag(Factory)\nEnabledCondition=Cond_ValueGTE(Counter(OwnerHouse,Funds),10)\n\
[UiButton:Self]\nVisibleCondition=Cond_HasTag(Self,Factory,true)\n";
    let compiled = compile_ini("ui-observation.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let button = |name: &str| {
        UiButtonId(
            compiled
                .symbols
                .iter()
                .find(|s| s.kind == RuleKind::UiButton && s.name == name)
                .unwrap()
                .id,
        )
    };
    let house_button = button("House");
    let self_button = button("Self");
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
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
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    let before = sim.state_hash();
    let mut values = Vec::new();
    let mut budget = 3;
    sim.visit_entity_bindings(entity, &mut budget, |value| values.push(value))
        .unwrap();
    assert_eq!(values.len(), 3);
    assert_eq!(values[0].as_ref().unwrap().value, 12);
    assert_eq!(
        values[1].as_ref().unwrap_err().error,
        UiObservationError::Unsupported
    );
    assert_eq!(values[2].as_ref().unwrap().max, 30);
    let mut via_view = Vec::new();
    sim.visit_render_entities(|view| {
        assert_eq!(view.entity, entity);
        view.visit_bindings(&mut 3, |value| via_view.push(value))
            .unwrap();
    });
    assert_eq!(via_view, values);
    let mut limited = 1;
    let mut first = 0;
    assert_eq!(
        sim.visit_entity_bindings(entity, &mut limited, |_| first += 1),
        Err(UiObservationError::BudgetExceeded)
    );
    assert_eq!(first, 1);
    let mut work = 100;
    let state = sim
        .observe_ui_button(HouseId(0), UiButtonContext::House, house_button, &mut work)
        .unwrap();
    assert!(state.visible && state.enabled);
    let state = sim
        .observe_ui_button(HouseId(1), UiButtonContext::House, house_button, &mut work)
        .unwrap();
    assert!(!state.visible && state.enabled);
    assert_eq!(
        sim.observe_ui_button(HouseId(0), UiButtonContext::House, self_button, &mut work),
        Err(UiObservationError::Unsupported)
    );
    assert_eq!(
        sim.observe_ui_button(HouseId(0), UiButtonContext::House, self_button, &mut 1),
        Err(UiObservationError::Unsupported)
    );
    assert!(
        sim.observe_ui_button(
            HouseId(0),
            UiButtonContext::Entity(entity),
            self_button,
            &mut work
        )
        .unwrap()
        .visible
    );
    assert_eq!(
        sim.observe_ui_button(
            HouseId(1),
            UiButtonContext::Entity(entity),
            self_button,
            &mut work
        ),
        Err(UiObservationError::NotOwner)
    );
    assert_eq!(
        sim.observe_ui_button(HouseId(0), UiButtonContext::House, house_button, &mut 0),
        Err(UiObservationError::BudgetExceeded)
    );
    assert_eq!(before, sim.state_hash());
}

#[test]
fn nested_buttons_preflight_frontier_and_validate_every_branch() {
    let ini = "[Condition:Yes]\nOp=Cond_Always\n\
        [Condition:No]\nNot=Yes\n[Condition:Either]\nAny=Yes,No\n\
        [Condition:Wide]\nAll=Either,Either,Either\n\
        [Condition:Missing]\nOp=Cond_EntityAlive(Source)\n\
        [Condition:Mixed]\nAny=Yes,Missing\n\
        [UiButton:A]\nVisibleCondition=Wide\n[UiButton:B]\nVisibleCondition=Mixed\n";
    let c = compile_ini("ui-nested.ini", ini).unwrap();
    let button = |name: &str| {
        UiButtonId(
            c.symbols
                .iter()
                .find(|s| s.kind == RuleKind::UiButton && s.name == name)
                .unwrap()
                .id,
        )
    };
    let wide = button("A");
    let mixed = button("B");
    let sim = Sim::new(c.rules, 1);
    let mut tiny = 2;
    assert_eq!(
        sim.observe_ui_button(HouseId(0), UiButtonContext::House, wide, &mut tiny),
        Err(UiObservationError::BudgetExceeded)
    );
    assert_eq!(tiny, 1);
    assert!(
        sim.observe_ui_button(HouseId(0), UiButtonContext::House, wide, &mut 200)
            .unwrap()
            .visible
    );
    assert_eq!(
        sim.observe_ui_button(HouseId(0), UiButtonContext::House, mixed, &mut 200),
        Err(UiObservationError::Unsupported)
    );
}
