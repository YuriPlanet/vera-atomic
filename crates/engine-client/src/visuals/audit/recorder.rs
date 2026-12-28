// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::visuals::config::discovery::AssetProfile;
use crate::{app::cncnet::MatchMode, sprite::SpriteInstance, visuals::VisualLayer};
use engine_render_proto::{
    Entity, RenderFramePacket,
    fx::{Cue, CueKind},
};
use engine_sim::{EntityId, Sim};
use std::{
    collections::BTreeMap,
    fmt::Write,
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Default)]
struct Count {
    first: u64,
    last: u64,
    ticks: u64,
    spans: u64,
    max_gap: u64,
}

impl Count {
    fn sample(&mut self, now: u64) {
        if self.ticks == 0 {
            self.first = now;
            self.spans = 1;
        } else if self.last == now {
            return;
        } else if now != self.last.saturating_add(1) {
            self.spans += 1;
            self.max_gap = self
                .max_gap
                .max(now.saturating_sub(self.last).saturating_sub(1));
        }
        self.last = now;
        self.ticks += 1;
    }
}

/// Match by cell before checking bound materials. Separate named profiles
/// may resolve to the same art, including the room's primary palette.
#[derive(Default)]
struct Regions {
    cells: BTreeMap<engine_map::CellCoord, usize>,
    profiles: Vec<(String, AssetProfile)>,
}
impl Regions {
    fn bind(config: &VisualConfig, biomes: &engine_map::theater::Biomes) -> Self {
        let mut result = Self::default();
        for (&cell, name) in biomes {
            let index = result
                .profiles
                .iter()
                .position(|(key, _)| key.eq_ignore_ascii_case(name))
                .unwrap_or_else(|| {
                    let actual = local(config, (cell.x, cell.y));
                    let index = result.profiles.len();
                    result.profiles.push((
                        name.to_ascii_uppercase(),
                        actual.asset_profile.clone().expect("compiled map profile"),
                    ));
                    index
                });
            result.cells.insert(cell, index);
        }
        result
    }

    fn name(&self, (config, (x, y)): (&VisualConfig, (i32, i32))) -> Option<&str> {
        let id = self.cells.get(&engine_map::CellCoord { x, y })?;
        let (name, expected) = &self.profiles[*id];
        assert_eq!(
            config.asset_profile.as_ref(),
            Some(expected),
            "profile at {x},{y}"
        );
        Some(name)
    }
}

// One recorder is explicitly armed by a real-map fixture. No trace is created by
// production clients, minimal INI tests, or fixtures overriding the visual text.
pub(crate) struct Recorder {
    path: PathBuf,
    room: String,
    primary: String,
    regions: Regions,
    viewer: Option<u32>,
    now: u64,
    symbols: Symbols,
    live: bool,
    samples: BTreeMap<String, Count>,
}

impl Recorder {
    pub fn open(mode: MatchMode, primary: &str, map: &str, symbols: &Symbols) -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = directory()?;
        let case = std::thread::current();
        let case = case.name().unwrap_or("unnamed");
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        Some(Self {
            path: dir.join(format!("witness-{}-{seq}.tsv", std::process::id())),
            room: format!("{case}\t{mode:?}\t{map}"),
            primary: primary.to_ascii_uppercase(),
            regions: Regions::default(),
            viewer: None,
            now: 0,
            symbols: symbols.clone(),
            live: false,
            samples: BTreeMap::new(),
        })
    }
    // Use the same profile table as VisualAssets::at. A room's primary profile
    // is insufficient for objects crossing a biome or explicit Appearance cells.
    pub fn regions(&mut self, config: &VisualConfig, biomes: &engine_map::theater::Biomes) {
        self.regions = Regions::bind(config, biomes);
    }
    fn note(
        &mut self,
        scope: Option<(&VisualConfig, (i32, i32))>,
        subject: &str,
        slot: &str,
        action: &str,
        kind: &str,
        id: u64,
    ) {
        if self.live {
            // Non-material events are scoped to the room, never proof of a regional sprite.
            let profile = scope
                .and_then(|scope| self.regions.name(scope))
                .unwrap_or(&self.primary);
            let key = format!(
                "{profile}\t{}\t{subject}\t{slot}\t{action}\t{kind}\t{id}",
                self.viewer
                    .map_or_else(|| "World".to_string(), |v| v.to_string())
            );
            self.samples.entry(key).or_default().sample(self.now);
        }
    }
    pub fn begin(&mut self, frame: &RenderFramePacket, sim: Option<&Sim>, cues: &[Cue]) {
        self.live = sim.is_some_and(|s| s.frame() == frame.frame);
        self.now = frame.frame;
        self.viewer = frame.observer;
        if !self.live {
            return;
        }
        for cue in cues {
            if let CueKind::WeaponFired {
                source,
                source_template,
                ability,
                port,
                ..
            } = cue.kind
            {
                let subject = symbol(&self.symbols, RuleKind::Entity, source_template).to_owned();
                if let Some(slot) = port {
                    self.note(
                        None,
                        &subject,
                        "FiringPort",
                        &slot.to_string(),
                        "Event",
                        source.0,
                    );
                    continue;
                }
                let action = symbol(&self.symbols, RuleKind::Ability, ability).to_owned();
                self.note(None, &subject, "Weapon", &action, "Event", source.0);
            }
        }
    }
    fn verified_subject(&self, sim: &Sim, entity: &Entity) -> Option<String> {
        if !self.live
            || !entity.identity.identified()
            || EntityId::from_wire(entity.handle.0)
                .and_then(|id| sim.template(id))
                .is_none_or(|t| t.0 != entity.template_id)
        {
            return None;
        }
        Some(symbol(&self.symbols, RuleKind::Entity, entity.template_id).to_owned())
    }
    // A passed material gate is a condition match, not a pixel sample.
    pub fn material_gate(
        &mut self,
        config: &VisualConfig,
        sim: &Sim,
        entity: &Entity,
        index: usize,
    ) {
        let Some(subject) = self.verified_subject(sim, entity) else {
            return;
        };
        let cell = ((entity.x >> 32) as i32, (entity.y >> 32) as i32);
        self.note(
            Some((local(config, cell), cell)),
            &subject,
            "Material",
            &format!("Style.{index}"),
            "Gate",
            entity.handle.0,
        );
    }
    pub fn resource(
        &mut self,
        config: &VisualConfig,
        resource: &engine_render_proto::ResourceCell,
        ramp: u8,
        sprite: &SpriteInstance,
    ) {
        let cell = (resource.x, resource.y);
        let config = local(config, cell);
        let set = config.resources[resource.resource as usize]
            .as_ref()
            .expect("resolved resource");
        let index = set.index([cell.0, cell.1], ramp);
        let art = &config.resource_art[index];
        self.note(
            Some((config, cell)),
            &art.template_name,
            &format!("Resource.{index}"),
            "Idle",
            sample_kind(sprite),
            instance(cell),
        );
    }
    pub fn overlay(&mut self, config: &VisualConfig, name: &str, sprite: &SpriteInstance) {
        let cell = (
            sprite.position[0].floor() as i32,
            sprite.position[1].floor() as i32,
        );
        let config = local(config, cell);
        let name = config
            .map_overlays
            .keys()
            .find(|key| key.eq_ignore_ascii_case(name))
            .expect("resolved overlay");
        self.note(
            Some((config, cell)),
            name,
            "Overlay",
            "Idle",
            sample_kind(sprite),
            instance(cell),
        );
    }
    pub fn smudge(
        &mut self,
        config: &VisualConfig,
        cell: (i32, i32),
        name: &str,
        depth: u32,
        visible: bool,
    ) {
        let config = local(config, cell);
        let stage = (depth as usize).min(config.smudge_catalog[name].len() - 1);
        let kind = if visible { "Sprite" } else { "Transparent" };
        self.note(
            Some((config, cell)),
            name,
            &format!("Smudge.{stage}"),
            "Idle",
            kind,
            instance(cell),
        );
    }
    pub fn sprite(
        &mut self,
        config: &VisualConfig,
        sim: &Sim,
        entity: &Entity,
        layer: Option<&VisualLayer>,
        pose: VisualPose,
        sprite: &SpriteInstance,
    ) {
        let Some(subject) = self.verified_subject(sim, entity) else {
            return;
        };
        let slot = layer.map_or_else(|| "Body".into(), |layer| format!("Layer.{}", layer.name));
        let cell = ((entity.x >> 32) as i32, (entity.y >> 32) as i32);
        let action = pose_name(pose, &self.symbols);
        let kind = sample_kind(sprite);
        self.note(
            Some((config, cell)),
            &subject,
            &slot,
            &action,
            kind,
            entity.handle.0,
        );
    }
    // A detached fall keeps the observed identity from capture. The original
    // handle may already have been released or its slot reused by the sim.
    pub fn death_sprite(
        &mut self,
        config: &VisualConfig,
        entity: &Entity,
        pose: VisualPose,
        sprite: &SpriteInstance,
    ) {
        if !self.live || !entity.identity.identified() || sprite.entity != entity.handle {
            return;
        }
        let subject = symbol(&self.symbols, RuleKind::Entity, entity.template_id).to_owned();
        let cell = ((entity.x >> 32) as i32, (entity.y >> 32) as i32);
        self.note(
            Some((config, cell)),
            &subject,
            "Body",
            &pose_name(pose, &self.symbols),
            sample_kind(sprite),
            entity.handle.0,
        );
    }
    pub fn clip(
        &mut self,
        config: &VisualConfig,
        clip: usize,
        binding: Option<(usize, u32)>,
        instance: u64,
        visible: bool,
    ) {
        if !self.live {
            return;
        }
        let name = &config.animations.clips[clip].name;
        let kind = if visible { "Clip" } else { "Transparent" };
        // Effect clips draw from the scene-level animation pool.
        self.note(None, "Animation", "Clip", name, kind, instance);
        if let Some((index, id)) = binding {
            let actor = binding_key(config, &self.symbols, index, id);
            let slot = format!("{:?}.{index}", config.animations.bindings[index].trigger);
            self.note(None, &actor, &slot, name, kind, instance);
        }
    }
    // A flash edge is an event, not evidence that any pixel changed.
    pub fn flash(&mut self, config: &VisualConfig, entity: &Entity, index: usize, tag: u32) {
        let actor = binding_key(config, &self.symbols, index, tag);
        self.note(
            None,
            &actor,
            &format!("Flash.{index}"),
            "TagEntered",
            "Event",
            entity.handle.0,
        );
    }
    pub fn ground_mark(
        &mut self,
        config: &VisualConfig,
        clip: &str,
        cell: (i32, i32),
        submitted: Option<bool>,
    ) {
        let config = local(config, cell);
        let instance = instance(cell);
        let kind = match submitted {
            Some(true) => "Sprite",
            Some(false) => "Transparent",
            None => "Event",
        };
        self.note(
            Some((config, cell)),
            "Animation",
            "GroundMark",
            clip,
            kind,
            instance,
        );
    }
    pub fn refused(&mut self, count: usize) {
        self.refused_stage("Refused", count);
    }

    pub fn recording(&self, frame: &RenderFramePacket) -> bool {
        self.live && self.now == frame.frame && self.viewer == frame.observer
    }

    pub fn refused_stage(&mut self, stage: &'static str, count: usize) {
        if count != 0 {
            self.note(None, "Scene", "Capacity", stage, "Rejected", count as u64);
        }
    }
}

#[test]
fn a_redraw_cannot_transfer_capacity_evidence_across_observers_or_ticks() {
    let mut audit = Recorder {
        path: Default::default(),
        room: String::new(),
        primary: "URBAN".into(),
        regions: Regions::default(),
        viewer: Some(1),
        now: 3,
        symbols: Symbols::default(),
        live: true,
        samples: BTreeMap::new(),
    };
    let mut frame = RenderFramePacket {
        observer: Some(1),
        frame: 3,
        ..Default::default()
    };
    assert!(audit.recording(&frame));
    audit.refused_stage("BeamLimit", 0);
    audit.refused_stage("BeamLimit", 2);
    audit.refused_stage("BeamLimit", 2);
    assert_eq!(audit.samples.len(), 1);
    assert_eq!(
        audit.samples["URBAN\t1\tScene\tCapacity\tBeamLimit\tRejected\t2"].ticks,
        1
    );
    audit.samples.clear();
    frame.observer = Some(0);
    assert!(!audit.recording(&frame));
    frame.observer = Some(1);
    frame.frame += 1;
    assert!(!audit.recording(&frame));
    frame.frame -= 1;
    audit.live = false;
    assert!(!audit.recording(&frame));
}

fn sample_kind(sprite: &SpriteInstance) -> &'static str {
    if sprite.opacity > 0.
        && sprite
            .frame
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] > 0)
    {
        "Sprite"
    } else {
        "Transparent"
    }
}
fn instance(cell: (i32, i32)) -> u64 {
    (u64::from(cell.0 as u32) << 32) | u64::from(cell.1 as u32)
}
fn local(config: &VisualConfig, cell: (i32, i32)) -> &VisualConfig {
    config
        .region_index
        .get(&engine_map::CellCoord {
            x: cell.0,
            y: cell.1,
        })
        .map_or(config, |&index| &config.regions[index])
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if std::thread::panicking() || self.samples.is_empty() {
            return;
        }
        let mut buf = String::from(
            "Case\tMode\tMap\tProfile\tObserver\tSubject\tSlot\tAction\tEvidence\tInstance\tFirstTick\tLastTick\tSamples\tSegments\tLongestGap\n",
        );
        for (key, count) in &self.samples {
            let Count {
                first,
                last,
                ticks,
                spans,
                max_gap,
            } = count;
            writeln!(
                buf,
                "{}\t{key}\t{first}\t{last}\t{ticks}\t{spans}\t{max_gap}",
                self.room
            )
            .unwrap();
        }
        std::fs::write(&self.path, buf).expect("save per-scene animation observations");
    }
}

#[test]
fn equal_materials_preserve_named_profiles_across_cells() {
    use engine_map::CellCoord;
    let rules = engine_schema::compile_ini("rules.ini", "[Entity:Scout]\n").unwrap();
    let text = "[VisualAssets]\nSelectedProfile=Auto\n\
              [AssetProfile:Plain]\nExtension=tem\n\
              [AssetProfile:Frost]\nExtension=sno\n\
              [AssetProfile:Ice]\nExtension=sno\n\
              [AssetProfile:Garden]\nExtension=tem\n\
              [Visual:Scout]\nKind=SHP\nImage=scout.shp\nPalette=unit{ext}.pal\n";
    let biomes = engine_map::theater::Biomes::from([
        (CellCoord { x: 0, y: 0 }, "PLAIN".into()),
        (CellCoord { x: 1, y: 0 }, "FROST".into()),
        (CellCoord { x: 2, y: 0 }, "ICE".into()),
        (CellCoord { x: 3, y: 0 }, "GARDEN".into()),
        (CellCoord { x: 4, y: 0 }, "ICE".into()),
    ]);
    let config = VisualConfig::compile_for_map(
        "visuals.ini",
        text,
        &rules.rules,
        &rules.symbols,
        "PLAIN",
        &biomes,
    )
    .unwrap();
    let names = VisualConfig::declared_profiles("visuals.ini", text).unwrap();
    let regions = Regions::bind(&config, &biomes);
    assert_eq!(regions.profiles.len(), 4);
    assert_eq!(regions.profiles.len(), names.len());
    for (point, name) in &biomes {
        let cell = (point.x, point.y);
        assert!(names.contains(name));
        assert_eq!(
            regions.name((local(&config, cell), cell)),
            Some(name.as_str())
        );
    }
}

#[test]
fn repeat_redraw_and_missing_frames_do_not_fake_continuity() {
    let mut count = Count::default();
    for tick in [1, 1, 2, 5, 6, 6] {
        count.sample(tick);
    }
    assert_eq!(
        (
            count.first,
            count.last,
            count.ticks,
            count.spans,
            count.max_gap
        ),
        (1, 6, 4, 2, 2)
    );
}
