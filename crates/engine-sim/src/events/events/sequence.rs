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
    pub(super) rule: EffectOrigin,
    event: Event,
    pub(super) initial_debit: Option<PendingWrite>,
    pub(super) captured: Option<std::sync::Arc<[(SlotHandle, i32, i32)]>>,
}
impl Lane {
    pub(super) fn new(id: EffectId, rule: EffectOrigin, event: Event) -> Self {
        Self {
            stack: vec![Cursor { id, next: 0 }],
            rule,
            event,
            initial_debit: None,
            captured: None,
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
                effects::ResolvedEffect::Set(id) => return Ok(Some(Effect::Ref(id))),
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
    pending_cast_debit: Option<PendingWrite>,
    previous_sibling: Option<usize>,
    last_child: Option<usize>,
}
impl Group {
    pub(super) fn new(mut context: EventContext, mut lanes: Vec<Lane>, token: usize) -> Self {
        context.event.depth += 1;
        context.event.sequence_parent = None;
        let pending_cast_debit = lanes.first_mut().and_then(|lane| lane.initial_debit.take());
        Self {
            context,
            lanes,
            token,
            pending_cast_debit,
            previous_sibling: None,
            last_child: None,
        }
    }
}
#[derive(Default)]
pub(crate) struct Sequences {
    discovered: Vec<Option<Group>>,
    last_root: Option<usize>,
    ready: Vec<Group>,
    traversal: Vec<usize>,
    siblings: Vec<usize>,
}
impl Sequences {
    pub(super) fn push(&mut self, mut group: Group, parent: Option<usize>) -> usize {
        let index = self.discovered.len();
        let last = match parent {
            Some(parent) => {
                &mut self.discovered[parent]
                    .as_mut()
                    .expect("live wave parent")
                    .last_child
            }
            None => &mut self.last_root,
        };
        group.previous_sibling = *last;
        *last = Some(index);
        self.discovered.push(Some(group));
        index
    }

    fn add_siblings(&mut self, mut last: Option<usize>) {
        while let Some(index) = last {
            self.siblings.push(index);
            last = self.discovered[index]
                .as_ref()
                .expect("live wave group")
                .previous_sibling;
        }
        self.traversal.extend(self.siblings.drain(..).rev());
    }

    fn enqueue_discovered(&mut self) {
        // Build the reverse of stable postorder into the LIFO ready stack.
        // Sibling subtrees retain discovery FIFO; descendants precede parents.
        let last_root = self.last_root.take();
        self.add_siblings(last_root);
        while let Some(index) = self.traversal.pop() {
            let group = self.discovered[index].take().expect("live wave group");
            self.add_siblings(group.last_child);
            self.ready.push(group);
        }
        self.discovered.clear();
    }

    pub(super) fn is_empty(&self) -> bool {
        self.discovered.is_empty() && self.ready.is_empty()
    }
}

impl Sim {
    /// Resolve all accepted damage and complete newly spawned sequences iteratively.
    pub(crate) fn settle_effects<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        self.settle_root_effects::<TRACE>(frame_derived, fused, None);
        self.damage.chains.clear();
    }

    /// Settle the active root without invalidating chain IDs in deferred hits.
    pub(super) fn settle_root_effects<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
        action_token: Option<usize>,
    ) -> bool {
        self.resolve_damage::<TRACE>(frame_derived, fused);
        self.sequences.enqueue_discovered();
        let mut action_committed = false;
        while let Some(mut group) = self.sequences.ready.pop() {
            let mut chain = ChainProgress {
                token: Some(group.token),
                status: self.damage.chains[group.token],
            };
            if !*fused && !chain.status.stopped {
                let trace = if TRACE {
                    self.trace_open_bucket(
                        Event {
                            bucket: None,
                            ..group.context.event
                        },
                        true,
                    )
                } else {
                    RuleTraceContext::default()
                };
                let ability_action = action_token == Some(group.token)
                    && group
                        .lanes
                        .iter()
                        .any(|lane| matches!(lane.rule, EffectOrigin::Ability(..)));
                let weapon_operation = group
                    .lanes
                    .iter()
                    .find_map(|lane| self.weapon_cast_operation(lane.event, lane.rule));
                // Direct weapon dispatch carries a captured firepower value;
                // production ejection can also use Ability origins but is not a weapon.
                let direct_weapon = ability_action && group.context.firepower.is_some();
                let ground_action = (direct_weapon || weapon_operation.is_some())
                    && group.context.event.target.is_none()
                    && group.context.event.target_cell.is_some();
                let mut writes = std::mem::take(&mut self.event_writes);
                let mut queue = std::mem::take(&mut self.chain);
                let mut work = self.write_budget();
                let mut budget = DerivedBudget::new(
                    group.context.event.depth,
                    chain.status.derived,
                    *frame_derived,
                );
                budget.topology_remaining = self.topology_work_remaining;
                let result = (|| {
                    for lane in &mut group.lanes {
                        if let Some(effect) = lane.next(&self.rules, &mut work.effects)? {
                            let event = Event {
                                depth: group.context.event.depth,
                                sequence_parent: group.context.event.sequence_parent,
                                ..lane.event
                            };
                            writes.leaves.push((lane.rule, effect, event));
                        }
                    }
                    let captured = group.lanes.iter().find_map(|lane| lane.captured.as_deref());
                    self.collect_leaves_with_group(
                        group.context.event,
                        &mut writes,
                        &mut work,
                        captured,
                    )?;
                    let ground_impact = ground_action && work.ground_impact;
                    group.lanes.retain_mut(|lane| lane.remaining(&self.rules));
                    if let Some(lane) = group.lanes.first() {
                        budget.reserve(lane.rule)?;
                    }
                    let accepted = if let Some(operation) = weapon_operation {
                        let can_pay = self.weapon_cast_can_pay(operation);
                        let debit = group.pending_cast_debit;
                        let has_gameplay = ground_impact
                            || writes.preview_gameplay_writes(
                                self,
                                &mut budget,
                                if can_pay { debit } else { None },
                                true,
                            )?;
                        if has_gameplay {
                            if debit.is_some()
                                && !can_pay
                                && self.wait_weapon_cast_payment(operation)
                            {
                                writes.pending.clear();
                                group.lanes.clear();
                                return Ok(false);
                            }
                            if let Some(debit) = debit {
                                writes.pending.push(debit);
                                group.pending_cast_debit = None;
                            }
                        } else {
                            writes.pending.clear();
                        }
                        has_gameplay
                    } else if let Some(debit) = group.pending_cast_debit {
                        let has_gameplay = ground_impact
                            || writes.preview_gameplay_writes(
                                self,
                                &mut budget,
                                Some(debit),
                                false,
                            )?;
                        if has_gameplay {
                            writes.pending.push(debit);
                            group.pending_cast_debit = None;
                        } else {
                            // The stage may be effective only when the fee is
                            // omitted (for example, an unaffordable enqueue).
                            writes.pending.clear();
                        }
                        has_gameplay
                    } else {
                        true
                    };
                    let prepared = self.prepare_writes(
                        &mut writes.pending,
                        &mut budget,
                        group.context.firepower,
                    )?;
                    chain.status.derived += budget.reserved;
                    *frame_derived += budget.reserved;
                    self.damage.remaining = prepared.remaining;
                    let mut authorized = self.authorize_prepared_writes(prepared);
                    self.commit_writes::<TRACE>(
                        &writes.pending,
                        &mut authorized,
                        group.context,
                        &mut queue,
                        &mut chain,
                    );
                    if accepted && let Some(operation) = weapon_operation {
                        self.commit_weapon_cast_effect(operation);
                    }
                    Ok(accepted
                        && (!(ability_action || weapon_operation.is_some())
                            || ground_impact
                            || !writes.pending.is_empty()))
                })();
                self.topology_work_remaining = budget.topology_remaining;
                self.save_write_budget(work);
                writes.clear();
                self.event_writes = writes;
                match result {
                    Err(error) => self.fail_bucket::<TRACE>(error, &mut chain, fused),
                    Ok(accepted) => {
                        action_committed |= accepted && action_token == Some(group.token)
                    }
                }
                self.drain_queue::<TRACE>(&mut queue, &[], frame_derived, fused, &mut chain);
                queue.clear();
                self.chain = queue;
                self.resolve_damage::<TRACE>(frame_derived, fused);
                if TRACE {
                    self.trace_context(trace);
                }
                if !group.lanes.is_empty() && !*fused && !self.damage.chains[group.token].stopped {
                    group.context.event.depth += 1;
                    self.sequences.ready.push(group);
                }
            }
            self.sequences.enqueue_discovered();
        }
        action_committed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_schema::{RuleKind, compile_ini};

    #[test]
    fn discovered_forest_runs_descendants_before_parent_and_siblings_fifo() {
        let mut sequences = Sequences::default();
        let group = |token| {
            let event = Event {
                bucket: Some(Bucket::Spawn),
                subject: SlotTarget::Global,
                source: None,
                caster_house: None,
                target: None,
                target_cell: None,
                depth: 0,
                sequence_parent: None,
            };
            Group::new(
                EventContext {
                    event,
                    firepower: None,
                },
                Vec::new(),
                token,
            )
        };
        let first = sequences.push(group(0), None);
        let second = sequences.push(group(1), None);
        let first_child = sequences.push(group(2), Some(first));
        sequences.push(group(3), Some(second));
        sequences.push(group(4), Some(first_child));
        sequences.push(group(5), Some(first));
        sequences.enqueue_discovered();
        let order: Vec<_> =
            std::iter::from_fn(|| sequences.ready.pop().map(|group| group.token)).collect();
        assert_eq!(order, [4, 2, 5, 0, 3, 1]);
    }

    #[test]
    fn captured_roles_do_not_follow_reused_slots() {
        let ini = "[Tag:Marked]\n[Counter:G]\nScope=Global\nMin=0\nMax=9\nInitial=0\n\
[Entity:Unit]\n[Effect:SelfSeq]\nSequence=SelfLeaf\n[Effect:SelfLeaf]\nOp=Eff_SetTag(Self,Marked,true)\n\
[Effect:SourceSeq]\nSequence=SourceLeaf\n[Effect:SourceLeaf]\nOp=Eff_SetTag(Source,Marked,true)\n\
[Effect:TargetSeq]\nSequence=TargetLeaf\n[Effect:TargetLeaf]\nOp=Eff_SetTag(Target,Marked,true)\n\
[Effect:GlobalSeq]\nSequence=GlobalLeaf\n[Effect:GlobalLeaf]\nOp=Eff_AddCounter(Global,G,1)\n\
[Event:Origin]\nEvent=OnSpawn\nEffect=GlobalSeq\n";
        let compiled = compile_ini("capture.ini", ini).unwrap();
        let template = compiled.symbols.template("Unit").unwrap();
        let tag = compiled.symbols.tag("Marked").unwrap();
        let counter = compiled.symbols.counter("G").unwrap();
        let origin = EffectOrigin::Event(EventId(
            compiled
                .symbols
                .iter()
                .find(|s| s.kind == RuleKind::Event && s.name == "Origin")
                .unwrap()
                .id,
        ));
        let mut lanes: Vec<Lane> = ["SelfSeq", "SourceSeq", "TargetSeq", "GlobalSeq"]
            .into_iter()
            .map(|name| {
                let id = compiled
                    .symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::Effect && s.name == name)
                    .unwrap()
                    .id;
                Lane::new(
                    EffectId(id),
                    origin,
                    Event {
                        bucket: None,
                        subject: SlotTarget::Global,
                        source: None,
                        caster_house: None,
                        target: None,
                        target_cell: None,
                        depth: 0,
                        sequence_parent: None,
                    },
                )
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
            caster_house: None,
            target: Some(handles[2]),
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        };
        for lane in &mut lanes {
            lane.event = event;
        }
        sim.step(&[
            Command::Despawn { entity: ids[0] },
            Command::Despawn { entity: ids[1] },
            spawn(),
            spawn(),
        ])
        .unwrap();
        let replacement: Vec<_> = sim.entities().filter(|id| !ids.contains(id)).collect();
        assert_eq!(replacement.len(), 2);
        let replacement_handles: Vec<_> = replacement
            .iter()
            .map(|&id| sim.registry.get(id).unwrap())
            .collect();
        for old in &handles[..2] {
            let reused = replacement_handles
                .iter()
                .find(|handle| handle.slot == old.slot)
                .expect("old slot was reused");
            assert_ne!(reused.generation, old.generation);
        }
        let mut chain = ChainProgress::default();
        let token = chain.token(&mut sim.damage);
        sim.sequences.push(
            Group::new(
                EventContext {
                    event,
                    firepower: None,
                },
                lanes,
                token,
            ),
            None,
        );
        sim.settle_effects::<false>(&mut 0, &mut false);
        for id in replacement {
            assert!(!sim.has_tag(ScopeTarget::Entity(id), tag));
        }
        assert!(sim.has_tag(ScopeTarget::Entity(ids[2]), tag));
        assert_eq!(sim.counter(ScopeTarget::Global, counter), Some(1));
    }
}
