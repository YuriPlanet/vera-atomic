// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The same visible production icon must issue a concrete, replayable caster.
use super::*;
use crate::app::skirmish::pack;

fn pair(overlay: &str) -> (SessionHost, WindowSidebar, EntityId, EntityId) {
    let mut host = pack::fixture("service-orders.scene.ini", overlay).host;
    host.start_recording().unwrap();
    let base = pack::entity(&host, "AMCV");
    host.step(&[pack::request(&host, base, "AMCV_Deploy")])
        .unwrap();
    pack::place_at(&mut host, "GAPOWR", 8, 1);
    let first = pack::place_at(&mut host, "GAPILE", 11, 1);
    let second = pack::place_at(&mut host, "GAPILE", 14, 1);
    let sidebar = WindowSidebar::load(&pack::scenario_file("sidebar.ini"), &host).unwrap();
    (host, sidebar, first, second)
}

fn click(host: &SessionHost, sidebar: &mut WindowSidebar, name: &str, tab: TacticalTab) -> Command {
    let items = grid(host, sidebar, tab);
    let button = host
        .symbols()
        .iter()
        .find(|e| e.kind == RuleKind::UiButton && e.name == name)
        .unwrap()
        .id;
    let item = items
        .iter()
        .find(|v| v.button.0 == button)
        .unwrap_or_else(|| panic!("missing {name}"));
    let orders = production_click(host, sidebar, item, false);
    assert_eq!(orders.len(), 1, "{orders:?}");
    orders[0].clone()
}

fn infantry(host: &SessionHost, sidebar: &mut WindowSidebar, expected: EntityId) -> Command {
    let command = click(host, sidebar, "E1_Train", TacticalTab::Infantry);
    assert_eq!(command, pack::request(host, expected, "E1_Train"));
    command
}
fn choose(host: &mut SessionHost, id: EntityId) {
    let command = pack::request(host, id, "Factory_SetPrimary");
    let receipt = host.step_with_ability_receipts(&[command]).unwrap();
    assert!(receipt.rejection(0).is_none());
    assert!(chosen(host, id, LOCAL_HOUSE));
}
fn chosen(host: &SessionHost, id: EntityId, observer: HouseId) -> bool {
    let cond = host
        .symbols()
        .iter()
        .find(|e| e.kind == RuleKind::Condition && e.name == "Factory_ChosenProducer")
        .unwrap()
        .id;
    host.sim()
        .observe_entity_condition(observer, id, engine_schema::ConditionId(cond), &mut 1024)
        .unwrap()
}

#[test]
fn chosen_barracks_survives_deselection_delivers_to_its_own_rally_and_replays() {
    let (mut host, mut sidebar, first, second) = pair("");
    let _ = infantry(&host, &mut sidebar, first);
    let target = pack::map_cell(15, 8);
    for (factory, target) in [(first, pack::map_cell(12, 8)), (second, target)] {
        host.step(&[Command::SetRallyPoint {
            house: LOCAL_HOUSE,
            factories: vec![factory],
            target,
        }])
        .unwrap();
        assert_eq!(host.sim().factory_rally_point(factory), Some(target));
    }
    let mut hashes = Vec::new();
    let set = pack::request(&host, second, "Factory_SetPrimary");
    host.step(&[set]).unwrap();
    hashes.push(host.sim().state_hash());
    let order = infantry(&host, &mut sidebar, second);
    host.step(&[order]).unwrap();
    hashes.push(host.sim().state_hash());
    let mut birth = None;
    let mut reached = false;
    for _ in 0..240 {
        host.step(&[]).unwrap();
        hashes.push(host.sim().state_hash());
        if let Some(gi) = host
            .sim()
            .entities()
            .find(|&e| host.sim().template(e) == host.symbols().template("E1"))
        {
            let pos = host.sim().position(gi).unwrap().cell_floor();
            birth.get_or_insert(pos);
            if pos == target {
                reached = true;
                break;
            }
        }
    }
    assert_eq!(birth, Some(pack::map_cell(15, 3)));
    assert!(reached);
    let replay = host.finish_recording().unwrap();
    let verified = host.verify(&replay).unwrap();
    assert!(verified.ends_with(&hashes));
    choose(&mut host, first);
    assert!(!chosen(&host, second, LOCAL_HOUSE));
    let _ = infantry(&host, &mut sidebar, first);
}

#[test]
fn selected_barracks_does_not_override_an_independent_class_or_survive_loss_of_ownership() {
    let (mut host, mut sidebar, first, second) = pair("");
    choose(&mut host, second);
    let yard = pack::entity(&host, "GACNST");
    choose(&mut host, yard);
    assert!(chosen(&host, second, LOCAL_HOUSE));
    let _ = infantry(&host, &mut sidebar, second);
    let duplicate = pack::request(&host, second, "Factory_SetPrimary");
    assert!(
        host.step_with_ability_receipts(&[duplicate])
            .unwrap()
            .rejection(0)
            .is_some()
    );
    let off = pack::request(&host, second, "Structure_TogglePower");
    assert!(
        host.step_with_ability_receipts(&[off])
            .unwrap()
            .rejection(0)
            .is_some()
    );
    for house in [HouseId(1), LOCAL_HOUSE] {
        let engineer = pack::spawn_at(&mut host, "ENGINEER", house, pack::map_cell(15, 3));
        let ability = host.symbols().ability("Engineer_Capture").unwrap();
        host.step(&[Command::RequestAbility {
            house,
            caster: engineer.into(),
            ability,
        }])
        .unwrap();
        let cast = host.sim().cast_sessions(engineer)[0].id;
        host.step(&[Command::SelectAbilityTarget {
            house,
            caster: engineer.into(),
            cast,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(second),
        }])
        .unwrap();
        for _ in 0..30 {
            if host.sim().owner(second) == Some(house) {
                break;
            }
            host.step(&[]).unwrap();
        }
        assert_eq!(host.sim().owner(second), Some(house));
        assert!(!chosen(&host, second, house));
        let _ = infantry(&host, &mut sidebar, first);
    }
    choose(&mut host, second);
    host.step(&[Command::Despawn { entity: second }]).unwrap();
    let _ = infantry(&host, &mut sidebar, first);
    let rebuilt = pack::place_at(&mut host, "GAPILE", 14, 1);
    assert!(!chosen(&host, rebuilt, LOCAL_HOUSE));
    let _ = infantry(&host, &mut sidebar, first);
}

#[test]
fn switchable_pack_variant_falls_back_and_restores_the_chosen_factory() {
    let overlay = crate::ini::read_bundle(
        &pack::scenario_file("testing/switchable-factories.ini"),
        65536,
    )
    .unwrap();
    let (mut host, mut sidebar, first, second) = pair(&overlay);
    choose(&mut host, second);
    for expected in [first, second] {
        host.step(&[pack::request(&host, second, "Structure_TogglePower")])
            .unwrap();
        assert!(chosen(&host, second, LOCAL_HOUSE));
        let _ = infantry(&host, &mut sidebar, expected);
    }
}
