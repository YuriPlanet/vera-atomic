// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::visuals::{AssetLimits, VisualAssets, VisualKind};
use std::{collections::BTreeSet, fmt::Write, path::Path};

struct Audit<'a> {
    symbols: &'a Symbols,
    profile: &'a str,
    rows: BTreeSet<String>,
}

impl Audit<'_> {
    fn row(
        &mut self,
        subject: &str,
        slot: &str,
        action: &str,
        material: &str,
        art: Option<(&VisualDef, FrameLayout)>,
        condition: &str,
    ) {
        let mut line = format!("{}\t{subject}\t{slot}\t{action}\t{material}", self.profile);
        if let Some((def, layout)) = art {
            let hva = match &def.kind {
                VisualKind::Shp => "",
                VisualKind::Vxl { hva } => hva,
            };
            write!(
                line,
                "\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                def.image,
                def.palette,
                hva,
                layout.start,
                layout.frames,
                layout.facings,
                layout.facing_stride,
                layout.ticks_per_frame
            )
            .unwrap();
            assert!(
                layout.frames > 0 && layout.facings > 0 && layout.ticks_per_frame > 0,
                "{line}"
            );
        } else {
            line.push_str("\t\t\t\t\t\t\t\t");
        }
        write!(line, "\t{condition}").unwrap();
        assert!(!line.contains(['\r', '\n']) && line.matches('\t').count() == 13);
        self.rows.insert(line);
    }

    fn definition(
        &mut self,
        subject: &str,
        slot: &str,
        def: &VisualDef,
        loaded: bool,
        condition: &str,
    ) {
        let material = if loaded { "Mounted" } else { "OptionalAbsent" };
        for (action, layout) in strips(def, self.symbols) {
            self.row(
                subject,
                slot,
                &action,
                material,
                Some((def, layout)),
                condition,
            );
        }
    }

    fn actors(
        &mut self,
        config: &VisualConfig,
        assets: &VisualAssets,
        rules: &engine_schema::Rules,
    ) {
        let fallback = config.fallbacks;
        assert!(
            !(fallback.markers
                || fallback.weapon
                || fallback.arrival
                || fallback.damage
                || fallback.death)
        );
        for (i, entity) in rules.templates().iter().enumerate() {
            let id = i as u32;
            let name = symbol(self.symbols, RuleKind::Entity, id);
            let Some(def) = config.definition(id) else {
                assert!(config.hidden_body[i], "{name}");
                self.row(
                    name,
                    "Body",
                    "Hidden",
                    "AuthoredHidden",
                    None,
                    "explicit HiddenBody",
                );
                continue;
            };
            assert!(!config.hidden_body[i], "{name}");
            let loaded = assets.has_template(id);
            assert!(loaded || def.optional, "{} {name}", self.profile);
            let reason = if entity.locomotor.is_some() {
                "locomotor"
            } else {
                "stationary"
            };
            self.definition(name, "Body", def, loaded, reason);
            if let Some(alt) = &config.alternate_defs[i] {
                self.definition(name, "Alternate", alt, loaded, "alternate body");
            }
            for (index, layer) in config.layers(id).iter().enumerate() {
                let slot = format!("Layer.{}", layer.name);
                let condition = format!("{:?}", layer.state);
                self.definition(
                    name,
                    &slot,
                    &layer.visual,
                    assets.has_layer(id, index),
                    &condition,
                );
            }
            let mut weapons = BTreeSet::new();
            // Same domain as Sim's weapon_abilities. Some mounted abilities
            // have no FLH override and intentionally share an infantry strip.
            weapons.extend(
                entity
                    .abilities
                    .iter()
                    .filter_map(|id| rules.abilities[id.0 as usize].search_area.map(|_| id.0)),
            );
            weapons.extend(def.fire_flh.keys().copied());
            weapons.extend(def.fire_beam.iter().copied());
            weapons.extend(def.firing_actions.iter().map(|f| f.ability.0));
            weapons.extend(config.beam_bindings[i].keys().map(|(id, _)| *id));
            for gun in weapons {
                let operation = symbol(self.symbols, RuleKind::Ability, gun);
                let action = def.firing_actions.iter().find(|slot| slot.ability.0 == gun);
                let beam = config.beam_bindings[i]
                    .iter()
                    .filter(|((id, _), _)| *id == gun)
                    .map(|((_, kind), name)| format!("{kind:?}={name}"))
                    .collect::<Vec<_>>();
                let spec = format!(
                    "mount={:?}, action={action:?}, beams={beam:?}",
                    def.fire_flh.get(&gun)
                );
                self.row(name, "Weapon", operation, "Event", None, &spec);
            }
            if let Some(ports) = &entity.fire_from_host {
                let mut count = usize::from(entity.container_capacity.unwrap_or_default());
                count = count.max(def.fire_ports.len());
                for n in 0..count {
                    self.row(
                        name,
                        "FiringPort",
                        &n.to_string(),
                        "Event",
                        None,
                        &format!("{ports:?}"),
                    );
                }
            }
            for (index, style) in config.state_styles[i].iter().enumerate() {
                let condition = format!("{style:?}");
                self.row(
                    name,
                    "Material",
                    &format!("Style.{index}"),
                    "Gate",
                    None,
                    &condition,
                );
            }
        }
    }

    fn bindings(&mut self, cfg: &VisualConfig) {
        let anim = &cfg.animations;
        let mut covered = BTreeSet::new();
        for (subject, indices) in anim
            .by_key
            .iter()
            .map(|((_, id), v)| (*id, v))
            .chain(anim.attached_status.values().map(|v| (0, v)))
            .chain(anim.by_damage_warhead.values().map(|v| (0, v)))
        {
            for &index in indices {
                covered.insert(index);
                let b = &anim.bindings[index];
                let actor = binding_key(cfg, self.symbols, index, subject);
                let slot = format!("{:?}.{index}", b.trigger);
                let condition = format!(
                    "warhead={:?} status={:?} land={:?} follow={} replace={} delay={} trail={}",
                    b.warhead
                        .map(|v| symbol(self.symbols, RuleKind::Warhead, v)),
                    b.status
                        .map(|v| symbol(self.symbols, RuleKind::Status, v.0)),
                    b.contact_land,
                    b.follow,
                    b.replaces_body,
                    b.delay,
                    b.trail.is_some()
                );
                for &clip in &b.clips {
                    let art = &anim.clips[clip];
                    self.row(
                        &actor,
                        &slot,
                        &art.name,
                        "Binding",
                        Some((&art.visual, art.visual.idle)),
                        &condition,
                    );
                }
            }
        }
        assert_eq!(
            covered.len(),
            anim.bindings.len(),
            "unindexed animation bindings"
        );
        for clip in &anim.clips {
            self.row(
                "Animation",
                "Clip",
                &clip.name,
                "Clip",
                Some((&clip.visual, clip.visual.idle)),
                &format!("duration={} mode={:?}", clip.duration(), clip.mode),
            );
            if let Some(mark) = &clip.smudge {
                let art = &cfg.smudge_art[cfg.smudge_catalog[&mark.art].start];
                assert!(!art.optional);
                self.row(
                    "Animation",
                    "GroundMark",
                    &clip.name,
                    "Mounted",
                    Some((art, art.idle)),
                    &format!(
                        "first visit to frame {} at height < {:?} on {:?}",
                        mark.frame, mark.max_height, mark.land
                    ),
                );
            }
        }
        for (name, art) in &cfg.map_overlays {
            self.definition(name, "Overlay", art, true, "map overlay");
        }
        for (index, art) in cfg.resource_art.iter().enumerate() {
            self.definition(
                &art.template_name,
                &format!("Resource.{index}"),
                art,
                true,
                "resource layer",
            );
        }
        for (name, range) in &cfg.smudge_catalog {
            for (depth, index) in range.clone().enumerate() {
                self.definition(
                    name,
                    &format!("Smudge.{depth}"),
                    &cfg.smudge_art[index],
                    true,
                    "terrain mark",
                );
            }
        }
    }
}

#[test]
#[ignore = "requires installed retail YR assets in VERA_ASSET_ROOT"]
fn retail_animation_inventory() {
    let root = std::env::var_os("VERA_ASSET_ROOT").unwrap();
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let mut source = crate::app::retail::open_visual_sources(Path::new(&root)).unwrap();
    source.mount_pack(&pack).unwrap();
    let compiled = crate::app::skirmish::pack::compiled_pack();
    let text = VisualConfig::read(pack.join("visuals.ini")).unwrap();
    let mut rows = String::from(
        "Profile\tSubject\tSlot\tAction\tMaterial\tImage\tPalette\tHVA\tStart\tFrames\tFacings\tStride\tTicks\tCondition\n",
    );
    // GameMode changes room policy. Both modes use these same compiled assets.
    let names = VisualConfig::declared_profiles("visuals.ini", &text).unwrap();
    assert!(
        !names.is_empty(),
        "the stock pack must declare its material profiles"
    );
    for profile in &names {
        let cfg = VisualConfig::compile_for_theater(
            "visuals.ini",
            &text,
            &compiled.rules,
            &compiled.symbols,
            Some(profile),
        )
        .unwrap();
        let assets = VisualAssets::load(&cfg, &source, AssetLimits::default()).unwrap();
        let mut audit = Audit {
            symbols: &compiled.symbols,
            profile,
            rows: BTreeSet::new(),
        };
        audit.actors(&cfg, &assets, &compiled.rules);
        audit.bindings(&cfg);
        eprintln!(
            "animation inventory {profile}: {} declarations, {} templates, {} clips, {} binding groups",
            audit.rows.len(),
            compiled.rules.templates().len(),
            cfg.animations.clips.len(),
            cfg.animations.bindings.len()
        );
        for row in audit.rows {
            writeln!(rows, "{row}").unwrap();
        }
    }
    if let Some(dir) = directory() {
        std::fs::write(dir.join("inventory.tsv"), rows).unwrap();
    }
}
