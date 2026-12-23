// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::vrules::{StripMode, export_runtime_rules, read_runtime_rules};

pub(super) fn rules() -> String {
    RULES
        .replace(
            "RouteCycle.Period=1",
            "RouteCycle.Period=1\nRouteCycle.DepotLink=Home\nRouteCycle.DockOffset=Offset(-1,0)",
        )
        .replace("[Entity:Depot]", "[Entity:Depot]\nAbilities=Hire")
        + "\n[Tag:Linked]\n[DataLink:Home]\nOnSourceLost=Keep\nApplyToChild=Eff_SetTag(Child,Linked,true)\n[QueueManager:Workers]\nCapacity=1\nExitOffsets=Offset(-1,0)\n[Ability:Hire]\nTriggerMode=Active\nQueueManager=Workers\nChargeTime=1\nProduceEntity=Worker\nDataLink=Home\n"
}

#[test]
fn bound_depot_is_checked_at_compile_and_survives_stripping() {
    let ini = rules();
    assert!(
        compile_ini(
            "route.ini",
            &ini.replace("DepotLink=Home", "DepotLink=Depot")
        )
        .is_err()
    );
    let ini = ini.replace("OnSourceLost=Keep", "OnSourceLost=FollowTransform");
    let c = compile_ini("route.ini", &ini).unwrap();
    let bytes = export_runtime_rules(&c, StripMode::All).unwrap();
    let loaded = read_runtime_rules(&bytes).unwrap();
    let id = c.symbols.template("Worker").unwrap().0 as usize;
    let depot = loaded.rules.entities[id]
        .route_cycle
        .as_ref()
        .unwrap()
        .depot;
    assert_eq!(
        loaded.rules.data_links[depot.link.unwrap().0 as usize].on_source_lost,
        Some(engine_schema::SourceLost::FollowTransform)
    );
    assert_eq!(
        depot,
        c.rules.entities[id].route_cycle.as_ref().unwrap().depot
    );
}

#[test]
fn two_crews_return_only_to_their_respective_live_sources() {
    let ini=rules()
        .replace("Capacity=1\nExitOffsets=Offset(-1,0)", "Capacity=5\nExitOffsets=Offset(-1,0),Offset(-1,1),Offset(0,-1),Offset(1,-1),Offset(2,0)")
        .replace("RouteCycle.DockOffset=Offset(-1,0)","RouteCycle.UnloadTicks=2")
        .replace("Cell(4,2,40)", "Cell(4,2,40),Cell(5,2,40),Cell(6,2,40),Cell(7,2,40),Cell(7,3,40)");
    let (mut sim, symbols) = setup(&ini);
    let house = HouseId(0);
    let ids: Vec<_> = sim.entities().collect();
    let depot = symbols.template("Depot").unwrap();
    let worker = symbols.template("Worker").unwrap();
    sim.step(&[
        Command::Despawn { entity: ids[0] },
        Command::Spawn {
            template: depot,
            house,
            position: pos(1, 3),
        },
    ])
    .unwrap();
    let first = ids[2];
    let second = sim
        .entities()
        .find(|&e| e != first && sim.template(e) == Some(depot) && sim.owner(e) == Some(house))
        .unwrap();
    let order = |caster: engine_sim::EntityId| Command::RequestAbility {
        house,
        caster: caster.into(),
        ability: symbols.ability("Hire").unwrap(),
    };
    let mut associates = Vec::new();
    for home in [first, second] {
        let orders: Vec<_> = (0..5).map(|_| order(home)).collect();
        sim.step(&orders).unwrap();
        for _ in 0..15 {
            sim.step(&[]).unwrap();
        }
        let previous = associates.len();
        for e in sim.entities().filter(|&e| sim.template(e) == Some(worker)) {
            if !associates.iter().any(|&(id, _)| id == e) {
                associates.push((e, home));
            }
        }
        assert_eq!(associates.len() - previous, 5);
    }
    let mut visited = vec![false; associates.len()];
    for _ in 0..350 {
        for (i, &(unit, home)) in associates.iter().enumerate() {
            if let Some((target, at_dock)) = sim.route_delivery(unit) {
                assert_eq!(target, home);
                visited[i] |= at_dock;
            }
        }
        if visited.iter().all(|&v| v) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(visited.iter().all(|&v| v), "{visited:?}");
    assert!(
        sim.counter(ScopeTarget::House(house), symbols.counter("Money").unwrap())
            .unwrap()
            > 0
    );
}

#[test]
fn bound_return_ignores_a_nearer_depot_and_reused_source_slot() {
    check_delivery_interruption(false, "Keep");
    check_delivery_interruption(false, "FollowTransform");
}

#[test]
fn source_transform_pauses_and_resumes_return_without_losing_cargo() {
    check_delivery_interruption(true, "FollowTransform");
}

fn check_delivery_interruption(transform: bool, policy: &str) {
    let ini = rules()
        .replace("Abilities=Hire", "Abilities=Hire,Pack")
        .replace("OnSourceLost=Keep", &format!("OnSourceLost={policy}"))
        + "\n[Ability:Pack]\nTriggerMode=Active\nEffects=Eff_TransformEntity(Self,Packed)\n[Entity:Packed]\nAbilities=Unpack\n[Ability:Unpack]\nTriggerMode=Active\nEffects=Eff_TransformEntity(Self,Depot)\n";
    let (mut sim, symbols) = setup(&ini);
    let house = HouseId(0);
    let ids: Vec<_> = sim.entities().collect();
    let factory = ids[2];
    let depot = symbols.template("Depot").unwrap();
    let worker = symbols.template("Worker").unwrap();
    let ore = symbols.counter("OreCargo").unwrap();
    let money = symbols.counter("Money").unwrap();
    sim.step(&[
        Command::Despawn { entity: ids[0] },
        Command::Spawn {
            template: depot,
            house,
            position: pos(2, 0),
        },
        Command::RequestAbility {
            house,
            caster: factory.into(),
            ability: symbols.ability("Hire").unwrap(),
        },
    ])
    .unwrap();
    sim.step(&[]).unwrap();
    let child = sim
        .entities()
        .find(|&e| sim.template(e) == Some(worker))
        .unwrap();
    let other = sim
        .entities()
        .find(|&e| e != factory && sim.template(e) == Some(depot) && sim.owner(e) == Some(house))
        .unwrap();
    let mut delivered = false;
    let mut returning = false;
    for _ in 0..120 {
        sim.step(&[]).unwrap();
        if sim.counter(ScopeTarget::House(house), money).unwrap() > 0 {
            delivered = true;
        }
        if let Some((home, _)) = sim.route_delivery(child) {
            assert_eq!(home, factory);
            assert!(sim.delivery_resource(child, other).is_none());
            if delivered && sim.counter(ScopeTarget::Entity(child), ore).unwrap() > 0 {
                returning = true;
                break;
            }
        }
    }
    assert!(delivered && returning);
    let funds = sim.counter(ScopeTarget::House(house), money);
    let cargo = sim.counter(ScopeTarget::Entity(child), ore);
    assert!(cargo.unwrap() > 0);
    if transform {
        let change = |caster: engine_sim::EntityId, name| Command::RequestAbility {
            house,
            caster: caster.into(),
            ability: symbols.ability(name).unwrap(),
        };
        sim.step(&[change(factory, "Pack")]).unwrap();
        let packed = sim
            .entities()
            .find(|&e| sim.template(e) == symbols.template("Packed"))
            .unwrap();
        assert_ne!(packed, factory);
        for _ in 0..30 {
            sim.step(&[]).unwrap();
            assert_eq!(sim.route_delivery(child), None);
            assert_eq!(sim.counter(ScopeTarget::Entity(child), ore), cargo);
            assert_eq!(sim.counter(ScopeTarget::House(house), money), funds);
        }
        sim.step(&[change(packed, "Unpack")]).unwrap();
        let factory = sim
            .entities()
            .find(|&e| e != other && sim.owner(e) == Some(house) && sim.template(e) == Some(depot))
            .unwrap();
        for _ in 0..120 {
            sim.step(&[]).unwrap();
            if let Some((home, _)) = sim.route_delivery(child) {
                assert_eq!(home, factory);
            }
            if sim.counter(ScopeTarget::House(house), money) != funds {
                assert_eq!(
                    sim.counter(ScopeTarget::House(house), money),
                    Some(funds.unwrap() + 10 * cargo.unwrap())
                );
                return;
            }
        }
        panic!("return did not resume after unpacking");
    }
    sim.step(&[
        Command::Despawn { entity: factory },
        Command::Spawn {
            template: depot,
            house,
            position: pos(9, 2),
        },
    ])
    .unwrap();
    for _ in 0..60 {
        sim.step(&[]).unwrap();
        assert_eq!(sim.route_delivery(child), None);
        assert_eq!(sim.counter(ScopeTarget::House(house), money), funds);
        assert_eq!(sim.counter(ScopeTarget::Entity(child), ore), cargo);
    }
}
