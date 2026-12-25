// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pure-INI acceptance for the generic Ability AbandonWhen policy: three
//! unrelated trigger contexts share one house queue and never cross-cancel.

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::vrules::{StripMode, export_runtime_rules, read_runtime_rules};
use engine_schema::{AbilityId, CounterId, QueueManagerId, TemplateId, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

const BASE_INI: &str = "\
[Counter:Money]\nScope=House\nMin=0\nMax=1000\nInitial=1000\n\
[Counter:TechGate]\nScope=Global\nMin=0\nMax=10\nInitial=10\n\
[Tag:RadarNode]\n\
[Condition:HasRadarNode]\nOp=Cond_OwnerHasEntityWithTag(RadarNode)\n\
[Condition:NotRadarNode]\nNot=HasRadarNode\n\
[Condition:SideBelowFive]\nOp=Cond_ValueLT(Side(OwnerHouse),5)\n\
[Condition:NotSideBelowFive]\nNot=SideBelowFive\n\
[Condition:TechHigh]\nOp=Cond_ValueGTE(Counter(Global,TechGate),5)\n\
[Condition:TechDropped]\nNot=TechHigh\n\
[QueueManager:Queue]\nScope=House\nConcurrency=1\nCapacity=8\nExitOffsets=Offset(1,0)\n\
[Entity:Factory]\nAbilities=BuildTech,BuildRadar,BuildSide,BuildKeep\n\
[Entity:Node]\nTags=RadarNode\n\
[Entity:ProdTech]\n\
[Entity:ProdRadar]\n\
[Entity:ProdSide]\n\
[Entity:ProdKeep]\n";

fn ability_block(name: &str, product: &str, abandon: Option<&str>) -> String {
    let abandon_line = abandon.map_or_else(String::new, |c| format!("AbandonWhen={c}\n"));
    format!(
        "[Ability:{name}]\nTriggerMode=Active\nQueueManager=Queue\nChargeModifier=BuildSpeed\n\
         ChargeTime=40\nProduceEntity={product}\nCostMode=DuringCharge\nCost=Money(40)\n{abandon_line}"
    )
}

fn full_ini() -> String {
    let mut ini = String::from(BASE_INI);
    ini.push_str(&ability_block("BuildTech", "ProdTech", Some("TechDropped")));
    ini.push_str(&ability_block(
        "BuildRadar",
        "ProdRadar",
        Some("NotRadarNode"),
    ));
    ini.push_str(&ability_block(
        "BuildSide",
        "ProdSide",
        Some("NotSideBelowFive"),
    ));
    ini.push_str(&ability_block("BuildKeep", "ProdKeep", None));
    ini
}

struct World {
    sim: Sim,
    factory: EntityId,
    node: EntityId,
    money: CounterId,
    tech_gate: CounterId,
    tech: AbilityId,
    radar: AbilityId,
    side: AbilityId,
    keep: AbilityId,
    manager: QueueManagerId,
    prod_tech: TemplateId,
    prod_keep: TemplateId,
}

fn pos(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    }
}

fn test_map() -> Arc<StaticMap> {
    let cells = (0..16)
        .flat_map(|y| {
            (0..16).map(move |x| {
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
        .collect();
    Arc::new(StaticMap::from_cells(cells).unwrap())
}

fn spawn(t: TemplateId, x: i64, y: i64) -> Command {
    Command::Spawn {
        template: t,
        house: HouseId(0),
        position: pos(x, y),
    }
}

fn world(side: u32) -> World {
    configured_world(side, &full_ini())
}

fn configured_world(side: u32, ini: &str) -> World {
    let c = compile_ini("abandon-when.ini", ini).unwrap();
    let factory_t = c.symbols.template("Factory").unwrap();
    let node_t = c.symbols.template("Node").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let tech_gate = c.symbols.counter("TechGate").unwrap();
    let tech = c.symbols.ability("BuildTech").unwrap();
    let radar = c.symbols.ability("BuildRadar").unwrap();
    let side_a = c.symbols.ability("BuildSide").unwrap();
    let keep = c.symbols.ability("BuildKeep").unwrap();
    let manager = c.rules.abilities[tech.0 as usize].queue_manager.unwrap();
    let prod_tech = c.symbols.template("ProdTech").unwrap();
    let prod_keep = c.symbols.template("ProdKeep").unwrap();
    let mut sim =
        Sim::try_new_on_map(c.rules, vec![HouseSetup { side, alliance: 0 }], test_map()).unwrap();
    sim.step(&[spawn(factory_t, 3, 3), spawn(node_t, 8, 8)])
        .unwrap();
    let mut factory = None;
    let mut node = None;
    for e in sim.entities() {
        if sim.template(e) == Some(factory_t) {
            factory = Some(e);
        } else if sim.template(e) == Some(node_t) {
            node = Some(e);
        }
    }
    World {
        sim,
        factory: factory.unwrap(),
        node: node.unwrap(),
        money,
        tech_gate,
        tech,
        radar,
        side: side_a,
        keep,
        manager,
        prod_tech,
        prod_keep,
    }
}

fn request(caster: EntityId, ability: AbilityId) -> Command {
    Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }
}

fn enqueue(w: &mut World, ability: AbilityId, count: usize) {
    for _ in 0..count {
        assert!(
            w.sim
                .observe_production_admission(HouseId(0), w.factory, ability, &mut 16_384)
                .unwrap(),
            "ability should be admitted before trigger"
        );
        w.sim.step(&[request(w.factory, ability)]).unwrap();
    }
}

fn balance(w: &World) -> i64 {
    w.sim
        .counter(ScopeTarget::House(HouseId(0)), w.money)
        .unwrap()
}

fn queue_ids(w: &World, ability: AbilityId) -> Vec<u64> {
    w.sim
        .house_production_queue(HouseId(0), w.manager)
        .into_iter()
        .filter(|o| o.ability == ability)
        .map(|o| o.id.0)
        .collect()
}

#[test]
fn abandon_when_revoked_during_paid_exit_cancels_the_cast_and_returns_escrow() {
    let ini = full_ini().replace(
        "ProduceEntity=ProdTech",
        "ProduceEntity=ProdTech\nProductPlacement=Exit(12)",
    );
    let mut w = configured_world(3, &ini);
    let tech = w.tech;
    enqueue(&mut w, tech, 1);
    for _ in 0..60 {
        if w.sim.releasing_product(w.factory) == Some(w.prod_tech) {
            break;
        }
        w.sim.step(&[]).unwrap();
    }
    assert_eq!(w.sim.releasing_product(w.factory), Some(w.prod_tech));
    assert_eq!(balance(&w), 960);
    w.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Global,
            counter: w.tech_gate,
            delta: -10,
        }])
        .unwrap();
    assert!(queue_ids(&w, tech).is_empty());
    assert_eq!(w.sim.releasing_product(w.factory), None);
    for _ in 0..20 {
        w.sim.step(&[]).unwrap();
        assert_eq!(balance(&w), 1000);
        assert!(
            !w.sim
                .entities()
                .any(|e| w.sim.template(e) == Some(w.prod_tech))
        );
    }
}

#[test]
fn abandon_when_global_switch_cancels_only_matching_orders_and_completes_keep() {
    let mut w = world(3);
    let (tech, keep) = (w.tech, w.keep);
    enqueue(&mut w, tech, 3);
    enqueue(&mut w, keep, 1);
    for _ in 0..8 {
        w.sim.step(&[]).unwrap();
    }
    assert_eq!(queue_ids(&w, w.tech).len(), 3);
    assert!(balance(&w) < 1000, "charging debited installments");
    w.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Global,
            counter: w.tech_gate,
            delta: -10,
        }])
        .unwrap();
    assert!(
        queue_ids(&w, w.tech).is_empty(),
        "tech-gated orders abandoned"
    );
    assert_eq!(queue_ids(&w, w.keep).len(), 1, "keep order survives");
    assert_eq!(balance(&w), 1000, "all paid installments refunded once");
    for _ in 0..120 {
        w.sim.step(&[]).unwrap();
    }
    assert_eq!(queue_ids(&w, w.keep).len(), 0);
    assert!(
        w.sim
            .entities()
            .any(|e| w.sim.template(e) == Some(w.prod_keep))
    );
    assert!(
        !w.sim
            .entities()
            .any(|e| w.sim.template(e) == Some(w.prod_tech))
    );
    assert_eq!(
        balance(&w),
        960,
        "only the surviving keep order paid its 40"
    );
}

#[test]
fn abandon_when_provider_loss_and_respawn_never_reuse_stale_handles_or_double_refund() {
    let mut w = world(3);
    let radar = w.radar;
    enqueue(&mut w, radar, 2);
    for _ in 0..5 {
        w.sim.step(&[]).unwrap();
    }
    assert!(balance(&w) < 1000);
    let old_node = w.node;
    w.sim
        .step(&[Command::Despawn { entity: old_node }])
        .unwrap();
    assert!(queue_ids(&w, w.radar).is_empty());
    assert_eq!(balance(&w), 1000);
    for _ in 0..10 {
        w.sim.step(&[]).unwrap();
    }
    assert_eq!(balance(&w), 1000, "refund is never credited twice");
    assert_eq!(w.sim.template(old_node), None, "old handle is stale");
    let fresh_t = compile_ini("abandon-when-node2.ini", &full_ini())
        .unwrap()
        .symbols
        .template("Node")
        .unwrap();
    w.sim.step(&[spawn(fresh_t, 10, 10)]).unwrap();
    assert!(
        w.sim
            .observe_production_admission(HouseId(0), w.factory, radar, &mut 16_384)
            .unwrap()
    );
    enqueue(&mut w, radar, 1);
    assert_eq!(queue_ids(&w, w.radar).len(), 1);
    assert_eq!(queue_ids(&w, w.keep).len(), 0);
}

#[test]
fn abandon_when_side_condition_evaluates_house_scope_for_matching_house() {
    // Side 3 satisfies SideBelowFive so NotSideBelowFive is false: orders proceed.
    let mut keep_world = world(3);
    let side = keep_world.side;
    enqueue(&mut keep_world, side, 2);
    for _ in 0..5 {
        keep_world.sim.step(&[]).unwrap();
    }
    assert_eq!(queue_ids(&keep_world, keep_world.side).len(), 2);
    assert!(balance(&keep_world) < 1000);

    // Side 6 makes NotSideBelowFive true: admitted order is cancelled and refunded.
    let mut cancel_world = world(6);
    let side = cancel_world.side;
    enqueue(&mut cancel_world, side, 2);
    for _ in 0..4 {
        cancel_world.sim.step(&[]).unwrap();
    }
    assert!(queue_ids(&cancel_world, cancel_world.side).is_empty());
    assert_eq!(balance(&cancel_world), 1000);
}

#[test]
fn abandon_when_is_deterministic_across_replays_and_vrules_roundtrip() {
    let c = compile_ini("abandon-when-vrules.ini", &full_ini()).unwrap();
    let runtime =
        read_runtime_rules(&export_runtime_rules(&c, StripMode::Bindings).unwrap()).unwrap();
    assert_eq!(c.rules.fingerprint(), runtime.rules.fingerprint());
    let tech = c.symbols.ability("BuildTech").unwrap();
    assert!(
        runtime.rules.abilities[tech.0 as usize]
            .abandon_when
            .is_some()
    );
    assert_eq!(
        runtime.rules.abilities[tech.0 as usize].abandon_when,
        c.rules.abilities[tech.0 as usize].abandon_when
    );

    let run = || {
        let mut w = world(3);
        let mut hashes = Vec::new();
        let tech = w.tech;
        enqueue(&mut w, tech, 2);
        for _ in 0..4 {
            w.sim.step(&[]).unwrap();
            hashes.push(w.sim.state_hash());
        }
        w.sim
            .step(&[Command::AddCounter {
                target: ScopeTarget::Global,
                counter: w.tech_gate,
                delta: -10,
            }])
            .unwrap();
        hashes.push(w.sim.state_hash());
        hashes
    };
    assert_eq!(run(), run());
}

#[test]
fn abandon_when_rejects_unknown_condition_and_non_queue_ability() {
    let base = full_ini();
    let bad_ref = format!(
        "{base}\n[Ability:BadRef]\nTriggerMode=Active\nQueueManager=Queue\nProduceEntity=ProdKeep\nAbandonWhen=NoSuchCondition\n"
    );
    assert!(compile_ini("bad-abandon-ref.ini", &bad_ref).is_err());

    let unknown_key = format!(
        "{base}\n[Ability:BadKey]\nTriggerMode=Active\nQueueManager=Queue\nProduceEntity=ProdKeep\nAbandonUnless=TechDropped\n"
    );
    assert!(compile_ini("bad-abandon-key.ini", &unknown_key).is_err());

    let no_queue = format!(
        "{base}\n[Entity:Solo]\nAbilities=SoloCast\n[Ability:SoloCast]\nTriggerMode=Active\nEffects=Eff_SetTag(Self,RadarNode,true)\nAbandonWhen=TechDropped\n"
    );
    let c = compile_ini("no-queue-abandon.ini", &no_queue).unwrap();
    let res = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        test_map(),
    );
    assert!(
        res.is_err(),
        "AbandonWhen without QueueManager must fail sim validation"
    );
}
