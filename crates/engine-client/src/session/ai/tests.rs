// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
mod programs;
use crate::session::SessionHost;
use engine_map::TerrainCell;
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{AbilityTarget, HouseSetup, Position};

const RULES: &str = "\
[Counter:Funds]\nScope=House\nMin=0\nMax=10\nInitial=10\n\
[Entity:Caster]\nAbilities=Strike\n\
[Entity:Victim]\nVitality.MaxHP=30\n\
[Ability:Strike]\nTriggerMode=Active\nChargeTime=2\nCooldown=60\n\
CostMode=DuringCharge\nCost=Funds(10)\nCastSteps=Aim\n\
[CastStep:Aim]\nInput=Entity\nEffects=Eff_DealDamage(Target,5)\n";

const AI: &str = "\
[Commander:0]\nPeriod=1\nWork=128\nOrders=Fire\n\
[Order:Fire]\nKind=Cast\nCaster=Caster\nAbility=Strike\n\
Target=Victim\nAim=Entity\nWhen=CounterAtLeast(Funds,10)\n";

fn duel(rules: &str) -> SessionHost {
    let compilation = compile_ini("duel.ini", rules).unwrap();
    let map = StaticMap::from_cells(
        (0..5)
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
    .unwrap();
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
    let spawn = [("Caster", 0, 0), ("Victim", 1, 4), ("Other", 1, 3)]
        .into_iter()
        .filter_map(|(name, house, cell)| {
            let template = compilation.symbols.template(name)?;
            Some(Command::Spawn {
                template,
                house: HouseId(house),
                position: Position {
                    x: SimFixed::from_bits((cell << 32) + (1 << 31)),
                    y: SimFixed::from_bits(1 << 31),
                },
            })
        })
        .collect();
    SessionHost::new(map, compilation, houses, spawn).unwrap()
}

#[test]
fn m11_power_reserve_switches_orders_at_the_exact_margin() {
    let rules = format!("{RULES}\n[Counter:Load]\nScope=House\nMin=0\nMax=10\nInitial=4\n");
    for (op, threshold, fires) in [
        ("PowerBelow", 6, false),
        ("PowerBelow", 7, true),
        ("PowerAtLeast", 6, true),
        ("PowerAtLeast", 7, false),
    ] {
        let mut h = duel(&rules);
        let ai = AI.replace(
            "CounterAtLeast(Funds,10)",
            &format!("{op}(Funds,Load,{threshold})"),
        );
        let plan = AiPlan::compile("power", &ai, h.rules(), h.symbols(), 2).unwrap();
        h.configure_ai(Some(plan)).unwrap();
        let victim = h.sim().entities().nth(1).unwrap();
        for _ in 0..10 {
            h.step(&[]).unwrap();
        }
        assert_eq!(
            h.sim().health(victim),
            Some((if fires { 25 } else { 30 }, 30)),
            "{op} {threshold}"
        );
    }
}

#[test]
fn started_cast_is_targeted_after_its_start_condition_changes() {
    let rules = RULES.replace("TriggerMode=Active", "TriggerMode=Active,Auto");
    let mut host = duel(&rules);
    let plan = AiPlan::compile("duel-ai.ini", AI, host.rules(), host.symbols(), 2).unwrap();
    host.configure_ai(Some(plan)).unwrap();
    let victim = host.sim().entities().nth(1).unwrap();
    let credits = host.symbols().counter("Funds").unwrap();
    for _ in 0..8 {
        host.step(&[]).unwrap();
    }
    let sim = host.sim();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(0)
    );
    assert_eq!(sim.health(victim), Some((25, 30)));
    assert!(sim.ability_diagnostics().is_empty());
}

#[test]
fn named_conditions_are_house_scoped_read_only_and_bounded() {
    use engine_schema::{ConditionId, RuleKind};

    let rules = RULES.to_owned()
        + "\n[Condition:Enough]\nOp=Cond_ValueGTE(Counter(OwnerHouse,Funds),10)\n\
[Condition:EntityOnly]\nOp=Cond_EntityAlive(Self)\n";
    let mut host = duel(&rules);
    let funds = host.symbols().counter("Funds").unwrap();
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(1)),
        counter: funds,
        delta: -10,
    }])
    .unwrap();
    let id = |name: &str| {
        ConditionId(
            host.symbols()
                .iter()
                .find(|s| s.kind == RuleKind::Condition && s.name == name)
                .unwrap()
                .id,
        )
    };
    let condition = Condition::Named(id("Enough"));
    let unsupported = Condition::Named(id("EntityOnly"));
    let map = StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        },
    )])
    .unwrap();
    let units = vec![vec![], vec![]];
    let mut ctx = Context {
        sim: host.sim(),
        rules: host.rules(),
        map: &map,
        house: HouseId(0),
        units: &units,
        frame: host.sim().frame(),
        claimed: &[],
        contacts: &[],
        may_start: true,
        cast: None,
    };
    let hash = host.sim().state_hash();
    let mut counts = BTreeMap::new();
    assert!(test_condition(
        &ctx,
        &condition,
        &mut counts,
        &mut Work(100)
    ));
    ctx.house = HouseId(1);
    assert!(!test_condition(
        &ctx,
        &condition,
        &mut counts,
        &mut Work(100)
    ));
    ctx.house = HouseId(0);
    assert!(!test_condition(
        &ctx,
        &unsupported,
        &mut counts,
        &mut Work(100)
    ));
    let mut limited = Work(2);
    assert!(!test_condition(&ctx, &condition, &mut counts, &mut limited));
    assert_eq!(limited.0, 0);
    assert_eq!(host.sim().state_hash(), hash);
}

#[test]
fn unaffordable_cast_falls_back_to_the_lower_priority_funding_order() {
    let rules = RULES
        .replace("Initial=10", "Initial=0")
        .replace("Abilities=Strike", "Abilities=Strike,Supply")
        .replace("CostMode=DuringCharge", "CostMode=Prepay")
        + "\n[Ability:Supply]\nTriggerMode=Active\nCooldown=60\nEffects=Eff_AddCounter(OwnerHouse,Funds,10)\n";
    let orders = AI
        .replace("Orders=Fire", "Orders=Fire,Fund")
        .replace("When=CounterAtLeast(Funds,10)", "Priority=10")
        + "\n[Order:Fund]\nKind=Request\nCaster=Caster\nAbility=Supply\nPriority=1\n";
    let mut host = duel(&rules);
    let plan = AiPlan::compile("duel-ai.ini", &orders, host.rules(), host.symbols(), 2).unwrap();
    host.configure_ai(Some(plan)).unwrap();
    let victim = host.sim().entities().nth(1).unwrap();
    let funds = host.symbols().counter("Funds").unwrap();
    host.step(&[]).unwrap();
    assert_eq!(
        host.sim().counter(ScopeTarget::House(HouseId(0)), funds),
        Some(10)
    );
    for _ in 0..8 {
        host.step(&[]).unwrap();
        assert!(host.sim().ability_diagnostics().is_empty());
    }
    assert_eq!(host.sim().health(victim), Some((25, 30)));
}

#[test]
fn select_target_stays_with_the_policy_that_started_the_cast() {
    let rules = RULES.to_owned() + "\n[Entity:Other]\nVitality.MaxHP=30\n";
    let orders = AI.replace("Orders=Fire", "Orders=Fire,Alternate")
        + "\n[Order:Alternate]\nKind=Cast\nCaster=Caster\nAbility=Strike\nTarget=Other\nAim=Entity\nPriority=20\nWhen=CounterAtLeast(Funds,20)\n";
    let mut host = duel(&rules);
    let plan = AiPlan::compile("duel-ai.ini", &orders, host.rules(), host.symbols(), 2).unwrap();
    host.configure_ai(Some(plan)).unwrap();
    let entities: Vec<_> = host.sim().entities().collect();
    for _ in 0..8 {
        host.step(&[]).unwrap();
    }
    assert_eq!(host.sim().health(entities[1]), Some((25, 30)));
    assert_eq!(host.sim().health(entities[2]), Some((30, 30)));
}

#[test]
fn same_house_human_cast_keeps_its_own_target_selection() {
    let mut host = duel(RULES);
    let plan = AiPlan::compile("duel-ai.ini", AI, host.rules(), host.symbols(), 2).unwrap();
    host.configure_ai(Some(plan)).unwrap();
    let entities: Vec<_> = host.sim().entities().collect();
    let (caster, target) = (entities[0], entities[1]);
    let house = HouseId(0);
    let ability = host.symbols().ability("Strike").unwrap();
    host.start_recording().unwrap();
    // Recorder preflight can reject an input without advancing the frame.
    let invalid = Command::Patrol {
        house,
        entities: vec![caster],
        points: vec![CellCoord { x: 1, y: 0 }; engine_net::MAX_WAYPOINTS + 1],
        append: false,
    };
    assert!(host.step(&[invalid]).is_err());
    assert_eq!(host.sim().frame(), 1);
    host.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    for _ in 0..5 {
        assert!(host.sim().ability_diagnostics().is_empty());
        host.step(&[]).unwrap();
    }
    assert_eq!(host.sim().health(target), Some((30, 30)));
    let cast = host
        .sim()
        .cast_sessions(caster)
        .into_iter()
        .next()
        .unwrap()
        .id;
    host.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    assert_eq!(host.sim().health(target), Some((25, 30)));
}

#[test]
fn placement_falls_back_when_ore_is_empty_and_another_blueprint_cannot_fit() {
    assert!(small_plan_fits(&[1], None));
}

#[test]
fn spacing_reserves_each_anchor_including_the_other_side_of_the_site() {
    assert!(small_plan_fits(&[0, 3], Some(0)));
    assert!(!small_plan_fits(&[0, 3], Some(1)));
    assert!(small_plan_fits(&[0, 4], Some(1)));
}

fn small_plan_fits(anchors: &[i64], spacing: Option<u16>) -> bool {
    let rules = "\
[Tag:Plans]\n[Entity:Base]\nFootprint=Rect(1,1)\n\
[Entity:Large]\nTags=Plans\nBlueprint=yes\nFootprint=Rect(7,2)\nAbilities=Place\n\
[Entity:Small]\nTags=Plans\nBlueprint=yes\nFootprint=Rect(1,1)\nAbilities=Place\n\
[Ability:Place]\nTriggerMode=Active\nCastSteps=Cell\n\
[CastStep:Cell]\nInput=Cell\nEffects=Eff_PlaceBlueprintAt(Self,TargetCell)\n\
[TileResource:Ore]\nCapacity=10\nInterval=4\nCells=Cell(2,0,0)\n";
    let orders = "\
[Commander:0]\nPeriod=1\nWork=2048\nOrders=Finish\n\
[Order:Finish]\nKind=Place\nSubject=Plans\nAbility=Place\nAnchor=Base\nRadius=5\nToward=Ore\n";
    let compilation = compile_ini("blueprints.ini", rules).unwrap();
    let map = StaticMap::from_cells(
        (0..5)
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
    .unwrap();
    let house = HouseId(0);
    let setup = anchors
        .iter()
        .map(|&x| ("Base", x))
        .chain([("Large", 3), ("Small", 4)])
        .map(|(entity, x)| Command::Spawn {
            template: compilation.symbols.template(entity).unwrap(),
            house,
            position: Position {
                x: SimFixed::from_bits((x << 32) + (1 << 31)),
                y: SimFixed::from_bits(1 << 31),
            },
        })
        .collect();
    let mut host = SessionHost::new(
        map,
        compilation,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        setup,
    )
    .unwrap();
    let orders = match spacing {
        None => orders.to_string(),
        Some(value) => format!("{orders}Spacing={value}\n"),
    };
    let ai = AiPlan::compile(
        "blueprints-ai.ini",
        &orders,
        host.rules(),
        host.symbols(),
        1,
    )
    .unwrap();
    host.configure_ai(Some(ai)).unwrap();
    let ids: Vec<_> = host.sim().entities().collect();
    for _ in 0..6 {
        host.step(&[]).unwrap();
    }
    assert_eq!(
        host.sim().is_blueprint_pending(ids[anchors.len()]),
        Some(true)
    );
    !host
        .sim()
        .is_blueprint_pending(ids[anchors.len() + 1])
        .unwrap()
}
