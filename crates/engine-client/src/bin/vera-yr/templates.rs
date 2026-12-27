// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Pack, Result,
    ini::{Doc, Field, Report, parse},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub struct Production {
    pub action: String,
    pub cost: String,
    pub frames: String,
    product: String,
    preset: String,
}

#[derive(Clone)]
pub struct Object {
    pub id: String,
    pub template: String,
    pub kind: String,
    pub image: String,
    pub production: Option<Production>,
    pub deployed: Option<String>,
    pub cloneable: bool,
}
impl Object {
    pub fn forms(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.id.as_str()).chain(self.deployed.as_deref())
    }
    pub fn button(&self) -> Option<String> {
        self.production
            .as_ref()
            .map(|p| format!("Button:{}", p.action))
    }
}
pub struct Index {
    table: Doc,
    pub objects: Vec<Object>,
    pub skipped: BTreeSet<String>,
}
pub fn named<'a>(doc: &'a Doc, kind: &str, id: &str) -> Option<&'a str> {
    doc.find(&format!("{kind}:{id}"))?
        .name
        .split_once(':')
        .map(|(_, v)| v)
}
pub fn identifier(s: &str) -> Result<()> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(format!("invalid identifier {s}").into());
    }
    Ok(())
}
pub fn stem(s: &str) -> &str {
    s.split('.').next().unwrap_or(s)
}
// Read each set of bare fields from the same production preset.
fn productions(rules: &Doc) -> Result<BTreeMap<&str, Production>> {
    let mappings = rules
        .sections
        .iter()
        .filter(|s| s.name.starts_with("PresetCompat:") && s.get("HostKinds") == Some("Ability"))
        .filter_map(|s| {
            Some((
                s.get("Map.Product")?,
                s.get("Map.Cost")?,
                s.get("Map.Frames")?,
                s.get("Preset")?,
            ))
        })
        .collect::<Vec<_>>();
    let mut result = BTreeMap::new();
    for skill in &rules.sections {
        let Some(action) = skill.name.strip_prefix("Ability:") else {
            continue;
        };
        for &(product, cost, frames, preset) in &mappings {
            let Some(id) = skill.get(product) else {
                continue;
            };
            let production = Production {
                action: action.into(),
                product: product.into(),
                cost: cost.into(),
                frames: frames.into(),
                preset: preset.into(),
            };
            if result.insert(id, production).is_some() {
                return Err(format!("multiple producers for {id}").into());
            }
        }
    }
    Ok(result)
}

fn transform(rules: &Doc, id: &str) -> Result<Option<(String, String)>> {
    let entity = rules.section(&format!("Entity:{id}"))?;
    for name in entity
        .get("Abilities")
        .unwrap_or("")
        .split(',')
        .map(str::trim)
    {
        if let Some(to) = rules.find(&format!("Ability:{name}")).and_then(|s| {
            s.get("ChangeForm.Into")
                .or_else(|| s.get("ChangeFormWithRank.Into"))
        }) {
            return Ok(Some((name.into(), to.into())));
        }
    }
    Ok(None)
}
impl Index {
    pub fn new(pack: &Pack) -> Result<Self> {
        let table = Doc {
            sections: parse("catalog.ini", include_str!("catalog.ini"))?,
            ..Default::default()
        };
        let mut objects = vec![];
        let mut producers = productions(&pack.rules)?;
        for s in &pack.rules.sections {
            let Some(id) = s.name.strip_prefix("Entity:") else {
                continue;
            };
            let Some(image) = pack
                .visuals
                .find(&format!("Visual:{id}"))
                .or_else(|| pack.visuals.find(&format!("OptionalVisual:{id}")))
                .and_then(|v| v.get("Image"))
            else {
                continue;
            };
            let listed = |k: &str| {
                table
                    .find(k)
                    .is_some_and(|row| row.fields.iter().any(|(_, v)| v == id))
            };
            let (kind, cloneable) = if listed("InfantryTypes") {
                ("InfantryTypes", true)
            } else if listed("VehicleTypes") {
                ("VehicleTypes", true)
            } else if listed("AircraftTypes") {
                ("AircraftTypes", false)
            } else if listed("OtherVehicles") {
                ("VehicleTypes", false)
            } else if listed("Yards") || s.fields.iter().any(|(k, _)| k.ends_with(".Refund")) {
                ("BuildingTypes", false)
            } else {
                continue;
            };
            objects.push(Object {
                id: id.into(),
                template: id.into(),
                kind: kind.into(),
                image: stem(image).into(),
                production: producers.remove(id),
                deployed: if cloneable {
                    transform(&pack.rules, id)?.map(|(_, to)| to)
                } else {
                    None
                },
                cloneable,
            });
        }
        Ok(Self {
            table,
            objects,
            skipped: BTreeSet::new(),
        })
    }
    pub fn lookup(&self, section: &str, key: &str) -> Option<&str> {
        self.table
            .find(section)?
            .fields
            .iter()
            .find(|(k, _)| !k.is_empty() && k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
    pub fn resolve(&self, name: &str) -> Option<&Object> {
        let id = self
            .lookup("InfantryTypes", name)
            .or_else(|| self.lookup("VehicleTypes", name))
            .unwrap_or(name);
        self.objects.iter().find(|o| o.id.eq_ignore_ascii_case(id))
    }
    pub fn register(
        &mut self,
        pack: &mut Pack,
        fields: &[Field],
        report: &mut Report,
    ) -> Result<()> {
        let mut registered = BTreeSet::new();
        for f in fields.iter().filter(|f| registry(f)) {
            let id = &f.value;
            identifier(id).map_err(|e| format!("{}: {e}", f.at()))?;
            let upper = id.to_ascii_uppercase();
            if !registered.insert(upper.clone()) {
                return Err(format!("{}: duplicate registration", f.at()).into());
            }
            if let Some(old) = self.resolve(id) {
                if f.key == "+" {
                    return Err(
                        format!("{}: registration conflicts with {}", f.at(), old.id).into(),
                    );
                }
                if !old.kind.eq_ignore_ascii_case(&f.section) {
                    return Err(format!("{}: incompatible registration", f.at()).into());
                }
                report.record(f, "existing", format!("Entity:{}", old.id));
                continue;
            }
            let image = fields
                .iter()
                .find(|v| v.section.eq_ignore_ascii_case(id) && v.key.eq_ignore_ascii_case("Image"))
                .map(|v| v.value.as_str())
                .unwrap_or("");
            let candidates: Vec<_> = self
                .objects
                .iter()
                .filter(|o| {
                    o.cloneable
                        && o.template == o.id
                        && o.kind.eq_ignore_ascii_case(&f.section)
                        && o.image.eq_ignore_ascii_case(stem(image))
                })
                .collect();
            let [source] = candidates.as_slice() else {
                report.warn(
                    f,
                    if candidates.is_empty() {
                        "no supported template for list and Image"
                    } else {
                        "ambiguous Image in type list"
                    },
                );
                self.skipped.insert(upper);
                continue;
            };
            let object = pack
                .duplicate(source, id)
                .map_err(|e| format!("{}: {e}", f.at()))?;
            report.record(f, "cloned", format!("Entity:{id} <- Entity:{}", source.id));
            self.objects.push(object);
        }
        Ok(())
    }
    pub fn owners(&self, pack: &mut Pack, obj: &Object, value: &str) -> Result<()> {
        let mut selected = BTreeSet::new();
        for country in value.split(',').map(str::trim) {
            selected.insert(
                self.lookup("Countries", country)
                    .ok_or_else(|| format!("invalid Owner {country}"))?,
            );
        }
        let name = &obj
            .production
            .as_ref()
            .ok_or("missing training ability")?
            .action;
        let mut checks = vec![];
        for side in ["Allied", "Soviet"] {
            let factory = self
                .lookup("Factories", &format!("{}.{side}", obj.kind))
                .ok_or("missing factory mapping")?;
            let enabled = selected.contains(side);
            pack.rules
                .edit(&format!("Entity:{factory}"))?
                .list("Abilities", name, enabled);
            if enabled {
                checks.push(format!("Cond_OwnerHasEntityWithTag({factory})"))
            }
        }
        let condition = if checks.len() == 1 {
            checks.remove(0)
        } else {
            let mut names = vec![];
            for (i, op) in checks.iter().enumerate() {
                if let Some(existing) = pack
                    .rules
                    .sections
                    .iter()
                    .find(|s| s.name.starts_with("Condition:") && s.get("Op") == Some(op))
                {
                    names.push(existing.name["Condition:".len()..].to_owned());
                    continue;
                }
                let key = format!("{}_HasProducer{i}", obj.id);
                pack.rules
                    .insert(&format!("Condition:{key}"), Default::default())?
                    .set("Op", op);
                names.push(key);
            }
            let any = names.join(",");
            if let Some(existing) = pack
                .rules
                .sections
                .iter()
                .find(|s| s.name.starts_with("Condition:") && s.get("Any") == Some(&any))
            {
                existing.name["Condition:".len()..].to_owned()
            } else {
                let key = format!("{}_AnyProducer", obj.id);
                pack.rules
                    .insert(&format!("Condition:{key}"), Default::default())?
                    .set("Any", any);
                key
            }
        };
        let button = pack.rules.edit(&format!("UiButton:{name}"))?;
        button.set("VisibleCondition", condition);
        Ok(())
    }
}

pub fn registry(f: &Field) -> bool {
    [
        "InfantryTypes",
        "VehicleTypes",
        "BuildingTypes",
        "AircraftTypes",
        "VesselTypes",
        "NavalTypes",
    ]
    .iter()
    .any(|s| s.eq_ignore_ascii_case(&f.section))
        && (f.key == "+" || f.key.parse::<u32>().is_ok())
}

impl Pack {
    fn copy_action(&mut self, old: &str, new: &str) -> Result<()> {
        for kind in ["Ability", "UiButton"] {
            let source = self.rules.section(&format!("{kind}:{old}"))?.clone();
            self.rules.insert(&format!("{kind}:{new}"), source)?;
        }
        let source = self.sidebar.section(&format!("Button:{old}"))?.clone();
        let button = self.sidebar.insert(&format!("Button:{new}"), source)?;
        button.set("Ability", new);
        button.set("RuleButton", new);
        Ok(())
    }
    fn duplicate(&mut self, source: &Object, id: &str) -> Result<Object> {
        let production = source
            .production
            .as_ref()
            .ok_or("missing template production")?;
        let old = &production.action;
        let train = format!("{id}_Train");
        self.copy_action(old, &train)?;
        self.rules
            .edit(&format!("Ability:{train}"))?
            .set(&production.product, id);
        self.sidebar
            .edit(&format!("Button:{train}"))?
            .set("Label", id);
        let mut found = false;
        for section in &mut self.rules.sections {
            if section.name.starts_with("Entity:")
                && section
                    .get("Abilities")
                    .is_some_and(|v| v.split(',').any(|a| a.trim() == old))
            {
                section.list("Abilities", &train, true);
                found = true;
            }
        }
        if !found {
            return Err(format!("no factory for {old}").into());
        }
        let mut new = source.clone();
        new.id = id.into();
        new.production = Some(Production {
            action: train,
            ..production.clone()
        });
        new.deployed = source
            .deployed
            .as_ref()
            .map(|_| format!("{id}_FormDeployed"));
        for (from, to) in source.forms().zip(new.forms()) {
            if named(&self.rules, "Tag", to).is_some() {
                return Err(format!("tag conflict {to}").into());
            }
            let mut entity = self.rules.section(&format!("Entity:{from}"))?.clone();
            if from != source.id
                && let Some(events) = entity.get("Events")
            {
                let quote = self
                    .rules
                    .section(&format!("Preset:{}", production.preset))?
                    .require("Default.Quote")?;
                let original = quote.replace("${Product}", &source.id);
                let replacement = quote.replace("${Product}", id);
                let names = events
                    .split(',')
                    .map(str::trim)
                    .map(|v| {
                        if v == original {
                            replacement.as_str()
                        } else {
                            v
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                entity.set("Events", names);
            }
            let actions = entity.require("Abilities")?.to_owned();
            for action in actions.split(',').map(str::trim) {
                let visible = format!("Cond_HasTag(Self,{from})");
                if self
                    .rules
                    .find(&format!("UiButton:{action}"))
                    .and_then(|s| s.get("VisibleCondition"))
                    != Some(&visible)
                {
                    continue;
                }
                let ability = self.rules.section(&format!("Ability:{action}"))?;
                let binding = if ability.get("ChangeFormWithRank.Into").is_some() {
                    "ChangeFormWithRank.Into"
                } else {
                    "ChangeForm.Into"
                };
                if let Some(target) = ability.get(binding) {
                    let destination = source
                        .forms()
                        .zip(new.forms())
                        .find(|(v, _)| *v == target)
                        .ok_or("unpaired transformation")?
                        .1;
                    let name = if from == source.id {
                        format!("{id}_Deploy")
                    } else {
                        format!("{id}_Undeploy")
                    };
                    self.copy_action(action, &name)?;
                    self.rules
                        .edit(&format!("Ability:{name}"))?
                        .set(binding, destination);
                    self.rules
                        .edit(&format!("UiButton:{name}"))?
                        .set("VisibleCondition", format!("Cond_HasTag(Self,{to})"));
                    entity.list("Abilities", action, false);
                    entity.list("Abilities", &name, true);
                } else {
                    // Shared orders (capture and repair) gate on the template tag.
                    entity.list("Tags", from, true);
                }
            }
            self.rules.insert(&format!("Entity:{to}"), entity)?;
            let visual = format!("Visual:{from}");
            let layers = format!("Layer:{from}:");
            let bindings = self
                .visuals
                .sections
                .iter()
                .filter(|s| {
                    s.name == visual
                        || s.name.starts_with(&layers)
                        || (s.name.starts_with("AnimationBinding:")
                            && s.get("Subject") == Some(from))
                })
                .cloned()
                .collect::<Vec<_>>();
            for mut s in bindings {
                let name = if s.name == visual {
                    format!("Visual:{to}")
                } else if let Some(layer) = s.name.strip_prefix(&layers) {
                    format!("Layer:{to}:{layer}")
                } else {
                    s.set("Subject", to);
                    format!("{}_{to}", s.name)
                };
                if let Some(target) = s.get("When.Replaces")
                    && let Some((_, mapped)) = source
                        .forms()
                        .zip(new.forms())
                        .find(|(orig, _)| *orig == target)
                {
                    s.set("When.Replaces", mapped);
                }
                self.visuals.insert(&name, s)?;
            }
            let events = self
                .audio
                .sections
                .iter()
                .filter_map(|s| {
                    let (prefix, target) = s.name.rsplit_once(':')?;
                    (prefix.contains(':') && target == from)
                        .then(|| (format!("{prefix}:{to}"), s.clone()))
                })
                .collect::<Vec<_>>();
            for (name, event) in events {
                self.audio.insert(&name, event)?;
            }
        }
        Ok(new)
    }
}
