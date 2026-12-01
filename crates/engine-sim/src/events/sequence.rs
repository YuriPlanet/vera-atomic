// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Frame-local continuations. Each group advances its lanes against one pre-state.
use super::*;

struct Cursor {
    id: EffectId,
    next: usize,
}
pub(super) struct Lane {
    stack: Vec<Cursor>,
    pub(super) rule: EventId,
}
impl Lane {
    pub(super) fn new(id: EffectId, rule: EventId) -> Self {
        Self {
            stack: vec![Cursor { id, next: 0 }],
            rule,
        }
    }
    fn next(&mut self, rules: &Rules, budget: &mut usize) -> BucketResult<Option<Effect>> {
        loop {
            let Some(cursor) = self.stack.last_mut() else {
                return Ok(None);
            };
            let sequence = &rules.effects[cursor.id.0 as usize].sequence;
            let Some(&child) = sequence.get(cursor.next) else {
                self.stack.pop();
                continue;
            };
            cursor.next += 1;
            match effects::resolve_event(rules, Effect::Ref(child), budget)
                .map_err(|()| (self.rule, DiagnosticKind::EffectWorkLimit))?
            {
                effects::ResolvedEffect::Leaf(effect) => return Ok(Some(effect)),
                effects::ResolvedEffect::Sequence(id) => {
                    if self.stack.len() >= effects::MAX_REFERENCE_NODES {
                        return Err((self.rule, DiagnosticKind::EffectWorkLimit));
                    }
                    self.stack.push(Cursor { id, next: 0 });
                }
            }
        }
    }
    fn remaining(&mut self, rules: &Rules) -> bool {
        while let Some(cursor) = self.stack.last() {
            if cursor.next < rules.effects[cursor.id.0 as usize].sequence.len() {
                return true;
            }
            self.stack.pop();
        }
        false
    }
}

pub(super) struct Group {
    context: EventContext,
    lanes: Vec<Lane>,
    token: usize,
}
impl Group {
    pub(super) fn new(mut context: EventContext, lanes: Vec<Lane>, token: usize) -> Self {
        context.event.depth += 1;
        Self {
            context,
            lanes,
            token,
        }
    }
}
#[derive(Default)]
pub(crate) struct Sequences {
    discovered: Vec<Group>,
    ready: Vec<Group>,
}
impl Sequences {
    pub(super) fn push(&mut self, group: Group) {
        self.discovered.push(group);
    }
    pub(super) fn is_empty(&self) -> bool {
        self.discovered.is_empty() && self.ready.is_empty()
    }
}

impl Sim {
    /// Resolve all accepted damage and complete newly spawned sequences iteratively.
    pub(crate) fn settle_effects(&mut self, frame_derived: &mut usize, fused: &mut bool) {
        self.resolve_damage(frame_derived, fused);
        self.sequences
            .ready
            .extend(self.sequences.discovered.drain(..).rev());
        while let Some(mut group) = self.sequences.ready.pop() {
            let mut chain = ChainProgress {
                token: Some(group.token),
                status: self.damage.chains[group.token],
            };
            if !*fused && !chain.status.stopped {
                let mut writes = std::mem::take(&mut self.event_writes);
                let mut queue = std::mem::take(&mut self.chain);
                let mut work = self.write_budget();
                let result = (|| {
                    for lane in &mut group.lanes {
                        if let Some(effect) = lane.next(&self.rules, &mut work.effects)? {
                            self.collect_leaf(
                                group.context.event,
                                lane.rule,
                                effect,
                                &mut writes,
                                &mut work,
                            )?;
                        }
                    }
                    group.lanes.retain_mut(|lane| lane.remaining(&self.rules));
                    let mut budget = DerivedBudget::new(
                        group.context.event.depth,
                        chain.status.derived,
                        *frame_derived,
                    );
                    if let Some(lane) = group.lanes.first() {
                        budget.reserve(lane.rule)?;
                    }
                    let remaining = self.prepare_writes(&mut writes, &mut budget)?;
                    chain.status.derived += budget.reserved;
                    *frame_derived += budget.reserved;
                    self.damage.remaining = remaining;
                    self.commit_writes(&writes, group.context, &mut queue, &mut chain);
                    Ok(())
                })();
                self.save_write_budget(work);
                writes.clear();
                self.event_writes = writes;
                if let Err(error) = result {
                    self.fail_bucket(error, &mut chain, fused);
                }
                self.drain_queue(&mut queue, &[], frame_derived, fused, &mut chain);
                queue.clear();
                self.chain = queue;
                self.resolve_damage(frame_derived, fused);
                if !group.lanes.is_empty() && !*fused && !self.damage.chains[group.token].stopped {
                    group.context.event.depth += 1;
                    self.sequences.ready.push(group);
                }
            }
            self.sequences
                .ready
                .extend(self.sequences.discovered.drain(..).rev());
        }
        self.damage.chains.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_schema::{RuleKind, compile_ini};

    #[test]
    fn captured_roles_do_not_follow_reused_slots() {
        let ini = "[Tag:Marked]\n[Counter:G]\nScope=Global\nMin=0\nMax=9\nInitial=0\n\
[Entity:Unit]\n[Effect:SelfSeq]\nSequence=SelfLeaf\n[Effect:SelfLeaf]\nOp=Eff_SetTag(Self,Marked,true)\n\
[Effect:SourceSeq]\nSequence=SourceLeaf\n[Effect:SourceLeaf]\nOp=Eff_SetTag(Source,Marked,true)\n\
[Effect:TargetSeq]\nSequence=TargetLeaf\n[Effect:TargetLeaf]\nOp=Eff_SetTag(Target,Marked,true)\n\
[Effect:GlobalSeq]\nSequence=GlobalLeaf\n[Effect:GlobalLeaf]\nOp=Eff_AddCounter(Global,G,1)\n";
        let compiled = compile_ini("capture.ini", ini).unwrap();
        let template = compiled.symbols.template("Unit").unwrap();
        let tag = compiled.symbols.tag("Marked").unwrap();
        let counter = compiled.symbols.counter("G").unwrap();
        let lanes = ["SelfSeq", "SourceSeq", "TargetSeq", "GlobalSeq"]
            .into_iter()
            .map(|name| {
                let id = compiled
                    .symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::Effect && s.name == name)
                    .unwrap()
                    .id;
                Lane::new(EffectId(id), EventId(0))
            })
            .collect();
        let mut sim = Sim::new(compiled.rules, 1);
        let spawn = || Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_int(0),
                y: SimFixed::from_int(0),
            },
        };
        sim.step(&[spawn(), spawn(), spawn()]).unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let handles: Vec<_> = ids
            .iter()
            .map(|&id| sim.registry.get(id).unwrap())
            .collect();
        let event = Event {
            bucket: Some(Bucket::Spawn),
            subject: SlotTarget::Entity(handles[0]),
            source: Some(handles[1]),
            target: Some(handles[2]),
            depth: 0,
        };
        sim.step(&[
            Command::Despawn { entity: ids[0] },
            Command::Despawn { entity: ids[1] },
            spawn(),
            spawn(),
        ])
        .unwrap();
        let replacement: Vec<_> = sim.entities().filter(|id| !ids.contains(id)).collect();
        assert_eq!(replacement.len(), 2);
        let mut chain = ChainProgress::default();
        let token = chain.token(&mut sim.damage);
        sim.sequences.push(Group::new(
            EventContext {
                event,
                firepower: None,
            },
            lanes,
            token,
        ));
        sim.settle_effects(&mut 0, &mut false);
        for id in replacement {
            assert!(!sim.has_tag(ScopeTarget::Entity(id), tag));
        }
        assert!(sim.has_tag(ScopeTarget::Entity(ids[2]), tag));
        assert_eq!(sim.counter(ScopeTarget::Global, counter), Some(1));
    }
}
