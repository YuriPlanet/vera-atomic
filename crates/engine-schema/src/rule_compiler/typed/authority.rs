// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Binding requirements shared by authored rules and decoded packages.
use super::*;

impl ConditionOp {
    pub fn actors_available(
        self,
        expressions: &[ValueExprDef],
        available: &impl Fn(ActorSelector) -> bool,
    ) -> bool {
        match self {
            Self::HasStatus(actor, _)
            | Self::LinkedSurface(actor, _)
            | Self::ContentTag(actor, ..)
            | Self::HasContents(actor)
            | Self::HasAttachments(actor)
            | Self::InPassRange(actor, _)
            | Self::OnLand(actor, _)
            | Self::OnLayer(actor, _)
            | Self::TransformFits(actor, ..)
            | Self::NavigationIdle(actor)
            | Self::WeaponEngaged(actor)
            | Self::EntityAlive(actor)
            | Self::HasTag { actor, .. }
            | Self::TriggeredTimesGte(actor, ..) => available(actor),
            Self::CanEnterContainer(a, b)
            | Self::Contains(a, b)
            | Self::SameAlliance(a, b)
            | Self::SameOwner(a, b) => available(a) && available(b),
            Self::CompareValue { left, right, .. } => {
                left.actors_available(expressions, available)
                    && right.actors_available(expressions, available)
            }
            _ => true,
        }
    }
}

impl ValueInput {
    fn actors_available(
        self,
        expressions: &[ValueExprDef],
        available: &impl Fn(ActorSelector) -> bool,
    ) -> bool {
        match self {
            ValueInput::Integer(_) => true,
            ValueInput::Counter(actor, _) => available(actor),
            ValueInput::Expr(id) => expressions.get(id.0 as usize).is_some_and(|expr| {
                expr.ops.iter().all(|op| match *op {
                    ValueOp::Side(actor)
                    | ValueOp::HeightAboveSupport(actor)
                    | ValueOp::FieldLevel(actor, _)
                    | ValueOp::SiteLevel(actor, _)
                    | ValueOp::Contributors(actor)
                    | ValueOp::ContentsCount(actor)
                    | ValueOp::Hp(actor)
                    | ValueOp::MaxHp(actor)
                    | ValueOp::Counter(actor, _) => available(actor),
                    ValueOp::Distance(a, b) => available(a) && available(b),
                    _ => true,
                })
            }),
        }
    }
}

impl AbilityDef {
    pub(crate) fn validate_subject(&self, t: &TypedTables) -> Result<(), &'static str> {
        if let Some(policy) = self.activation.dispatch {
            if self.activation.subject != AbilitySubject::Entity
                || !self
                    .activation
                    .triggers
                    .is_some_and(TriggerMode::allows_active)
            {
                return Err("Dispatch requires a player-activated Entity ability");
            }
            let mut inputs = self.cast_steps.iter().enumerate().filter(|(_, id)| {
                t.cast_steps
                    .get(id.0 as usize)
                    .is_some_and(|step| step.input.is_some())
            });
            let first = inputs.next();
            if first.is_some_and(|(stage, _)| stage != 0)
                || inputs.next().is_some()
                || first.is_some() && self.queue_manager.is_some()
            {
                return Err("Dispatch accepts one direct initial target or no target");
            }
            if policy == Dispatch::Nearest && first.is_none() {
                return Err("Dispatch=Nearest requires a target");
            }
        }
        if let Some(tag) = self.activation.grant_tag
            && (self.activation.subject != AbilitySubject::House || tag.0 as usize >= t.tag_count)
        {
            return Err("GrantTag requires Subject=House and a declared tag");
        }
        if self.activation.subject == AbilitySubject::Entity {
            return Ok(());
        }
        if self.activation.triggers != Some(TriggerMode::ACTIVE)
            || self.search_area.is_some()
            || self.queue_manager.is_some()
            || self.produce_entity.is_some()
            || !self.eject_effect.is_empty()
            || !self.data_links.is_empty()
        {
            return Err(
                "Subject=House requires an active ability without an entity weapon, producer or links",
            );
        }
        if self.costs().iter().any(|c| {
            t.counters
                .get(c.counter.0 as usize)
                .is_none_or(|d| d.scope != Scope::House)
        }) {
            return Err("Subject=House can only pay with House counters");
        }
        let mut requirements = Bindings::default();
        requirements.conditions.extend(
            self.start_conditions
                .iter()
                .chain(&self.select_conditions)
                .chain(self.abandon_when.iter())
                .copied(),
        );
        requirements.effects.extend_from_slice(&self.effects);
        requirements.filter(t, self.target_filter)?;
        for id in &self.cast_steps {
            let step = t.cast_steps.get(id.0 as usize).ok_or("invalid CastStep")?;
            if step.approach_adjacent() || step.auto_search_area.is_some() {
                return Err("Subject=House cannot approach or auto-search without an executor");
            }
            requirements.effects.extend_from_slice(&step.effects);
            requirements.filter(t, step.target_filter)?;
            if let Some(area) = step.capture.area() {
                requirements.area(t, area)?;
            }
        }
        requirements.check(t)
    }
}

#[derive(Default)]
struct Bindings {
    effects: Vec<EffectOp>,
    conditions: Vec<ConditionOp>,
}

fn bound(a: ActorSelector) -> bool {
    !matches!(
        a,
        ActorSelector::Self_
            | ActorSelector::Source
            | ActorSelector::FootprintCenter
            | ActorSelector::Child
    )
}
fn cell(s: CellSelector) -> bool {
    match s {
        CellSelector::Actor(a) => bound(a),
        CellSelector::TargetCell => true,
    }
}
impl Bindings {
    fn area(&mut self, t: &TypedTables, id: SearchAreaId) -> Result<(), &'static str> {
        let area = t
            .search_areas
            .get(id.0 as usize)
            .ok_or("invalid SearchArea")?;
        if matches!(area.shape, AreaShape::Cone { .. } | AreaShape::Line { .. }) {
            return Err("directional area requires an entity facing or an explicit direction");
        }
        self.filter(t, area.target_filter)
    }
    fn filter(&mut self, t: &TypedTables, id: Option<FilterId>) -> Result<(), &'static str> {
        if let Some(id) = id {
            self.conditions.extend_from_slice(
                &t.filters
                    .get(id.0 as usize)
                    .ok_or("invalid Filter")?
                    .conditions,
            );
        }
        Ok(())
    }

    fn check(mut self, t: &TypedTables) -> Result<(), &'static str> {
        use EffectOp::*;
        let value = |v: ValueInput| v.actors_available(&t.value_exprs, &bound);
        let mut seen = std::collections::BTreeSet::new();
        // Iterative traversal also handles invalid cyclic inputs before the graph check.
        while let Some(effect) = self.effects.pop() {
            let valid = match effect {
                Ref(id) => {
                    if !seen.insert(id) {
                        continue;
                    }
                    let def = t.effects.get(id.0 as usize).ok_or("invalid named effect")?;
                    self.effects.extend(def.op);
                    self.effects
                        .extend(def.sequence.iter().chain(&def.set).copied().map(Ref));
                    true
                }
                ChooseWeighted(id) => {
                    let table = t
                        .weighted_choices
                        .get(id.0 as usize)
                        .ok_or("invalid choice")?;
                    self.effects
                        .extend(table.choices.iter().map(|c| Ref(c.effect)));
                    true
                }
                VisitLinks(a, _, id)
                | VisitContents(a, id)
                | VisitAttachmentHost(a, id)
                | VisitAttachments(a, id)
                | VisitOwned(a, _, id) => {
                    self.effects.push(Ref(id));
                    bound(a)
                }
                Distribute(a, area, contact, _, id) => {
                    self.area(t, contact)?;
                    self.area(t, area)?;
                    self.effects.push(Ref(id));
                    bound(a)
                }
                SearchArea(a, area, id) => {
                    self.area(t, area)?;
                    self.effects.push(Ref(id));
                    bound(a)
                }
                SearchCells(c, _, id) => {
                    self.effects.push(Ref(id));
                    cell(c)
                }
                SetTag { actor: a, .. }
                | ExploreMap(a, _)
                | SetMapSight(a, _)
                | SetMapShroud(a, ..)
                | ResetCounter(a, _)
                | EnqueueAbility(a, _)
                | SetLinkedSurface(a, ..)
                | DestroyEntity(a)
                | MoveTo(a, _)
                | Relocate(a, ..)
                | SignalAfter(a, ..)
                | ResetTimer(a, ..)
                | SetTimerPaused(a, ..)
                | CancelTimer(a, _)
                | AddTimerDuration(a, ..)
                | ApplyStatus(a, _)
                | RemoveStatus(a, _)
                | ReleaseAirborne(a, ..)
                | ExitContainer(a, _)
                | DetachEntity(a)
                | DefeatHouse(a)
                | VictoryHouse(a)
                | TransformEntity(a, ..)
                | RecordOwner(a)
                | TransferToTaggedHouse(a, _)
                | RestoreOwner(a)
                | TransferTileCounter(_, a, ..) => bound(a),
                AddCounter {
                    actor: a, delta: v, ..
                }
                | SetCounter(a, _, v)
                | Heal(a, v) => bound(a) && value(v),
                SetModifier(a, b, _, factor) => {
                    bound(a)
                        && bound(b)
                        && match factor {
                            crate::ModifierFactor::Fixed(v) => v >= 0,
                            crate::ModifierFactor::Expr(id) => value(ValueInput::Expr(id)),
                        }
                }
                TransferCounterScaled(a, src, b, dst, _, terms) => {
                    bound(a)
                        && bound(b)
                        && terms.valid(src, dst, &t.counters)
                        && terms.scale.is_none_or(|(id, _)| {
                            b == ActorSelector::OwnerHouse && value(ValueInput::Expr(id))
                        })
                }
                DealDamage(a, v, _, source) => bound(a) && value(v) && source.is_none_or(bound),
                ApplyImpulse {
                    actor: a,
                    origin: b,
                    ..
                }
                | RemoveModifier(a, b, ..)
                | EnterContainer(a, b)
                | AttachEntity(a, b)
                | LinkEntities(a, b, _)
                | ClaimOwner(a, b)
                | BindOwner(a, b, ..)
                | TransferOwner(a, b) => bound(a) && bound(b),
                ReleaseOwners(a) => bound(a),
                RevealArea {
                    beneficiary,
                    center,
                    ..
                } => cell(center) && beneficiary.is_none_or(bound),
                ShroudArea { center, .. }
                | ApplyTileEffect(center, _)
                | AddTileResource(center, ..) => cell(center),
                AddField(c, _, v, _) => cell(c) && value(v),
                SignalAfterIf(a, _, _, id) => {
                    self.conditions.push(ConditionOp::Ref(id));
                    bound(a)
                }
                PlaceBlueprint(_) | PlaceBlueprintAt(..) | SpawnEntity(_) | PreventDeath
                | SetDamage(_) => false,
                EmitAt(a, _, _, _, _, from) => {
                    a == ActorSelector::TargetCell && from.is_none_or(bound)
                }
                SendFlight(..) | SetSurfaceSpan(..) | PlaceEntity(_) | ReconcileSpan(_) => true,
            };
            if !valid {
                return Err("Subject=House has no implicit entity, launch point or Self position");
            }
        }
        let mut visited = std::collections::BTreeSet::new();
        while let Some(condition) = self.conditions.pop() {
            if let ConditionOp::Ref(id) = condition {
                if !visited.insert(id) {
                    continue;
                }
                let def = t
                    .conditions
                    .get(id.0 as usize)
                    .ok_or("invalid named condition")?;
                self.conditions.extend(def.op);
                self.conditions.extend(
                    def.any
                        .iter()
                        .chain(&def.all)
                        .copied()
                        .chain(def.not)
                        .map(ConditionOp::Ref),
                );
            } else if !condition.actors_available(&t.value_exprs, &bound) {
                return Err("Subject=House condition requires an unbound entity");
            }
        }
        Ok(())
    }
}
