// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic layered compilation into immutable typed simulation rules.
use std::collections::BTreeMap;
use std::sync::Arc;
pub mod ini_text;
mod rule_compiler;
mod rule_sources;
pub mod vrules;
pub use rule_compiler::MAX_COLLISION_TAGS;
pub use rule_compiler::{
    AbilityCost, AbilityDef, AbilityPayment, Acquisition, AimAxis, AppearanceSource, AreaLayer,
    AreaPriorityDef, AreaSample, AreaShape, AreaSort, AreaSurfaceSource, ArmorDef, Ascent,
    Assistance, AutoTargets, BlockedGoal, CapturePlan, CastStepDef, CellFieldDef, CellFieldId,
    Clearance, ClearanceSource, ConditionDef, Cooldown, CornerArc, CornerMode, DataLinkDef,
    DepotSelector, Descent, Drift, EffectDef, ElevationModelDef, EntityDef, EventDef, FilterDef,
    FirePorts, GroupFormation, Heuristic, IdentityDef, IntentSignal, LaunchPolicy, LinkOrders,
    LocomotorDef, MAX_TRANSFORM_OFFSET, MotionOptions, MuzzleOffset, OccupiedSurfacePolicy,
    Overflow, PassageDecision, PassageRelation, PassageRule, PassageVisibility, PathSmoothing,
    PathfindingDef, PaymentPlan, QueueManagerDef, RangeElevation, Recovery, Reserve, ReserveItem,
    RouteCycleDef, RouteCycleSource, RouteStarts, SearchAreaDef, ServiceDef, SlingDef, StatusDef,
    StatusPolicy, StatusVisibility, StepAdmission, SurfaceLinkDef, SurfacePoint, SurfaceServiceDef,
    SurfaceSpanDef, Suspension, TileEffectDef, TileResourceDef, TypedTables, UiBindingDef,
    UiButtonDef, UiSlotDef, UnreachableGoal, ValueExprDef, VectorMotionDef, WarheadDef,
    slope_speed_resolves, valid_speed_per_tick, valid_transform_offset,
};
pub use rule_compiler::{
    AbilityId, AbilitySubject, Activation, ActorSelector, ArmorId, AutoSearchOrigin, CastInput,
    CastStepId, ConditionId, ConditionOp, CostMode, CostScope, CounterComparison, DataLinkId,
    DestinationSelector, Dispatch, EffectId, EffectOp, EventId, EventOp, FilterId, FlightGuidance,
    FlightPolicy, GroundContactPolicy, InitialAim, LandType, LandTypeMask, LocomotorId,
    LocomotorMode, ModifierFactor, ModifierKind, NoticeAudience, ProductPlacement, QueueManagerId,
    Relation, RelocationMode, SearchAreaId, SourceLost, SourceOp, StatusId, SubCellSlots,
    SurfaceMask, SurfaceSpanId, SustainDef, TileEffectId, TileResourceId, Tracking, TransferTerms,
    TransformInherit, TriggerMode, UiBindingId, UiButtonId, UiSlotId, ValueExprId, ValueInput,
    ValueOp, WarheadId,
};
pub use rule_compiler::{
    CellBlockFilter, CellOccupancyFilter, CellQueryDef, CellQueryId, CellQueryShape,
    CellResourceFilter, CellSelector, CellSite,
};
pub use rule_compiler::{
    CellOccupancy, CellPlacementDef, CellPlacementId, CellPlacementOrder, LandVariant,
    PlacementHouse, SpanRule, WeightedChoice, WeightedChoiceDef, WeightedChoiceId,
};
pub use rule_compiler::{DiplomacyDef, FogMode, FogOfWarDef, HouseGroup};
pub use rule_compiler::{
    HouseTagEdge, ReceiptStage, WatchDef, WatchDependency, WatchDisable, WatchEdge, WatchInitial,
    WatchQuota, WatchScope, WatchUntil,
};
pub use rule_compiler::{
    IniLayer, Kind as RuleKind, Symbol as RuleSymbol, compile_layers, is_rule_section_kind,
};
pub use rule_sources::RuleSources;
pub type EventKind = EventOp;
pub type Condition = ConditionOp;
pub type Effect = EffectOp;
pub type RuleDef = EventDef;
pub type RuleCompilation = Compilation;
macro_rules! id { ($($n:ident),*) => {$ (#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)] pub struct $n(pub u32);)*}; }
id!(TagId, CounterId, TemplateId);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scope {
    Entity,
    House,
    Ally,
    Global,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterDef {
    pub reserve: Option<Reserve>,
    pub scope: Scope,
    pub min: i64,
    pub max: i64,
    pub initial: i64,
}
pub type TemplateDef = EntityDef;
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceLocation {
    pub source: String,
    pub section: String,
    pub line: usize,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub source: String,
    pub section: String,
    pub line: usize,
    pub message: String,
}
#[derive(Clone, Debug, Default)]
pub struct Symbols {
    pub(crate) entries: Vec<RuleSymbol>,
    pub(crate) tags: BTreeMap<String, TagId>,
    pub(crate) counters: BTreeMap<String, CounterId>,
    pub(crate) abilities: BTreeMap<String, AbilityId>,
    pub(crate) templates: BTreeMap<String, TemplateId>,
    pub(crate) rules: Vec<SourceLocation>,
}
impl Symbols {
    pub fn iter(&self) -> std::slice::Iter<'_, RuleSymbol> {
        self.entries.iter()
    }
    pub fn tag(&self, name: &str) -> Option<TagId> {
        self.tags.get(name).copied()
    }
    pub fn counter(&self, name: &str) -> Option<CounterId> {
        self.counters.get(name).copied()
    }
    pub fn ability(&self, name: &str) -> Option<AbilityId> {
        self.abilities.get(name).copied()
    }
    pub fn template(&self, name: &str) -> Option<TemplateId> {
        self.templates.get(name).copied()
    }
    pub fn event_location(&self, id: EventId) -> Option<&SourceLocation> {
        self.rules.get(id.0 as usize)
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rules(pub(crate) Arc<TypedTables>);
impl std::ops::Deref for Rules {
    type Target = TypedTables;
    fn deref(&self) -> &TypedTables {
        &self.0
    }
}
impl Rules {
    /// Resolve the retained rack shared by all rounds using this profile.
    pub fn launch_queue(&self, template: TemplateId) -> Option<crate::QueueManagerId> {
        let motion = self.templates().get(template.0 as usize)?.locomotor?;
        let (link, _) = self.locomotors[motion.0 as usize]
            .vector_motion
            .as_ref()?
            .launch
            .hold?;
        self.data_links[link.0 as usize].retain_queue
    }

    pub fn fog_of_war(&self) -> FogOfWarDef {
        self.0.fog_of_war
    }
    pub fn tag_count(&self) -> usize {
        self.0.tag_count
    }
    pub fn templates(&self) -> &[EntityDef] {
        &self.0.entities
    }
    pub fn counters(&self) -> &[CounterDef] {
        &self.0.counters
    }
    pub fn rules(&self) -> &[RuleDef] {
        &self.0.events
    }
    /// Resolves the nearest authored armor factor in Q32.32.
    pub fn armor_factor(&self, warhead: Option<WarheadId>, armor: Option<ArmorId>) -> i64 {
        self.resolve_armor_factor(warhead, armor, None)
            .expect("unbounded lookup")
    }
    /// Resolves the factor with a deterministic per-armor-step budget.
    pub fn armor_factor_bounded(
        &self,
        warhead: Option<WarheadId>,
        armor: Option<ArmorId>,
        budget: &mut usize,
    ) -> Option<i64> {
        self.resolve_armor_factor(warhead, armor, Some(budget))
    }
    fn resolve_armor_factor(
        &self,
        warhead: Option<WarheadId>,
        mut armor: Option<ArmorId>,
        mut budget: Option<&mut usize>,
    ) -> Option<i64> {
        if let Some(warhead) = warhead.and_then(|id| self.warheads.get(id.0 as usize)) {
            while let Some(id) = armor {
                if let Some(left) = budget.as_deref_mut() {
                    if *left == 0 {
                        return None;
                    }
                    *left -= 1;
                }
                if let Ok(index) = warhead.verses.binary_search_by_key(&id, |entry| entry.0) {
                    return Some(warhead.verses[index].1);
                }
                armor = self
                    .armors
                    .get(id.0 as usize)
                    .and_then(|armor| armor.parent);
            }
        }
        Some(1_i64 << 32)
    }
    pub fn to_bytes(&self) -> Vec<u8> {
        rule_compiler::encode_tables(&self.0)
    }
    /// Fingerprint the B baseline and the enabled simulation navigation settings.
    /// Threat sources enter this fingerprint when any entity coefficient is nonzero.
    pub fn simulation_fingerprint(&self) -> u64 {
        Self::hash_bytes(&rule_compiler::encode_simulation_tables(&self.0))
    }
    /// Bind threat sources to state when an active command supplies its own coefficient.
    pub fn threat_sources_fingerprint(&self) -> u64 {
        rule_compiler::threat_sources_fingerprint(&self.0)
    }
    pub fn fingerprint(&self) -> u64 {
        Self::hash_bytes(&self.to_bytes())
    }
    pub(crate) fn hash_bytes(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        })
    }
}
#[derive(Clone, Debug)]
pub struct Compilation {
    pub rules: Rules,
    pub symbols: Symbols,
}
fn named(v: &str) -> bool {
    !v.is_empty()
        && v.chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}
pub fn compile_ini(source: &str, input: &str) -> Result<Compilation, Vec<Diagnostic>> {
    compile_layers(&[IniLayer {
        name: source,
        text: input,
    }])
}

#[cfg(test)]
mod tests {
    use super::*;
    const INPUT: &str = "[Event:Grow]\nEvent=OnCounterChanged(Count)\nGlobal=yes\nCondition=Cond_HasTag(Self,Ready),Cond_ValueGTE(Counter(Self,Count),2)\nEffect=Eff_SetTag(OwnerHouse,Ready,false),Eff_AddCounter(Self,Count,-1)\n[Entity:Drone]\nTags=Ready\n[Counter:Count]\nScope=Entity\nMin=-5\nMax=10\nInitial=0\n[Tag:Ready]\n";
    #[test]
    fn resolves_references_and_encodes_typed_operations() {
        let c = compile_ini("rules.ini", INPUT).unwrap();
        assert_eq!(c.symbols.tag("Drone"), Some(TagId(0)));
        assert_eq!(c.symbols.tag("Ready"), Some(TagId(1)));
        assert_eq!(
            c.symbols.event_location(EventId(0)).unwrap().section,
            "Event:Grow"
        );
        assert_eq!(c.rules.entities[0].tags, vec![TagId(1), TagId(0)]);
        assert!(c.rules.events[0].global);
        assert_eq!(
            c.rules.events[0].conditions,
            vec![
                ConditionOp::HasTag {
                    actor: ActorSelector::Self_,
                    tag: TagId(1),
                    present: true
                },
                ConditionOp::CompareValue {
                    left: ValueInput::Counter(ActorSelector::Self_, CounterId(0)),
                    comparison: CounterComparison::GreaterOrEqual,
                    right: ValueInput::Integer(2)
                }
            ]
        );
        assert_eq!(
            c.rules.events[0].effects,
            vec![
                EffectOp::SetTag {
                    actor: ActorSelector::OwnerHouse,
                    tag: TagId(1),
                    present: false
                },
                EffectOp::AddCounter {
                    actor: ActorSelector::Self_,
                    counter: CounterId(0),
                    delta: ValueInput::Integer(-1)
                }
            ]
        );
        assert_eq!(&c.rules.to_bytes()[..3], &[0x56, 0x41, 0]);
    }
    #[test]
    fn fingerprints_only_compiled_data() {
        let a = compile_ini("first.ini", INPUT).unwrap();
        let b = compile_ini(
            "second.ini",
            &format!("; comment\r\n{}", INPUT.replace('\n', " ; comment\r\n")),
        )
        .unwrap();
        assert_eq!(a.rules.fingerprint(), b.rules.fingerprint());
        let changed = compile_ini("first.ini", &INPUT.replace("Count,-1", "Count,-2")).unwrap();
        assert_ne!(a.rules.fingerprint(), changed.rules.fingerprint());
    }
    #[test]
    fn invalid_input_has_precise_context() {
        let input = "[Tag:A]\n[Tag:A]\n[Counter:C]\nScope=House\nMin=3\nMax=1\nInitial=2\n[Entity:E]\nTags=Missing\n[Event:R]\nEvent=OnSpawn()\nEffect=Eff_AddCounter(Self,Absent,1)\n";
        let e = compile_ini("bad.ini", input).unwrap_err();
        assert!(
            e.iter()
                .any(|d| d.section == "Tag:A" && d.line == 2 && d.message.contains("duplicate"))
        );
        assert!(
            e.iter()
                .any(|d| d.section == "Counter:C" && d.line == 3 && d.message.contains("range"))
        );
        assert!(
            e.iter().any(|d| d.section == "Entity:E"
                && d.line == 9
                && d.message.contains("unknown tag"))
        );
        assert!(e.iter().any(|d| d.section == "Event:R"
            && d.line == 12
            && d.message.contains("unknown counter")));
    }
}
