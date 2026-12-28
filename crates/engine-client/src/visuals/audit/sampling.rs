// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Synthetic inputs to the installed-material resolvers. No observed events,
//! gameplay eligibility, draw submissions or mode coverage are inferred here.
use super::*;
use crate::visuals::{FragmentVoxel, ResolvedVisual, VisualError};
use engine_render_proto::{Entity, Handle, Identity, Layer};

pub(super) const HEADER: &str = "Profile\tSubject\tSlot\tAction\tSelector\tHeadings\tSteps\tResolved\tTransparent\tBodyClamps\tAbsent\tDirectOnlyStages\n";

#[derive(Default)]
struct Strip {
    key: String,
    resolved: u64,
    transparent: u64,
    clamps: u64,
    absent: u64,
    direct_only: Vec<u32>,
}

impl Strip {
    fn check(
        &mut self,
        def: &VisualDef,
        expected: u32,
        result: Result<ResolvedVisual, VisualError>,
    ) -> u32 {
        let resolved = result.unwrap_or_else(|e| {
            panic!(
                "{} {} at {} expected frame {expected}: {e}",
                self.key, def.image, self.resolved
            )
        });
        let index = resolved.frame_index;
        assert_eq!(index, expected, "{} at {}", self.key, self.resolved);
        let frame = resolved.frame;
        assert_eq!(
            frame.voxel,
            matches!(def.kind, VisualKind::Vxl { .. }),
            "{}",
            self.key
        );
        assert!((0.0..=1.0).contains(&resolved.opacity), "{}", self.key);
        assert!(!def.shadow || resolved.shadow.is_some(), "{}", self.key);
        // Exercise deferred CPU projections too. Never retain an Arc outside this sample.
        let pixels = frame.rgba();
        assert!(
            !pixels.is_empty() && pixels.len() == frame.width as usize * frame.height as usize * 4,
            "{}",
            self.key
        );
        self.resolved += 1;
        if resolved.opacity == 0.0 || !pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0) {
            self.transparent += 1;
        }
        index
    }
}

struct Probe<'a> {
    cfg: &'a VisualConfig,
    assets: &'a mut VisualAssets,
    audit: &'a Audit<'a>,
    remaining: BTreeSet<String>,
    output: &'a mut String,
    count: u64,
}

impl Probe<'_> {
    fn begin(&self, subject: &str, slot: &str, action: &str) -> Strip {
        Strip {
            key: format!("{}\t{subject}\t{slot}\t{action}", self.audit.profile),
            ..Default::default()
        }
    }

    fn finish(&mut self, strip: Strip, route: &str, headings: u16, steps: u32) {
        assert!(
            self.remaining.remove(&strip.key),
            "unlisted or duplicate {}",
            strip.key
        );
        assert_eq!(
            strip.resolved + strip.absent,
            u64::from(headings) * u64::from(steps),
            "{}",
            strip.key
        );
        self.count += strip.resolved;
        writeln!(
            self.output,
            "{}\t{route}\t{headings}\t{steps}\t{}\t{}\t{}\t{}\t{:?}",
            strip.key,
            strip.resolved,
            strip.transparent,
            strip.clamps,
            strip.absent,
            strip.direct_only
        )
        .unwrap();
    }

    fn actors(&mut self) {
        let cfg = self.cfg;
        for (i, def) in cfg.defs.iter().enumerate() {
            let id = i as u32;
            let Some(def) = def.as_ref().filter(|_| self.assets.has_template(id)) else {
                continue;
            };
            let name = symbol(self.audit.symbols, RuleKind::Entity, id);
            let mut sources = BTreeSet::new();
            let layers = cfg.layers(id);
            let sync = layers.iter().any(|layer| layer.state.sync_body);
            self.part(id, name, "Body", def, None, sync.then_some(&mut sources));
            if let Some(alt) = &cfg.alternate_defs[i] {
                self.part(
                    id,
                    name,
                    "Alternate",
                    alt,
                    None,
                    sync.then_some(&mut sources),
                );
            }
            for (index, layer) in layers.iter().enumerate() {
                if layer.state.sync_body || !self.assets.has_layer(id, index) {
                    continue;
                }
                self.part(
                    id,
                    name,
                    &format!("Layer.{}", layer.name),
                    &layer.visual,
                    Some(index),
                    (sync && layer.state.replace_body).then_some(&mut sources),
                );
            }
            // The runtime indexes these layers from the selected body, including replacements.
            // A short bib has no sample at a body frame outside its own material.
            for (index, layer) in layers.iter().enumerate() {
                if !layer.state.sync_body || !self.assets.has_layer(id, index) {
                    continue;
                }
                let mut strip = self.begin(name, &format!("Layer.{}", layer.name), "Frame");
                for &frame in &sources {
                    if !self
                        .assets
                        .has_sync_frame(id, index, frame, layer.visual.shadow)
                    {
                        strip.absent += 1;
                        continue;
                    }
                    let result = self.assets.resolve_layer(
                        cfg,
                        &actor(id),
                        index,
                        VisualPose::Frame { index: frame },
                    );
                    strip.check(&layer.visual, frame, result);
                }
                self.finish(strip, "BodySync", 1, sources.len() as u32);
            }
        }
    }

    fn part(
        &mut self,
        id: u32,
        name: &str,
        slot: &str,
        def: &VisualDef,
        layer: Option<usize>,
        mut body: Option<&mut BTreeSet<u32>>,
    ) {
        // Only a primary SHP body may saturate. Derive its exact last frame
        // from the selected theater material, independently of pose selection.
        let last = if def.body_half {
            assert_eq!(slot, "Body");
            let total = self
                .assets
                .primary_shp_frame_count(id)
                .expect("mounted SHP body");
            assert!(total > 0);
            u32::try_from((total / 2).saturating_sub(1)).unwrap()
        } else {
            u32::MAX
        };
        let mut entity = actor(id);
        let symbols = self.audit.symbols;
        let turret = layer.is_some_and(|i| self.cfg.layers(id)[i].turret_facing);
        for (action, layout) in strips(def, symbols) {
            let mut strip = self.begin(name, slot, &action);
            let infantry = def
                .infantry
                .as_ref()
                .and_then(|seq| seq.action(&action).map(|i| (seq, i)));
            let warhead = action.strip_prefix("Death.").map(|name| {
                symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::Warhead && s.name == name)
                    .unwrap()
                    .id
            });
            let headings = if infantry.is_some() {
                32
            } else {
                layout.facings
            };
            for bank in 0..headings {
                // Hit each direction in the native 16-bit turn. Infantry has a 32-entry
                // indirection table even for a strip with eight or shared SHP banks.
                let turn = (u32::from(bank) * 65_536).div_ceil(u32::from(headings)) as u16;
                let facing = turn.wrapping_sub(layout.facing_offset);
                entity.facing = if turret { 0 } else { facing };
                entity.turret_facing = turret.then_some(facing);
                let sheet = match (&def.kind, infantry) {
                    (VisualKind::Vxl { .. }, _) => 0,
                    (_, Some((seq, _))) => u32::from(seq.facing_map[(usize::from(bank) + 8) % 32]),
                    _ => u32::from(bank),
                };
                for step in 0..layout.frames {
                    let elapsed_frames = u64::from(step) * u64::from(layout.ticks_per_frame);
                    let pose = match action.as_str() {
                        "Idle" => VisualPose::Idle { elapsed_frames },
                        "Moving" => VisualPose::Moving { elapsed_frames },
                        "Firing" => VisualPose::Firing { elapsed_frames },
                        "Death" => VisualPose::Death { elapsed_frames },
                        "Connectivity" => VisualPose::Connectivity { index: step },
                        _ if warhead.is_some() => VisualPose::DeathByWarhead {
                            warhead,
                            elapsed_frames,
                        },
                        _ => VisualPose::Action {
                            action: infantry.unwrap().1,
                            elapsed_frames,
                        },
                    };
                    let result = match layer {
                        Some(index) => self.assets.resolve_layer(self.cfg, &entity, index, pose),
                        None => self.assets.resolve_frame_variant_on_ramp(
                            self.cfg,
                            &entity,
                            pose,
                            None,
                            slot == "Alternate",
                        ),
                    };
                    let expected = layout.start + sheet * layout.facing_stride + step;
                    strip.clamps += u64::from(expected > last);
                    let index = strip.check(def, expected.min(last), result);
                    if let Some(set) = body.as_deref_mut() {
                        set.insert(index);
                    }
                }
            }
            self.finish(
                strip,
                if infantry.is_some() { "Action" } else { "Pose" },
                headings,
                layout.frames,
            );
        }
    }

    fn clips(&mut self) {
        let cfg = self.cfg;
        for (i, clip) in cfg.animations.clips.iter().enumerate() {
            let mut strip = self.begin("Animation", "Clip", &clip.name);
            let layout = clip.visual.idle;
            let mut visits = vec![None; layout.frames as usize];
            let seeds = if clip.cadence(None).2 > 0 { 8 } else { 1 };
            for seed in 0..seeds {
                for age in 0..clip.duration() {
                    let stage = clip.sample(age, seed, [0.; 3]).0;
                    assert!(
                        stage < u64::from(layout.frames),
                        "{} age={age} seed={seed}",
                        strip.key
                    );
                    visits[stage as usize].get_or_insert((age, seed));
                }
            }
            for (stage, visit) in visits.into_iter().enumerate() {
                let result = match visit {
                    Some((age, 0)) => self.assets.resolve_animation(cfg, i, age),
                    Some(_) => self.assets.animation_frame(cfg, i, stage as u64),
                    None => {
                        // A source can contain padding between the directional run and tail.
                        strip.direct_only.push(stage as u32);
                        self.assets.animation_frame(cfg, i, stage as u64)
                    }
                };
                strip.check(&clip.visual, layout.start + stage as u32, result);
            }
            self.finish(strip, "Clip", 1, layout.frames);
        }
    }

    fn terrain(&mut self) {
        let cfg = self.cfg;
        for (name, def) in &cfg.map_overlays {
            let mut strip = self.begin(name, "Overlay", "Idle");
            for data in 0..def.idle.frames {
                match self
                    .assets
                    .resolve_overlay_frames(cfg, name, data.try_into().unwrap())
                    .unwrap()
                {
                    Some(sprite) => {
                        strip.check(def, def.idle.start + data, Ok(sprite));
                    }
                    None if def.optional => strip.absent += 1,
                    None => panic!("{} data={data}", strip.key),
                }
            }
            self.finish(strip, "Overlay", 1, def.idle.frames);
        }
        for (name, range) in &cfg.smudge_catalog {
            for (depth, index) in range.clone().enumerate() {
                let def = &cfg.smudge_art[index];
                let mut strip = self.begin(name, &format!("Smudge.{depth}"), "Idle");
                match self.assets.resolve_mark(cfg, name, depth as u32).unwrap() {
                    Some(sprite) => {
                        strip.check(def, 0, Ok(sprite));
                    }
                    None if def.optional => strip.absent += 1,
                    None => panic!("{}", strip.key),
                }
                self.finish(strip, "Mark", 1, def.idle.frames);
            }
        }
    }

    fn resources(&mut self) {
        let cfg = self.cfg;
        let mut seen = BTreeSet::new();
        for (id, set) in cfg.resources.iter().enumerate() {
            let Some(set) = set else { continue };
            for ramp in 0..=4 {
                for x in 0..cfg.resource_art.len() {
                    let cell = [x as i32, 1];
                    let index = set.index(cell, ramp);
                    if !seen.insert(index) {
                        continue;
                    }
                    let def = &cfg.resource_art[index];
                    let mut strip =
                        self.begin(&def.template_name, &format!("Resource.{index}"), "Idle");
                    for step in 0..def.idle.frames {
                        let sprite = self
                            .assets
                            .resolve_resource_at(
                                cfg,
                                id as u32,
                                i64::from(step) + 1,
                                i64::from(def.idle.frames),
                                cell,
                                ramp,
                            )
                            .unwrap()
                            .unwrap_or_else(|| panic!("{} stage={step}", strip.key));
                        strip.check(def, def.idle.start + step, Ok(sprite));
                    }
                    self.finish(strip, "Resource", 1, def.idle.frames);
                }
            }
        }
        // Stand-alone voxel debris uses the same material table as resource artwork.
        for (index, def) in cfg.resource_art.iter().enumerate() {
            if seen.contains(&index) {
                continue;
            }
            let mut strip = self.begin(&def.template_name, &format!("Resource.{index}"), "Idle");
            assert!(matches!(def.kind, VisualKind::Vxl { .. }), "{}", strip.key);
            let layout = def.idle;
            for bank in 0..layout.facings {
                let turn = (u32::from(bank) * 65_536).div_ceil(u32::from(layout.facings)) as u16;
                for step in 0..layout.frames {
                    let result = self.assets.resolve_fragment(
                        cfg,
                        FragmentVoxel::Asset(index),
                        u64::from(step) * u64::from(layout.ticks_per_frame),
                        turn.wrapping_sub(layout.facing_offset),
                        Default::default(),
                    );
                    strip.check(def, layout.start + step, result);
                }
            }
            self.finish(strip, "Fragment", layout.facings, layout.frames);
        }
    }
}

fn actor(template_id: u32) -> Entity {
    Entity {
        handle: Handle(1),
        x: 0,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        identity: Identity::trusted(0),
        template_id,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    }
}

pub(super) fn check(
    audit: &Audit<'_>,
    cfg: &VisualConfig,
    assets: &mut VisualAssets,
    output: &mut String,
    profiles: &mut String,
) {
    let started = std::time::Instant::now();
    // Exactly one row per loaded strip. Event bindings and on-hit marks refer to
    // clips or smudges sampled separately. Do not multiply them by their users.
    let remaining = audit
        .rows
        .iter()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let profile = fields.next()?;
            let subject = fields.next()?;
            let slot = fields.next()?;
            let action = fields.next()?;
            let material = fields.next()?;
            (matches!(material, "Mounted" | "Clip") && slot != "GroundMark")
                .then(|| format!("{profile}\t{subject}\t{slot}\t{action}"))
        })
        .collect::<BTreeSet<_>>();
    let strips = remaining.len();
    let mut probe = Probe {
        cfg,
        assets,
        audit,
        remaining,
        output,
        count: 0,
    };
    probe.actors();
    probe.clips();
    probe.terrain();
    probe.resources();
    assert!(
        probe.remaining.is_empty(),
        "unprobed {:?}",
        probe.remaining.first()
    );
    let (frames, bytes) = probe.assets.frame_cache_usage();
    let limits = AssetLimits::default();
    assert!(frames <= limits.max_cached_frames && bytes <= limits.max_cached_bytes);
    let elapsed = started.elapsed().as_millis();
    writeln!(
        profiles,
        "{}\t{strips}\t{}\t{elapsed}\t{frames}\t{bytes}",
        audit.profile, probe.count
    )
    .unwrap();
    eprintln!(
        "animation samples {}: {strips} strips, {} synthetic poses in {elapsed} ms, {frames} cached frames ({bytes} bytes)",
        audit.profile, probe.count
    );
}
