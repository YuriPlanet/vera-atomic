// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! B1 回归：同一技能同时申请「弹体产物（ProduceEntity 弹道出生）」与
//! 「效果发射（Eff_SpawnEntity -> Write::Launch）」时的同桶预检、队列容量、
//! 火力/来源归因、拒绝洁净性，以及地面出生的生产通知与 OnSpawn 各一次。
//!
//! 验收来源：docs/milestones/m10-ability-plan.md 第 101-105 行 B1 段。
//! 全部用例只使用公开 API 与纯 INI，不依赖内部模块。

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{
    AbilityTarget, Command, HouseId, HouseSetup, Position, PresentationEvent, ScopeTarget, Sim,
};
use std::sync::Arc;

fn position(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    }
}

fn map_16x16() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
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
                .collect(),
        )
        .unwrap(),
    )
}

fn spawn(template: TemplateId, house: u32, x: i64, y: i64) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: position(x, y),
    }
}

fn count_template(sim: &Sim, template: TemplateId) -> usize {
    sim.entities()
        .filter(|&id| sim.template(id) == Some(template))
        .count()
}

fn request_and_select_entity(
    sim: &mut Sim,
    caster: engine_sim::EntityId,
    ability: engine_schema::AbilityId,
    target: engine_sim::EntityId,
) {
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
}

/// 同一技能：弹道产物 BirthShot + 效果发射 EffectShot。
/// `same_queue=true` 时两者共用 Rack（同一发射队列）；否则各用 RackA/RackB。
fn birth_emit_ini(capacity: u32, same_queue: bool) -> String {
    let (queues, links, locomotors, birth_loco, effect_loco): (String, String, String, &str, &str) =
        if same_queue {
            (
            format!("[QueueManager:Rack]\nScope=Entity\nCapacity={capacity}\n"),
            "[DataLink:Mount]\nOnSourceLost=Detach\nRetainQueue=Rack\nReuseDelay=0\n".to_string(),
            "[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\nArc.Height=1\nArc.Frames=4\nLifetime=60\nLaunchDelay=1\nLaunchLink=Mount\n".to_string(),
            "Shell",
            "Shell",
        )
        } else {
            (
            "[QueueManager:RackA]\nScope=Entity\nCapacity=1\n[QueueManager:RackB]\nScope=Entity\nCapacity=1\n".to_string(),
            "[DataLink:MountA]\nOnSourceLost=Detach\nRetainQueue=RackA\nReuseDelay=0\n[DataLink:MountB]\nOnSourceLost=Detach\nRetainQueue=RackB\nReuseDelay=0\n".to_string(),
            "[Locomotor:ShellA]\nMode=Ballistic\nSpeedPerTick=1.5625\nArc.Height=1\nArc.Frames=4\nLifetime=60\nLaunchDelay=1\nLaunchLink=MountA\n[Locomotor:ShellB]\nMode=Ballistic\nSpeedPerTick=1.5625\nArc.Height=1\nArc.Frames=4\nLifetime=60\nLaunchDelay=1\nLaunchLink=MountB\n".to_string(),
            "ShellA",
            "ShellB",
        )
        };
    format!(
        "[Counter:Money]\nScope=House\nMin=0\nMax=1000\nInitial=100\n\
         {queues}\
         {links}\
         {locomotors}\
         [Warhead:Blast]\n\
         [SearchArea:BlastArea]\nRadius=2\nShape=Cylinder\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\nSampleFootprints=yes\n\
         [ValueExpr:BlastDamage]\nExpr=Mul(20,Sub(1,Mul(0.5,Div(Distance(AreaCenter,Target),2))))\n\
         [Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,BlastDamage,Warhead=Blast)\n\
         [Entity:Caster]\nVitality.MaxHP=100\nAbilities=Volley\nEvents=Boost\n\
         [Event:Boost]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,WeaponDamage,2)\n\
         [Entity:BirthShot]\nLocomotor={birth_loco}\nEvents=BirthTimeout\n\
         [Event:BirthTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
         [Entity:EffectShot]\nLocomotor={effect_loco}\nEvents=EffectImpact,EffectTimeout\n\
         [Event:EffectImpact]\nEvent=OnReachTarget\nEffect=Eff_SearchArea(Self,BlastArea,BlastLeaf),Eff_DestroyEntity(Self)\n\
         [Event:EffectTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
         [Entity:Victim]\nVitality.MaxHP=1000\nTags=Target\n\
         [Tag:Target]\n\
         [QueueManager:Prod]\nScope=Entity\nCapacity=2\nExitOffsets=Offset(1,0),Offset(2,0),Offset(3,0)\n\
         [SearchArea:Aim]\nRadius=8\n\
         [Filter:Foe]\nAllowRelation=Enemy\nRequireTags=Target\n\
         [Ability:Volley]\nTriggerMode=Active\nQueueManager=Prod\nSearchArea=Aim\nTargetFilter=Foe\nCastSteps=Pick\nProduceEntity=BirthShot\nEffects=Eff_SpawnEntity(EffectShot)\nCostMode=PayOnCast\nCost=Money(10)\n\
         [CastStep:Pick]\nInput=Entity\n",
        queues = queues,
        links = links,
        locomotors = locomotors,
        birth_loco = birth_loco,
        effect_loco = effect_loco,
    )
}

fn setup_birth_emit(
    ini: &str,
) -> (
    Sim,
    engine_sim::EntityId,
    engine_sim::EntityId,
    TemplateId,
    TemplateId,
    engine_schema::AbilityId,
) {
    let compiled = compile_ini("b1-birth-emit.ini", ini).unwrap();
    let caster_t = compiled.symbols.template("Caster").unwrap();
    let victim_t = compiled.symbols.template("Victim").unwrap();
    let birth_t = compiled.symbols.template("BirthShot").unwrap();
    let effect_t = compiled.symbols.template("EffectShot").unwrap();
    let ability = compiled.symbols.ability("Volley").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map_16x16(),
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(caster_t, 0, 1, 1), spawn(victim_t, 1, 3, 3)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    (sim, ids[0], ids[1], birth_t, effect_t, ability)
}

fn drain_launches(sim: &Sim) -> Vec<(engine_sim::EntityId, TemplateId, engine_sim::EntityId)> {
    sim.presentation_events()
        .iter()
        .filter_map(|event| match event {
            PresentationEvent::ProjectileLaunched {
                projectile,
                template,
                source,
                ..
            } => Some((*projectile, *template, *source)),
            _ => None,
        })
        .collect()
}

/// 同源同队列仅剩 1 位：出生弹体 + 效果发射共需 2 位，必须在预检阶段干净拒绝。
/// 不生成实体、不扣钱、不占用发射位，且不得触发提交阶段 `.expect` 断言。
#[test]
fn same_queue_one_free_rejects_before_spawn_charge_or_occupy() {
    let ini = birth_emit_ini(1, true);
    let (mut sim, caster, victim, birth_t, effect_t, ability) = setup_birth_emit(&ini);
    let money_id = compile_ini("b1-birth-emit.ini", &ini)
        .unwrap()
        .symbols
        .counter("Money")
        .unwrap();

    request_and_select_entity(&mut sim, caster, ability, victim);
    let mut launches = Vec::new();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        launches.extend(drain_launches(&sim));
    }

    assert_eq!(count_template(&sim, birth_t), 0, "拒绝时不得生成出生弹体");
    assert_eq!(count_template(&sim, effect_t), 0, "拒绝时不得生成效果弹体");
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), money_id),
        Some(100),
        "拒绝时不得收费"
    );
    assert_eq!(
        sim.launch_exhausted(caster, birth_t),
        Some(false),
        "拒绝时不得占用发射位（队列仍有 1 个空位）"
    );
    assert!(launches.is_empty(), "拒绝时不得产生发射表现事件");
}

/// 同源同队列剩 2 位：恰好两枚弹体（出生 + 效果），来源均为施法者，
/// 效果发射携带施法者火力倍率（WeaponDamage=2 -> 40 点范围伤害）。
#[test]
fn same_queue_two_free_launches_both_with_source_and_firepower() {
    let ini = birth_emit_ini(2, true);
    let (mut sim, caster, victim, birth_t, effect_t, ability) = setup_birth_emit(&ini);
    let money_id = compile_ini("b1-birth-emit.ini", &ini)
        .unwrap()
        .symbols
        .counter("Money")
        .unwrap();

    request_and_select_entity(&mut sim, caster, ability, victim);
    let mut launches = Vec::new();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        launches.extend(drain_launches(&sim));
    }

    // 效果弹体命中后自毁，故以发射表现事件计数；出生弹体无命中销毁，仍在飞行。
    assert_eq!(count_template(&sim, birth_t), 1, "恰好一枚出生弹体");
    assert_eq!(launches.len(), 2, "恰好两次发射表现");
    for (_, _, source) in &launches {
        assert_eq!(*source, caster, "两枚弹体来源均为施法者");
    }
    let templates: Vec<TemplateId> = launches.iter().map(|(_, t, _)| *t).collect();
    assert!(templates.contains(&birth_t), "发射列表包含出生弹体");
    assert!(templates.contains(&effect_t), "发射列表包含效果弹体");
    // 效果弹体火力快照 = 2.0：中心基础 20 × 2 = 40。
    assert_eq!(
        sim.health(victim),
        Some((960, 1000)),
        "效果发射应携带 2x 火力倍率"
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), money_id),
        Some(90),
        "受理成功应扣除一次费用"
    );
}

/// 各用不同队列（RackA/RackB 各 1 位）：出生与效果互不挤占，均成功。
#[test]
fn different_queues_launch_independently() {
    let ini = birth_emit_ini(1, false);
    let (mut sim, caster, victim, birth_t, effect_t, ability) = setup_birth_emit(&ini);

    request_and_select_entity(&mut sim, caster, ability, victim);
    let mut launches = Vec::new();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        launches.extend(drain_launches(&sim));
    }

    assert_eq!(count_template(&sim, birth_t), 1, "出生弹体在独立队列成功");
    assert_eq!(launches.len(), 2, "两条独立队列各发射一次");
    let templates: Vec<TemplateId> = launches.iter().map(|(_, t, _)| *t).collect();
    assert!(templates.contains(&birth_t));
    assert!(templates.contains(&effect_t));
    for (_, _, source) in &launches {
        assert_eq!(*source, caster);
    }
}

/// 普通地面出口出生：OnSpawn 与生产通知（OnProducedFromFactory）各自恰好一次。
/// 生产通知仅在 uses_exits()（QueueManager + ExitOffsets）时发射，主体为子实体。
#[test]
fn ground_birth_emits_spawn_and_production_notice_once() {
    let ini = r#"
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=100
[Counter:SpawnCount]
Scope=House
Min=0
Max=10
Initial=0
[Counter:MadeCount]
Scope=House
Min=0
Max=10
Initial=0
[QueueManager:Q]
Scope=Entity
Capacity=2
ExitOffsets=Offset(1,0),Offset(2,0),Offset(3,0)
[Entity:Caster]
Abilities=Train
[Entity:Child]
Events=Spawned,Made
[Ability:Train]
TriggerMode=Active
QueueManager=Q
ChargeTime=1
ProduceEntity=Child
CostMode=PayOnCast
Cost=Money(10)
[Event:Spawned]
Event=OnSpawn
Effect=Eff_AddCounter(OwnerHouse,SpawnCount,1)
[Event:Made]
Event=OnProducedFromFactory
Effect=Eff_AddCounter(OwnerHouse,MadeCount,1)
"#;
    let compiled = compile_ini("b1-ground-birth.ini", ini).unwrap();
    let caster_t = compiled.symbols.template("Caster").unwrap();
    let child_t = compiled.symbols.template("Child").unwrap();
    let ability = compiled.symbols.ability("Train").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let spawn_count = compiled.symbols.counter("SpawnCount").unwrap();
    let made_count = compiled.symbols.counter("MadeCount").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map_16x16(),
    )
    .unwrap();
    sim.step(&[spawn(caster_t, 0, 1, 1)]).unwrap();
    let caster = sim.entities().next().unwrap();

    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    for _ in 0..20 {
        if count_template(&sim, child_t) == 1 {
            break;
        }
        sim.step(&[]).unwrap();
    }

    assert_eq!(count_template(&sim, child_t), 1, "恰好出生一个地面单位");
    let house = ScopeTarget::House(HouseId(0));
    assert_eq!(sim.counter(house, spawn_count), Some(1), "OnSpawn 恰好一次");
    assert_eq!(sim.counter(house, made_count), Some(1), "生产通知恰好一次");
    assert_eq!(sim.counter(house, money), Some(90), "出生受理扣一次费");
}
