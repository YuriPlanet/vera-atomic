// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn trace_is_lazy_bounded_and_outside_the_hash() {
    let rules = engine_schema::compile_ini("trace.ini", "").unwrap().rules;
    let mut sim = Sim::new(rules, 1);
    sim.step(&[]).unwrap();
    assert!(sim.rule_trace.is_none());
    let initial_hash = sim.state_hash();
    sim.set_rule_trace_enabled(true);
    assert_eq!(sim.rule_trace.as_ref().unwrap().records.capacity(), 0);
    sim.begin_rule_trace();
    for cast in 0..MAX_RULE_TRACE_PER_FRAME + 3 {
        sim.trace_event(RuleTraceEvent::Cancel {
            house: HouseId(0),
            caster: crate::AbilityCaster::Entity(EntityId::from_wire(1_u64 << 32).unwrap()),
            cast: CastId(cast as u64),
        });
    }
    sim.publish_rule_trace();
    assert_eq!(sim.rule_trace().len(), MAX_RULE_TRACE_PER_FRAME);
    assert_eq!(sim.rule_trace_dropped(), 3);
    assert!(matches!(
        sim.rule_trace()[0].event,
        RuleTraceEvent::Cancel {
            cast: CastId(3),
            ..
        }
    ));
    assert_eq!(sim.state_hash(), initial_hash);
    sim.step(&[]).unwrap();
    assert!(sim.rule_trace().is_empty());
    assert_eq!(sim.rule_trace_dropped(), 0);
    let initial_hash = sim.state_hash();
    sim.set_rule_trace_enabled(false);
    assert!(sim.rule_trace.is_none());
    assert_eq!(sim.state_hash(), initial_hash);
}

#[test]
fn event_false_condition_and_ordered_rewrites_share_the_traced_bucket() {
    let rules = engine_schema::compile_ini(
        "trace-damage.ini",
        r"
[Tag:Gate]
[Entity:Unit]
Vitality.MaxHP=100
Events=Hit,Outer,Skipped,Inner
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,40)
[Event:Outer]
Event=OnPreArmorDamage
Order=-4
Effect=Eff_SetDamage(20)
[Event:Skipped]
Event=OnPreArmorDamage
Order=0
Condition=Cond_HasTag(Self,Gate)
Effect=Eff_SetDamage(0)
[Event:Inner]
Event=OnPreArmorDamage
Order=5
Effect=Eff_SetDamage(15)
",
    )
    .unwrap();
    let unit = rules.symbols.template("Unit").unwrap();
    let mut sim = Sim::new(rules.rules, 1);
    sim.set_rule_trace_enabled(true);
    sim.step(&[Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.health(entity), Some((85, 100)));
    let bucket = sim
        .rule_trace()
        .iter()
        .find(|record| {
            matches!(
                record.event,
                RuleTraceEvent::Bucket {
                    trigger: Some(EventKind::PreArmorDamage),
                    ..
                }
            )
        })
        .unwrap()
        .context;
    assert!(bucket.bucket.is_some());
    assert_eq!(bucket.subject, Some(ScopeTarget::Entity(entity)));
    let writes: Vec<_> = sim
        .rule_trace()
        .iter()
        .filter_map(|record| match record.event {
            RuleTraceEvent::DamageStage {
                order,
                before,
                after,
                absorbed,
            } => {
                assert_eq!(record.context.bucket, bucket.bucket);
                Some((order, before, after, absorbed))
            }
            _ => None,
        })
        .collect();
    assert_eq!(writes, [(-4, 40, 20, 20), (0, 20, 20, 0), (5, 20, 15, 5)]);
    assert!(
        sim.rule_trace()
            .iter()
            .any(|record| record.context.bucket == bucket.bucket
                && matches!(
                    record.event,
                    RuleTraceEvent::Rule {
                        order: Some(0),
                        outcome: TraceRuleOutcome::False(Condition::HasTag { .. }),
                        ..
                    }
                ))
    );
}
