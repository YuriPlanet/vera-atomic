// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn place_lab(host: &mut crate::session::SessionHost, name: &str) {
    use engine_map::CellCoord;
    use engine_sim::{AbilityTarget, Command, HouseId, Position};
    let house = HouseId(0);
    let template = host.symbols().template(name).unwrap();
    host.step(&[Command::Spawn {
        house,
        template,
        position: Position {
            x: engine_math::SimFixed::from_bits(1 << 31),
            y: engine_math::SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let caster = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(template))
        .unwrap();
    host.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability: host.symbols().ability("Ability_PlaceBuilding").unwrap(),
    }])
    .unwrap();
    let cast = host.sim().cast_sessions(caster)[0].id;
    host.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: engine_sim::AbilityCaster::Entity(caster),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 5, y: 10 }),
    }])
    .unwrap();
}

#[test]
fn skirmish_pack_factory_door_leads_the_exit_and_closes_after_clearance() {
    use engine_sim::{Command, HouseId, ScopeTarget};
    for (building, yard, side, train, hatch) in [
        ("GAWEAP", "GACNST", 0, "MTNK_Train", false),
        ("GAWEAP", "GACNST", 0, "SHAD_Train", true),
        ("NAWEAP", "NACNST", 5, "HTNK_Train", false),
        ("NAWEAP", "NACNST", 5, "ZEP_Train", true),
        ("NAWEAP", "NACNST", 5, "HIND_Train", true),
        ("NAWEAP", "NACNST", 5, "SCHP_Train", true),
        ("YAWEAP", "YACNST", 9, "LTNK_Train", false),
        ("YAWEAP", "YACNST", 9, "DISK_Train", true),
    ] {
        let (mut host, config, factory) = placed_building(building, yard, side);
        let house = HouseId(0);
        if hatch && side != 0 {
            place_lab(&mut host, if side == 5 { "NATECH" } else { "YATECH" });
        }
        let credit = |name: &str| Command::AddCounter {
            target: ScopeTarget::House(house),
            counter: host.symbols().counter(name).unwrap(),
            delta: 10000,
        };
        host.step(&[credit("Economy_Credits"), credit("Power_Supply")])
            .unwrap();
        let ability = host.symbols().ability(train).unwrap();
        let def = &host.rules().abilities[ability.0 as usize];
        let product = def.produce_entity.unwrap();
        let cost = def.payment.first().unwrap().cost;
        let balance = |host: &crate::session::SessionHost| {
            host.sim()
                .counter(ScopeTarget::House(house), cost.counter)
                .unwrap()
        };
        let paid = balance(&host) - cost.amount;
        host.step(&[Command::RequestAbility {
            house,
            caster: factory.into(),
            ability,
        }])
        .unwrap();
        let charged = host.sim().production_queue(factory)[0].due_frame.unwrap();
        let mut slots = Slots::default();
        let mut ticks = Vec::new();
        let mut born = None;
        let mut moving = None;
        let mut released = None;
        for _ in 0..1500 {
            host.step(&[]).unwrap();
            let frame = host.snapshot();
            let producer = frame
                .entities
                .iter()
                .find(|x| x.template_id == host.symbols().template(building).unwrap().0)
                .unwrap();
            slots.begin();
            slots.observe_cues(Some(&config), &frame, &frame.transient_fx.cues);
            slots.index_deliveries(Some(&host), &frame, Some(&config));
            for cue in &frame.transient_fx.cues {
                if let CueKind::UnitProduced { factory, .. } = cue.kind
                    && factory == producer.handle
                {
                    assert_eq!(born.replace(frame.frame), None, "duplicate birth {train}");
                }
            }
            if let Some(birth) = born {
                assert_eq!(birth, charged + 1);
                let unit = host
                    .sim()
                    .entities()
                    .find(|&id| host.sim().template(id) == Some(product))
                    .unwrap();
                let base = host.sim().position(factory).unwrap().cell_floor();
                let pose = host.sim().spatial_pose(unit).unwrap();
                let center =
                    |n: i32| engine_math::SimFixed::from_bits((i64::from(n) << 32) + (1 << 31));
                let start = engine_sim::Position {
                    x: center(base.x + 2),
                    y: center(base.y + 1),
                };
                let linked = host.sim().exit_tethered(unit);
                assert_eq!(host.sim().exit_product(factory), linked.then_some(unit));
                if linked && (pose.position != start || pose.layer == engine_sim::Layer::Air) {
                    moving.get_or_insert(frame.frame);
                }
                if !linked && released.is_none() {
                    released = Some(frame.frame);
                    if !hatch {
                        assert_eq!(
                            pose.position.cell_floor(),
                            engine_map::CellCoord {
                                x: base.x + 4,
                                y: base.y + 1
                            }
                        );
                    }
                }
            }
            if frame.frame >= charged {
                assert_eq!(balance(&host), paid, "{train} debited after completion");
                assert_eq!(
                    frame
                        .entities
                        .iter()
                        .filter(|e| e.template_id == product.0)
                        .count(),
                    usize::from(born.is_some()),
                    "unexpected spawn {train}"
                );
                assert_eq!(
                    host.sim().production_queue_is_empty(factory),
                    born.is_some()
                );
            }
            let selection = slots.select(
                config.layers(producer.template_id),
                producer,
                Some(&host),
                frame.frame,
                None,
                None,
            );
            if let Some(layer) = selection.replacement {
                let layers = config.layers(producer.template_id);
                assert_eq!(
                    layers[layer].name,
                    if hatch { "Layer_Roof" } else { "Layer_Exit" },
                    "{train} at {}",
                    frame.frame
                );
                for (index, name) in layers.iter().map(|l| l.name.as_str()).enumerate() {
                    if ["Layer_UnderDoor", "Layer_UnderRoof"].contains(&name) {
                        assert_eq!(
                            selection.poses[index].is_some(),
                            (name == "Layer_UnderRoof") == hatch
                        );
                    }
                }
                ticks.push(frame.frame);
            }
            slots.finish();
            if released.is_some()
                && !ticks.is_empty()
                && host.sim().releasing_product(factory).is_none()
            {
                break;
            }
        }
        let t = born.unwrap() + 1;
        let moving = moving.unwrap();
        let released = released.unwrap();
        let closed = host.sim().frame();
        println!(
            "{train} paid={charged} birth={} door={t} start={moving} released={released} closed={closed}",
            t - 1
        );
        assert!(
            (42..=48).contains(&(moving - t - u64::from(hatch))),
            "{train}"
        );
        match train {
            "MTNK_Train" => assert_eq!(released - moving + 1, 29),
            "HTNK_Train" => assert_eq!(released - moving + 1, 33),
            "ZEP_Train" => assert_eq!(released - moving + 1, 63),
            "SHAD_Train" => assert_eq!(released - moving + 1, 13),
            "HIND_Train" => assert_eq!(released - moving + 1, 3),
            "SCHP_Train" => assert_eq!(released - moving + 1, 26),
            "DISK_Train" => assert_eq!(released - moving + 1, 47),
            _ => (),
        }
        assert!((40..=55).contains(&(closed - released)), "{train}");
        assert_eq!(ticks, (t..closed).collect::<Vec<_>>(), "{building}");
    }
}
