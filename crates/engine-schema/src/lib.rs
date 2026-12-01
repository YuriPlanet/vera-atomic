//! Deterministic layered compilation into immutable typed simulation rules.
use std::collections::BTreeMap;
use std::sync::Arc;
mod rule_compiler;
pub use rule_compiler::{
    AbilityDef, CastStepDef, ConditionDef, DataLinkDef, EffectDef, EntityDef, EventDef, FilterDef,
    LocomotorDef, QueueManagerDef, RuntimeUnsupported, TypedTables, UiBindingDef, UiButtonDef,
    UiPanelDef, UiSlotDef, WeaponSlotDef,
};
pub use rule_compiler::{
    AbilityId, ActorSelector, CastStepId, Color, Component, ConditionId, ConditionOp, CostMode,
    DataLinkId, DestinationSelector, EffectId, EffectOp, EventId, EventOp, FilterId, FilterOp,
    LocomotorId, LocomotorMode, QueueManagerId, QueueMode, Relation, SourceLost, SourceOp,
    StepConnect, TriggerMode, UiBindingId, UiButtonId, UiPanelId, UiSlotId, WeaponSlotId,
};
pub use rule_compiler::{IniLayer, Kind as RuleKind, Symbol as RuleSymbol, compile_layers};
pub type EventKind = EventOp;
pub type Condition = ConditionOp;
pub type Effect = EffectOp;
pub type RuleDef = EventDef;
pub type RuleCompilation = Compilation;
macro_rules! id { ($($n:ident),*) => {$ (#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)] pub struct $n(pub u32);)*}; }
id!(TagId, CounterId, TemplateId, RuleId);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scope {
    Entity,
    House,
    Ally,
    Global,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterDef {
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
    pub fn template(&self, name: &str) -> Option<TemplateId> {
        self.templates.get(name).copied()
    }
    pub fn rule_location(&self, id: RuleId) -> Option<&SourceLocation> {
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
    pub fn unsupported_operations(&self) -> &[RuntimeUnsupported] {
        &self.0.unsupported_operations
    }
    pub fn to_bytes(&self) -> Vec<u8> {
        rule_compiler::encode_tables(&self.0)
    }
    pub fn fingerprint(&self) -> u64 {
        self.to_bytes().iter().fold(0xcbf29ce484222325u64, |h, b| {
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
    const INPUT: &str = "[Rule:Grow]\nEvent=CounterChanged(Count)\nConditions=HasTag(Entity,Ready,true), CounterAtLeast(Count,2)\nEffects=SetTag(House,Ready,false), AddCounter(Count,-1)\n[Entity:Drone]\nTags=Ready\n[Counter:Count]\nScope=Entity\nMin=-5\nMax=10\nInitial=0\n[Tag:Ready]\n";
    #[test]
    fn resolves_forward_references_and_locations() {
        let c = compile_ini("rules.ini", INPUT).unwrap();
        assert_eq!(c.symbols.tag("Ready"), Some(TagId(0)));
        assert_eq!(c.symbols.counter("Count"), Some(CounterId(0)));
        assert_eq!(c.symbols.template("Drone"), Some(TemplateId(0)));
        assert_eq!(
            c.symbols.rule_location(RuleId(0)),
            Some(&SourceLocation {
                source: "rules.ini".into(),
                section: "Rule:Grow".into(),
                line: 1
            })
        );
        assert_eq!(c.rules.tag_count(), 1);
        assert_eq!(c.rules.templates()[0].tags, vec![TagId(0)]);
        assert_eq!(
            c.rules.counters()[0],
            CounterDef {
                scope: Scope::Entity,
                min: -5,
                max: 10,
                initial: 0
            }
        );
        assert_eq!(
            c.rules.rules()[0],
            RuleDef {
                templates: Vec::new(),
                global: true,
                event: EventKind::CounterChanged(CounterId(0)),
                conditions: vec![
                    Condition::HasTag {
                        scope: Scope::Entity,
                        tag: TagId(0),
                        present: true
                    },
                    Condition::CounterAtLeast {
                        counter: CounterId(0),
                        value: 2
                    }
                ],
                effects: vec![
                    Effect::SetTag {
                        scope: Scope::House,
                        tag: TagId(0),
                        present: false
                    },
                    Effect::AddCounter {
                        counter: CounterId(0),
                        delta: -1
                    }
                ]
            }
        );
    }
    #[test]
    fn fingerprints_only_compiled_data() {
        let a = compile_ini("first.ini", INPUT).unwrap();
        assert_eq!(a.rules.fingerprint(), 15_544_716_668_978_504_073);
        let b = compile_ini(
            "second.ini",
            &format!("; comments\r\n{}", INPUT.replace('\n', " ; comment\r\n")),
        )
        .unwrap();
        assert_eq!(a.rules.fingerprint(), b.rules.fingerprint());
        let changed = compile_ini("first.ini", &INPUT.replace("Count,-1", "Count,-2")).unwrap();
        assert_ne!(a.rules.fingerprint(), changed.rules.fingerprint());
        let renamed = compile_ini(
            "renamed.ini",
            &INPUT
                .replace("Ready", "Another")
                .replace(":Count]", ":Number]")
                .replace("(Count,", "(Number,")
                .replace("(Count)", "(Number)"),
        )
        .unwrap();
        assert_eq!(a.rules.fingerprint(), renamed.rules.fingerprint());
    }
    #[test]
    fn invalid_input_has_precise_context() {
        let source = "[Tag:A]\n[Tag:A]\n[Counter:C]\nScope=House\nMin=3\nMax=1\nInitial=2\n[Entity:E]\nTags=Missing\n[Rule:R]\nEvent=Spawn\nConditions=\nEffects=AddCounter(Absent,1)\n";
        let e = compile_ini("bad.ini", source).unwrap_err();
        assert!(e.iter().any(|d| d.source == "bad.ini"
            && d.section == "Tag:A"
            && d.line == 2
            && d.message.contains("duplicate")));
        assert!(
            e.iter()
                .any(|d| d.section == "Counter:C" && d.line == 3 && d.message.contains("range"))
        );
        assert!(
            e.iter().any(|d| d.section == "Entity:E"
                && d.line == 9
                && d.message.contains("unknown tag"))
        );
        assert!(e.iter().any(|d| d.section == "Rule:R"
            && d.line == 13
            && d.message.contains("unknown counter")));
    }
    #[test]
    fn rejects_bad_syntax_and_duplicate_fields() {
        for input in [
            "[Tag:A]\nOops=x",
            "[Entity:E]\nTags=A,",
            "[Rule:R]\nEvent=Spawn\nConditions=\nEffects=SetTag(Entity,A,true",
            "[Counter:C]\nScope=House\nScope=Entity\nMin=0\nMax=1\nInitial=0",
        ] {
            assert!(compile_ini("x", input).is_err(), "accepted {input}");
        }
    }
    #[test]
    fn ids_follow_declaration_order_not_alphabetical_order() {
        let c = compile_ini(
            "x",
            "[Tag:Z]\n[Tag:A]\n[Entity:Z]\nTags=A,Z\n[Entity:A]\nTags=\n",
        )
        .unwrap();
        assert_eq!(c.symbols.tag("Z"), Some(TagId(0)));
        assert_eq!(c.symbols.tag("A"), Some(TagId(1)));
        assert_eq!(c.symbols.template("Z"), Some(TemplateId(0)));
        assert_eq!(c.rules.templates()[0].tags, vec![TagId(1), TagId(0)]);
    }
}
