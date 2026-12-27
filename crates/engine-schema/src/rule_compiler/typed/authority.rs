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
            | Self::OwnerBound(actor)
            | Self::OwnerLinksGte(actor, _)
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
            Self::OwnerHasEntityWithTag(_) => available(ActorSelector::OwnerHouse),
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
                    | ValueOp::OwnedCount(actor, _)
                    | ValueOp::Counter(actor, _) => available(actor),
                    ValueOp::Distance(a, b) | ValueOp::Distance3D(a, b) => {
                        available(a) && available(b)
                    }
                    ValueOp::AllianceCount(_) => available(ActorSelector::OwnerHouse),
                    _ => true,
                })
            }),
        }
    }
}

impl AbilityDef {
    pub(crate) fn validate_subject(&self, t: &TypedTables) -> Result<(), &'static str> {
        if let Some(profile) = self.activation.elevation {
            profile.validate()?;
            if self.activation.subject != AbilitySubject::Entity
                || self
                    .search_area
                    .and_then(|id| t.search_areas.get(id.0 as usize))
                    .is_none_or(|area| {
                        !matches!(area.shape, AreaShape::Cylinder | AreaShape::Sphere)
                    })
            {
                return Err("RangeElevation requires an entity ability with a radial SearchArea");
            }
        }
        if self.activation.public_activation
            && !self
                .activation
                .triggers
                .is_some_and(TriggerMode::allows_active)
        {
            return Err("PublicActivation requires a player-activated ability");
        }
        for (i, id) in self.cast_steps.iter().enumerate() {
            if t.cast_steps
                .get(id.0 as usize)
                .is_some_and(|step| step.admission == StepAdmission::Service)
                && (i + 1 != self.cast_steps.len()
                    || self.activation.subject != AbilitySubject::Entity
                    || self.queue_manager.is_some()
                    || self.burst != 1)
            {
                return Err(
                    "Approach=Service requires the final step of a direct single entity cast",
                );
            }
            if t.cast_steps
                .get(id.0 as usize)
                .is_some_and(|step| step.context)
                && (i != 0
                    || self.activation.subject != AbilitySubject::Entity
                    || !self
                        .activation
                        .triggers
                        .is_some_and(TriggerMode::allows_active))
            {
                return Err("Context requires the first step of an active entity ability");
            }
        }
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
        let role = Inputs::HOUSE_ABILITY;
        requirements.conditions.extend(
            self.start_conditions
                .iter()
                .chain(&self.select_conditions)
                .chain(self.activation.charge_condition.iter())
                .chain(self.abandon_when.iter())
                .map(|&c| (role, c)),
        );
        requirements
            .effects
            .extend(self.effects.iter().map(|&e| (role, e)));
        requirements.filter(t, self.target_filter, role)?;
        for id in &self.cast_steps {
            let step = t.cast_steps.get(id.0 as usize).ok_or("invalid CastStep")?;
            if step.admission.requires_approach() || step.auto_search_area.is_some() {
                return Err("Subject=House cannot approach or auto-search without an executor");
            }
            requirements
                .effects
                .extend(step.effects.iter().map(|&e| (role, e)));
            requirements.filter(t, step.target_filter, role)?;
            if let Some(area) = step.capture.area() {
                requirements.area(t, area, role)?;
            }
        }
        requirements.check(t)
    }
}

impl EventDef {
    pub(crate) fn validate_event_bindings(
        &self,
        t: &TypedTables,
        receipt_subject: Option<AbilitySubject>,
    ) -> Result<(), &'static str> {
        use super::super::{ReceiptStage, WatchScope};
        let inputs = match self.event {
            EventOp::Sustain(_) => Inputs {
                root: Root::Sustain,
                target: true,
                cell: true,
            },
            EventOp::Watch(watch) => Inputs {
                root: match watch.scope {
                    WatchScope::Entity => Root::Entity,
                    WatchScope::Global => Root::Global,
                    _ => Root::House,
                },
                target: false,
                cell: watch.spatial(),
            },
            EventOp::Receipt(_, stage) => Inputs {
                // An executor can disappear before dispatch. Only a rejection
                // or a House cast can never supply one at all.
                root: if stage != ReceiptStage::Rejected
                    && receipt_subject == Some(AbilitySubject::Entity)
                {
                    Root::Receipt
                } else {
                    Root::House
                },
                target: stage == ReceiptStage::Released,
                cell: false,
            },
            _ => return Ok(()),
        };
        self.validate_inputs(t, inputs)
    }

    pub(crate) fn validate_house_signal(&self, t: &TypedTables) -> Result<(), &'static str> {
        self.validate_inputs(
            t,
            Inputs {
                root: Root::House,
                target: false,
                cell: false,
            },
        )
    }

    fn validate_inputs(&self, t: &TypedTables, inputs: Inputs) -> Result<(), &'static str> {
        Bindings {
            conditions: self.conditions.iter().map(|&c| (inputs, c)).collect(),
            effects: self.effects.iter().map(|&e| (inputs, e)).collect(),
        }
        .check(t)
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Root {
    HouseAbility,
    Global,
    House,
    Entity,
    Receipt,
    Sustain,
}

/// Actor availability is lexical. A sub-query can bind its own Target or
/// TargetCell without exposing the observed object's real identity.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Inputs {
    root: Root,
    target: bool,
    cell: bool,
}

impl Inputs {
    const HOUSE_ABILITY: Self = Self {
        root: Root::HouseAbility,
        target: true,
        cell: true,
    };

    fn bind_target(self) -> Self {
        Self {
            target: true,
            ..self
        }
    }

    fn has(self, a: ActorSelector) -> bool {
        use ActorSelector::*;
        match a {
            Global => true,
            OwnerHouse | CasterHouse | OwnerAlliance | OwnerSide => self.root != Root::Global,
            Target => self.target,
            TargetCell => self.cell,
            Source | SourceHouse => matches!(self.root, Root::Receipt | Root::Sustain),
            Self_ | FootprintCenter => matches!(self.root, Root::Entity | Root::Sustain),
            Child => false,
            Actor | PreviousCell | TargetGroup | PreviousOwner | NewOwner => {
                self.root == Root::HouseAbility
            }
        }
    }
}

#[derive(Default)]
struct Bindings {
    effects: Vec<(Inputs, EffectOp)>,
    conditions: Vec<(Inputs, ConditionOp)>,
}

impl Bindings {
    fn area(
        &mut self,
        t: &TypedTables,
        id: SearchAreaId,
        inputs: Inputs,
    ) -> Result<(), &'static str> {
        let area = t
            .search_areas
            .get(id.0 as usize)
            .ok_or("invalid SearchArea")?;
        if !inputs.has(ActorSelector::Self_)
            && matches!(area.shape, AreaShape::Cone { .. } | AreaShape::Line { .. })
        {
            return Err("directional area requires an entity facing or an explicit direction");
        }
        self.filter(t, area.target_filter, inputs.bind_target())
    }
    fn filter(
        &mut self,
        t: &TypedTables,
        id: Option<FilterId>,
        inputs: Inputs,
    ) -> Result<(), &'static str> {
        if let Some(id) = id {
            self.conditions.extend(
                t.filters
                    .get(id.0 as usize)
                    .ok_or("invalid Filter")?
                    .conditions
                    .iter()
                    .map(|&c| (inputs, c)),
            );
        }
        Ok(())
    }

    fn check(mut self, t: &TypedTables) -> Result<(), &'static str> {
        use EffectOp::*;
        let mut seen = std::collections::BTreeSet::new();
        // Iterative traversal also handles invalid cyclic inputs before the graph check.
        while let Some((inputs, effect)) = self.effects.pop() {
            let bound = |a| inputs.has(a);
            let value = |v: ValueInput| v.actors_available(&t.value_exprs, &bound);
            let cell = |selector| match selector {
                CellSelector::Actor(a) => bound(a),
                CellSelector::TargetCell => inputs.cell,
            };
            let valid = match effect {
                Ref(id) => {
                    if !seen.insert((inputs, id)) {
                        continue;
                    }
                    let def = t.effects.get(id.0 as usize).ok_or("invalid named effect")?;
                    self.effects.extend(def.op.map(|op| (inputs, op)));
                    self.effects.extend(
                        def.sequence
                            .iter()
                            .chain(&def.set)
                            .map(|&id| (inputs, Ref(id))),
                    );
                    true
                }
                ChooseWeighted(id) => {
                    let table = t
                        .weighted_choices
                        .get(id.0 as usize)
                        .ok_or("invalid choice")?;
                    self.effects
                        .extend(table.choices.iter().map(|c| (inputs, Ref(c.effect))));
                    true
                }
                VisitLinks(a, _, id)
                | VisitContents(a, id)
                | VisitAttachmentHost(a, id)
                | VisitAttachments(a, id)
                | VisitOwned(a, _, id) => {
                    self.effects.push((inputs.bind_target(), Ref(id)));
                    bound(a)
                }
                Distribute(a, area, contact, _, id) => {
                    self.area(t, contact, inputs)?;
                    self.area(t, area, inputs)?;
                    self.effects.push((inputs.bind_target(), Ref(id)));
                    bound(a)
                }
                SearchArea(a, area, id) => {
                    self.area(t, area, inputs)?;
                    self.effects.push((inputs.bind_target(), Ref(id)));
                    bound(a)
                }
                SearchCells(c, _, id) => {
                    self.effects.push((
                        Inputs {
                            cell: true,
                            ..inputs
                        },
                        Ref(id),
                    ));
                    cell(c)
                }
                SetAppearance(a, source) => bound(a) && source.selector().is_none_or(bound),
                SetTag { actor: a, .. }
                | Notify(_, a, _)
                | ExploreMap(a, _)
                | SetMapSight(a, _)
                | SetMapShroud(a, ..)
                | ResetCounter(a, _)
                | EnqueueAbility(a, _)
                | SetLinkedSurface(a, ..)
                | DestroyEntity(a)
                | SignalAfter(a, ..)
                | ResetTimer(a, ..)
                | SetTimerPaused(a, ..)
                | CancelTimer(a, _)
                | AddTimerDuration(a, ..)
                | ApplyStatus(a, _)
                | RemoveStatus(a, _)
                | ReleaseAirborne(a, ..)
                | ExitContainer(a, _)
                | DetachEntity(a, _)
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
                            b.accepts_scaled_credit() && value(ValueInput::Expr(id))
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
                MoveTo(a, dest) | Relocate(a, dest, _) => {
                    if let Relocate(_, _, RelocationMode::AvailableOnMismatch(id)) = effect {
                        self.effects.push((inputs.bind_target(), Ref(id)));
                    }
                    bound(a)
                        && match dest {
                            DestinationSelector::Target => inputs.target,
                            DestinationSelector::TargetCell => inputs.cell,
                            DestinationSelector::RallyPoint => true,
                        }
                }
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
                    self.conditions.push((inputs, ConditionOp::Ref(id)));
                    bound(a)
                }
                PlaceBlueprint(_) | PlaceBlueprintAt(..) | SpawnEntity(_) | PreventDeath
                | SetDamage(_) => false,
                EmitAt(a, _, _, _, _, from) => {
                    bound(a)
                        && (a == ActorSelector::TargetCell || inputs.root == Root::Entity)
                        && from.is_none_or(bound)
                }
                SendFlight(..) => inputs.cell,
                SetSurfaceSpan(..) => true,
                PlaceEntity(id) | ReconcileSpan(id) => {
                    use crate::{CellPlacementOrder, PlacementHouse};
                    let p = t
                        .cell_placements
                        .get(id.0 as usize)
                        .ok_or("invalid placement")?;
                    let anchor = match p.order {
                        CellPlacementOrder::NearSubject => bound(ActorSelector::Self_),
                        CellPlacementOrder::NearTarget => bound(ActorSelector::Target),
                        CellPlacementOrder::RowMajor | CellPlacementOrder::DeterministicRandom => {
                            true
                        }
                    };
                    anchor
                        && match p.house {
                            PlacementHouse::Owner => bound(ActorSelector::OwnerHouse),
                            PlacementHouse::Caster => bound(ActorSelector::CasterHouse),
                            PlacementHouse::Fixed(_) => true,
                        }
                }
            };
            if !valid {
                return Err(if inputs.root == Root::HouseAbility {
                    "Subject=House has no implicit entity, launch point or Self position"
                } else {
                    "event effect requires an unbound actor or location"
                });
            }
        }
        let mut visited = std::collections::BTreeSet::new();
        while let Some((inputs, condition)) = self.conditions.pop() {
            if let ConditionOp::Ref(id) = condition {
                if !visited.insert((inputs, id)) {
                    continue;
                }
                let def = t
                    .conditions
                    .get(id.0 as usize)
                    .ok_or("invalid named condition")?;
                self.conditions.extend(def.op.map(|op| (inputs, op)));
                self.conditions.extend(
                    def.any
                        .iter()
                        .chain(&def.all)
                        .copied()
                        .chain(def.not)
                        .map(|id| (inputs, ConditionOp::Ref(id))),
                );
            } else if !condition.actors_available(&t.value_exprs, &|a| inputs.has(a)) {
                return Err(if inputs.root == Root::HouseAbility {
                    "Subject=House condition requires an unbound entity"
                } else {
                    "event condition requires an unbound actor"
                });
            }
        }
        Ok(())
    }
}
