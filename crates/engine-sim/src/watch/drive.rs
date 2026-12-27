// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A continuous predicate is sampled once at the settled frame boundary.
//! A due action gets an additional guard check after commands. Instant facts
//! follow successful world commits, before the next continuous sample.
use super::*;
use facts::Fact;
use receipts::Notice;

impl Progress {
    fn disable(&mut self, spec: WatchDef, frame: u64) {
        if spec.disable == WatchDisable::Pause {
            if let Some(due) = self.due.take() {
                self.remaining = Some(due.saturating_sub(frame));
            }
        } else {
            self.due = None;
            self.remaining = None;
            self.matched = false;
            self.last = None;
            self.attempts = 0;
        }
    }

    fn update(&mut self, spec: WatchDef, fact: Fact, frame: u64, initial: bool) {
        if !fact.enabled {
            self.disable(spec, frame);
            return;
        }
        let changed = self.matched != fact.matched;
        self.matched = fact.matched;
        if self.matched {
            self.last = fact.place;
        }
        if changed {
            self.attempts = 0;
            self.remaining = None;
            self.due = None;
            if !self.waiting
                && (spec.edge == WatchEdge::Rise) == self.matched
                && !(initial && spec.initial == WatchInitial::Baseline)
            {
                self.due = Some(frame.saturating_add(u64::from(spec.hold)));
            }
        } else if let Some(left) = self.remaining.take() {
            self.due = Some(frame.saturating_add(left.max(1)));
        }
    }
}

impl WatchState {
    fn allocate(&mut self, sim: &mut Sim, key: Key, owner: Option<HouseId>) -> Option<WatchHandle> {
        if let Some(h) = self.ledger.find(key) {
            let p = self.ledger.get(h).unwrap();
            if owner == p.owner {
                return Some(h);
            }
            if p.waiting {
                return None;
            }
            self.ledger.release(h);
        }
        let h = self.ledger.insert(Progress::new(key, owner));
        if h.is_none() {
            if self.stats.dropped == 0 {
                sim.diagnostics.push(Diagnostic {
                    frame: sim.frame,
                    rule: self.index.rules[key.rule].id,
                    kind: DiagnosticKind::WatchCapacity,
                });
            }
            self.stats.dropped += 1;
        }
        h
    }

    fn sample(&mut self, sim: &mut Sim) {
        if let Some(fog) = sim.fog.as_mut() {
            if let Some(dirty) = &mut fog.watch_dirty {
                for page in std::mem::take(dirty).iter() {
                    self.inputs.cells.set(page, true)
                }
            }
            self.inputs.all_sight |= std::mem::take(&mut fog.watch_all);
        }
        let retired = std::mem::take(&mut self.inputs.retired);
        for e in retired {
            let keys = self.ledger.for_slot(e.slot).to_vec();
            for (key, h) in keys {
                if key.entity() != Some(e) {
                    continue;
                }
                let spec = self.index.rules[key.rule].spec;
                let mut p = self.ledger.get(h).unwrap();
                p.retired = true;
                if !spec.observed() || spec.edge != WatchEdge::Fall {
                    p.due = None;
                    p.remaining = None;
                }
                self.ledger.write(h, p);
                if spec.observed() && spec.edge == WatchEdge::Fall && p.matched {
                    self.inputs.mark(self.index.rules[key.rule], key);
                } else {
                    self.ledger.prune(h, spec, sim.frame);
                }
            }
        }
        let first = !self.inputs.initial;
        let mut keys = self.candidates(sim);
        for key in keys.drain(..) {
            let rule = self.index.rules[key.rule];
            if rule.spec.instantaneous() {
                continue;
            }
            let Ok(fact) = self.test(sim, key, None) else {
                self.inputs.overflow.get_or_insert(rule.id);
                break;
            };
            if !fact.matched && self.ledger.find(key).is_none() {
                continue;
            }
            let Some(h) = self.allocate(sim, key, fact.owner) else {
                continue;
            };
            let mut p = self.ledger.get(h).unwrap();
            p.update(rule.spec, fact, sim.frame, first);
            self.ledger.write(h, p);
            self.ledger.prune(h, rule.spec, sim.frame);
        }
        self.inputs.keys = keys;
        if let Some(rule) = self.inputs.overflow.take() {
            self.ledger.invalidate_pending();
            sim.diagnostics.push(Diagnostic {
                frame: sim.frame,
                rule,
                kind: DiagnosticKind::WatchWorkLimit,
            });
            self.stats.dropped += 1;
        }
        self.stats.work = MAX_WORK - self.work;
        self.stats.live_keys = self.ledger.len;
        self.stats.deadlines = self.ledger.deadline_count();
        self.work = MAX_WORK;
    }

    fn next_due(&mut self, sim: &Sim) -> Option<WatchHandle> {
        while let Some(h) = self.ledger.due(sim.frame) {
            let mut p = self.ledger.get(h).unwrap();
            let rule = self.index.rules[p.key.rule];
            let spec = rule.spec;
            match self.test(sim, p.key, None) {
                Ok(f) if !f.enabled => {
                    p.due = Some(sim.frame);
                    p.disable(spec, sim.frame);
                    self.ledger.write(h, p);
                }
                Ok(f)
                    if f.owner == p.owner
                        && f.matched == (spec.edge == WatchEdge::Rise)
                        && !p.waiting
                        && self.ledger.available(p, spec, sim.frame) =>
                {
                    if f.matched {
                        p.last = f.place;
                        self.ledger.write(h, p);
                    }
                    self.ledger.reserve(h, spec);
                    return Some(h);
                }
                Ok(_) => (),
                Err(()) => {
                    self.inputs.overflow.get_or_insert(rule.id);
                }
            }
            self.ledger.prune(h, spec, sim.frame);
        }
        None
    }

    fn instant(&mut self, sim: &mut Sim, c: Crossing) -> Option<WatchHandle> {
        let rule = self.index.rules[c.key.rule];
        let owner = if rule.spec.edge == WatchEdge::Death {
            c.key.house()
        } else {
            let Ok(f) = self.test(sim, c.key, Some(c.place)) else {
                self.inputs.overflow.get_or_insert(rule.id);
                return None;
            };
            if !f.matched {
                return None;
            }
            f.owner
        };
        let h = self.allocate(sim, c.key, owner)?;
        let mut p = self.ledger.get(h).unwrap();
        if p.waiting || !self.ledger.available(p, rule.spec, sim.frame) {
            self.ledger.prune(h, rule.spec, sim.frame);
            return None;
        }
        p.last = Some(c.place);
        self.ledger.write(h, p);
        self.ledger.reserve(h, rule.spec);
        Some(h)
    }
}

impl Sim {
    pub(crate) fn advance_watches<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        let Some(w) = &mut self.watches else { return };
        w.stats = WatchStats::default();
        loop {
            let mut w = self.watches.take().unwrap();
            let next = w.next_due(self);
            self.watches = Some(w);
            let Some(h) = next else { break };
            self.dispatch_watch::<TRACE>(h, derived, fused);
        }
    }

    fn dispatch_watch<const TRACE: bool>(
        &mut self,
        h: WatchHandle,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        let w = self.watches.as_mut().unwrap();
        let p = w.ledger.get(h).unwrap();
        let rule = w.index.rules[p.key.rule];
        let spec = rule.spec;
        let tracking = spec.until != WatchUntil::Dispatch;
        let before = w.receipts.len();
        let prev = self.diagnostics.len();
        if !*fused && w.stats.actions < crate::MAX_FRAME_DERIVED_EVENTS {
            w.stats.actions += 1;
            let event = p.key.root(
                p.owner,
                p.last,
                Bucket::Watch(rule.id, tracking.then_some(h)),
            );
            self.drain_immediate::<TRACE>(event, derived, fused);
        } else {
            w.inputs.overflow.get_or_insert(rule.id);
            w.ledger.settle(h, spec, self.frame, false);
            return;
        }
        let w = self.watches.as_mut().unwrap();
        let success = !*fused && prev == self.diagnostics.len();
        if !tracking {
            w.ledger.settle(h, spec, self.frame, success);
            return;
        }
        if w.receipts.accepted_since(before, h) {
            return;
        }
        if success && p.attempts < spec.retries {
            let mut next = p;
            next.attempts += 1;
            next.due = Some(self.frame.saturating_add(u64::from(spec.retry_delay)));
            w.ledger.write(h, next);
        }
        let Some(house) = p.owner else {
            w.ledger.settle(h, spec, self.frame, false);
            return;
        };
        self.consume_notice::<TRACE>(
            Notice {
                watch: h,
                origin: rule.id,
                house,
                stage: if success {
                    ReceiptStage::Rejected
                } else {
                    ReceiptStage::Failed
                },
                source: None,
                child: None,
            },
            None,
            derived,
            fused,
        );
    }

    fn consume_notice<const TRACE: bool>(
        &mut self,
        n: Notice,
        operation: Option<crate::operation_store::OperationHandle>,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        let w = self.watches.as_mut().unwrap();
        let Some(p) = w.ledger.get(n.watch) else {
            return;
        };
        let rule = w.index.rules[p.key.rule];
        if rule.id != n.origin || !p.waiting || p.owner != Some(n.house) {
            return;
        }
        let done = match n.stage {
            ReceiptStage::Accepted => None,
            ReceiptStage::Committed if rule.spec.until != WatchUntil::Committed => None,
            ReceiptStage::Committed | ReceiptStage::Released => Some(true),
            ReceiptStage::Rejected | ReceiptStage::Failed | ReceiptStage::Cancelled => Some(false),
        };
        if let Some(success) = done {
            w.ledger.settle(n.watch, rule.spec, self.frame, success);
        }
        if *fused || w.stats.receipts >= crate::MAX_FRAME_DERIVED_EVENTS {
            w.inputs.overflow.get_or_insert(n.origin);
            return;
        }
        w.stats.receipts += 1;
        if TRACE {
            self.trace_event(crate::RuleTraceEvent::WatchReceipt {
                rule: n.origin,
                house: n.house,
                stage: n.stage,
                operation: operation.map(|op| u64::from(op.generation) << 32 | u64::from(op.slot)),
            });
        }
        let authorized = |&e: &SlotHandle| self.owner_slot(e) == Some(n.house);
        let event = Event {
            bucket: Some(Bucket::Receipt(n.origin, n.stage)),
            subject: SlotTarget::House(n.house),
            caster_house: Some(n.house),
            source: n.source.filter(authorized),
            target: n.child.filter(authorized),
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        };
        self.drain_immediate::<TRACE>(event, derived, fused);
    }

    pub(crate) fn finish_watches<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        if self.watches.is_none() {
            return;
        }
        loop {
            let w = self.watches.as_mut().unwrap();
            let notices = w.receipts.take();
            let crossed = std::mem::take(&mut w.inputs.crossed);
            if notices.is_empty() && crossed.is_empty() {
                break;
            }
            for b in notices {
                self.consume_notice::<TRACE>(b.notice, Some(b.operation), derived, fused)
            }
            for c in crossed {
                let mut w = self.watches.take().unwrap();
                let next = w.instant(self, c);
                self.watches = Some(w);
                if let Some(h) = next {
                    self.dispatch_watch::<TRACE>(h, derived, fused)
                }
            }
        }
        let mut w = self.watches.take().unwrap();
        w.sample(self);
        self.watches = Some(w);
    }
}
