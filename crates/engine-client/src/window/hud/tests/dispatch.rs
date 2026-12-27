// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn selection_chooses_another_ready_actor_and_authorized_house_needs_no_actor() {
    use super::super::state::{ButtonIntent, ability_button};
    use engine_sim::AbilityCaster;
    let rules = RULES
        .replace("TriggerMode=Active", "TriggerMode=Active\nCooldown=8")
        .replace("Gate,0)", "Gate,1)");
    let (mut host, _, ids) = with_rules(&rules, UI);
    let act = host.symbols().ability("Act").unwrap();
    host.step(&[Command::Spawn {
        template: host.symbols().template("Caster").unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(7 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let selection = host
        .sim()
        .entities()
        .map(|id| Handle(id.to_wire()))
        .collect();
    let first = ability_button(&host, &selection, act, &mut 100)
        .intent
        .unwrap();
    let ButtonIntent::Single(caster) = first else {
        panic!()
    };
    assert_eq!(caster, AbilityCaster::Entity(ids[2]));
    host.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster,
        ability: act,
    }])
    .unwrap();
    assert_eq!(
        host.sim().counter(
            ScopeTarget::House(HouseId(0)),
            host.symbols().counter("Gate").unwrap()
        ),
        Some(1)
    );
    assert!(host.sim().ability_cooldown_until(ids[2], act).is_some());
    let next = ability_button(&host, &selection, act, &mut 100)
        .intent
        .unwrap();
    assert_ne!(next, first);

    let rules = RULES
        .replace("Abilities=Act\n", "")
        .replace("TriggerMode=Active", "Subject=House\nTriggerMode=Active");
    let (host, mut state, _) = with_rules(&rules, UI);
    let id = id(&state, "Timed");
    let selection = BTreeSet::new();
    state.resolve(&host, &selection, [800, 600]).unwrap();
    assert!(!state.disabled.contains(&id));
    assert_eq!(
        ability_button(
            &host,
            &selection,
            host.symbols().ability("Act").unwrap(),
            &mut 100
        )
        .intent,
        Some(ButtonIntent::Single(AbilityCaster::House(HouseId(0))))
    );
}

#[test]
fn configured_badge_distinguishes_independent_ready_and_funded_counts() {
    let rules = RULES.replace(
        "TriggerMode=Active",
        "TriggerMode=Active\nDispatch=All\nCost=Gate(1)\nCostMode=Prepay",
    );
    for (mode, before) in [("Ready", 1), ("Estimated", 0)] {
        let ui = UI.replace("TimerStatus=Window", &format!("DispatchCount={mode}"));
        let (mut host, mut state, ids) = with_rules(&rules, &ui);
        let selection = ids.iter().map(|e| Handle(e.to_wire())).collect();
        let node = id(&state, "Timed");
        state.resolve(&host, &selection, [800, 600]).unwrap();
        let badge = |state: &CanvasState| {
            let crate::ui_canvas::Widget::Button(button) = &state.config.node(node).unwrap().widget
            else {
                panic!()
            };
            button.badge(state.counts[&node])
        };
        assert_eq!(badge(&state), Some(before));
        assert!(state.disabled.contains(&node));
        let current = state.layout.clone().unwrap();
        state.resolve(&host, &selection, [800, 600]).unwrap();
        assert!(std::sync::Arc::ptr_eq(
            &current,
            state.layout.as_ref().unwrap()
        ));
        host.step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: host.symbols().counter("Gate").unwrap(),
            delta: 1,
        }])
        .unwrap();
        state.resolve(&host, &selection, [800, 600]).unwrap();
        assert_eq!(badge(&state), Some(1));
        assert!(!state.disabled.contains(&node));
        let funded = state.layout.clone().unwrap();
        host.step(&[]).unwrap();
        state.resolve(&host, &selection, [800, 600]).unwrap();
        assert!(std::sync::Arc::ptr_eq(
            &funded,
            state.layout.as_ref().unwrap()
        ));
        state.resolve(&host, &BTreeSet::new(), [800, 600]).unwrap();
        assert!(!state.counts.contains_key(&node));
    }
}

#[test]
fn count_requires_a_dispatch_rule_and_a_valid_mode() {
    let rules = compile_ini("buttons.ini", RULES).unwrap();
    let compile = |key: &str| {
        CanvasConfig::compile(
            "buttons.ui.ini",
            &UI.replace("TimerStatus=Window", key),
            &rules.symbols,
        )
    };
    assert!(compile("DispatchCount=Any").is_err());
    assert!(
        compile("DispatchCount=Estimated")
            .unwrap()
            .validate_context(&rules.rules, None)
            .is_err()
    );
}

#[test]
fn duplicate_buttons_share_queries_and_match_a_fresh_projection() {
    let rules = RULES
        .replace(
            "TriggerMode=Active",
            "TriggerMode=Active\nDispatch=All\nCooldown=3",
        )
        .replace("Gate,0)", "Gate,1)");
    let ui = UI
        .replace("Upper,Timed", "Upper,Timed,Alternate")
        .replace("TimerStatus=Window", "DispatchCount=Ready")
        + "[UiWidget:Alternate]\nType=Button\nAction=RequestAbility(Act)\nDispatchCount=Estimated\nY=60\nW=60\nH=48\n";
    let (mut host, mut state, ids) = with_rules(&rules, &ui);
    let selection = ids
        .iter()
        .map(|e| Handle(e.to_wire()))
        .collect::<BTreeSet<_>>();
    let act = host.symbols().ability("Act").unwrap();
    let node = id(&state, "Timed");
    let other = id(&state, "Alternate");
    for i in 0..8 {
        if i == 1 {
            host.step(&[Command::DispatchAbility {
                house: HouseId(0),
                entities: vec![ids[2]],
                ability: act,
                target: None,
            }])
            .unwrap();
        } else if i > 1 {
            host.step(&[]).unwrap();
        }
        let empty = BTreeSet::new();
        let current = if i == 3 { &empty } else { &selection };
        let before = host.sim().state_hash();
        for size in [[800, 600], [800, 600], [900, 650]] {
            state.resolve(&host, current, size).unwrap();
            let mut fresh =
                CanvasState::new(state.config.clone(), CanvasAssets::default()).unwrap();
            fresh.resolve(&host, current, size).unwrap();
            assert_eq!(state.query_counts(), (1, 1));
            assert_eq!(state.disabled, fresh.disabled);
            assert_eq!(state.counts, fresh.counts);
            assert_eq!(state.counts.get(&node), state.counts.get(&other));
            assert_eq!(state.disabled.contains(&node), (1..=3).contains(&i));
        }
        assert_eq!(host.sim().state_hash(), before);
    }
}

#[test]
fn switching_sessions_on_the_same_frame_invalidates_presented_and_live_state() {
    let rules = RULES.replace("Abilities=Act\n", "").replace(
        "TriggerMode=Active",
        "TriggerMode=Active\nSubject=House\nStartCondition=Shown",
    );
    let (mut funded, mut state, _) = with_rules(&rules, UI);
    let (mut empty, _, _) = with_rules(&rules, UI);
    funded
        .step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: funded.symbols().counter("Gate").unwrap(),
            delta: 1,
        }])
        .unwrap();
    empty.step(&[]).unwrap();
    let node = id(&state, "Timed");
    let selection = BTreeSet::new();
    state.resolve(&funded, &selection, [800, 600]).unwrap();
    state.commit_presented(false);
    assert!(!state.disabled.contains(&node));
    assert!(!state.presented_disabled(node));
    state.resolve(&empty, &selection, [800, 600]).unwrap();
    assert!(state.disabled.contains(&node));
    assert!(state.presented_layout().is_none());
}

#[test]
fn house_inputs_skip_unrelated_ticks_but_never_stale_a_button() {
    let rules = RULES
        .replace("Abilities=Act\n", "")
        .replace("Gate,0)", "Actions,1)")
        .replace(
            "TriggerMode=Active",
            concat!(
                "TriggerMode=Active\nSubject=House\nStartCondition=Shown\n",
                "Cooldown=3\nCost=Cash(1)\nCostMode=Prepay",
            ),
        )
        + "[Counter:Cash]\nScope=House\nMin=0\nMax=4\nInitial=2\n"
        + "[Counter:Actions]\nScope=House\nMin=0\nMax=4\nInitial=0\n";
    let (mut host, mut state, _) = with_rules(&rules, UI);
    let node = id(&state, "Timed");
    let selection = BTreeSet::new();
    let house = HouseId(0);
    let counter = |name: &str, delta: i64| Command::AddCounter {
        target: ScopeTarget::House(house),
        counter: host.symbols().counter(name).unwrap(),
        delta,
    };
    let unlock = counter("Gate", 1);
    let lose = counter("Gate", -1);
    let spend = counter("Cash", -1);
    let fund = counter("Cash", 1);
    let cast = Command::RequestAbility {
        house,
        caster: engine_sim::AbilityCaster::House(house),
        ability: host.symbols().ability("Act").unwrap(),
    };
    let check = |state: &mut CanvasState, host: &SessionHost, enabled: bool| {
        let before = host.sim().state_hash();
        state.resolve(host, &selection, [800, 600]).unwrap();
        let cached = state.evaluations();
        state.resolve(host, &selection, [900, 650]).unwrap();
        assert_eq!(cached, state.evaluations());
        let mut fresh = CanvasState::new(state.config.clone(), CanvasAssets::default()).unwrap();
        fresh.resolve(host, &selection, [900, 650]).unwrap();
        assert_eq!(state.disabled, fresh.disabled);
        assert_eq!(
            state.disabled.contains(&node),
            !enabled,
            "tick {}",
            host.sim().frame()
        );
        assert_eq!(host.sim().state_hash(), before);
    };
    check(&mut state, &host, false);
    for _ in 0..4 {
        host.step(&[]).unwrap();
        check(&mut state, &host, false);
    }
    assert_eq!(state.evaluations(), (1, 1));
    host.step(&[unlock]).unwrap();
    check(&mut state, &host, true);
    assert_eq!(state.evaluations(), (2, 2));
    host.step(&[cast]).unwrap();
    for name in ["Cash", "Actions"] {
        assert_eq!(
            host.sim().counter(
                ScopeTarget::House(house),
                host.symbols().counter(name).unwrap()
            ),
            Some(1),
            "{name}"
        );
    }
    check(&mut state, &host, false);
    for _ in 0..3 {
        host.step(&[]).unwrap();
    }
    check(&mut state, &host, true);
    host.step(&[spend]).unwrap();
    check(&mut state, &host, false);
    host.step(&[fund]).unwrap();
    check(&mut state, &host, true);
    assert_eq!(state.evaluations().1, 2);
    host.step(&[lose]).unwrap();
    check(&mut state, &host, false);
}

#[test]
fn changing_predicate_is_never_reused_between_ticks() {
    let rules = RULES.replace(
        "Cond_ValueGTE(Counter(OwnerHouse,Gate),1)",
        "Cond_Chance(50%,1)",
    );
    let (mut host, mut state, _) = with_rules(&rules, UI);
    for _ in 0..5 {
        host.step(&[]).unwrap();
        state.resolve(&host, &BTreeSet::new(), [800, 600]).unwrap();
    }
    assert_eq!(state.evaluations().1, 5);
}

#[test]
fn losing_a_provider_invalidates_visibility_and_the_authorization_gate() {
    let rules=RULES
        .replace("Abilities=Act\n","")
        .replace("Cond_ValueGTE(Counter(OwnerHouse,Gate),1)","Cond_OwnerHasEntityWithTag(Caster)")
        .replace("TriggerMode=Active","Subject=House\nGrantTag=GrantKey\nTriggerMode=Active\nStartCondition=Cond_HasTag(OwnerHouse,GrantKey)")
        .replace("Effect=Eff_ApplyStatus(Self,Window)","Effect=Eff_SetTag(OwnerHouse,GrantKey,true)")
        +"[Tag:GrantKey]\n[Event:Withdraw]\nGlobal=yes\nEvent=OnHouseTagChanged(Caster,Lost)\nEffect=Eff_SetTag(OwnerHouse,GrantKey,false)\n";
    let (mut host, mut state, ids) = with_rules(&rules, UI);
    let button = id(&state, "Timed");
    let hidden = id(&state, "Hidden");
    for step in 0..3 {
        if step == 1 {
            host.step(&[]).unwrap();
        }
        if step == 2 {
            host.step(&[Command::Despawn { entity: ids[2] }]).unwrap();
        }
        let layout = state.resolve(&host, &BTreeSet::new(), [800, 600]).unwrap();
        assert_eq!(layout.nodes.iter().any(|item| item.id == hidden), step != 2);
        assert_eq!(state.disabled.contains(&button), step == 2);
    }
    assert_eq!(state.evaluations(), (2, 2));
}
