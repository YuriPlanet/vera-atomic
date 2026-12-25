// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{path::Path, time::Instant};

use engine_assets::{ArchiveSource, AssetError, SharedBytes};

use crate::{
    presentation::{
        audio::{
            AudioConfig, AudioEvent,
            movement::MovementAudio,
            spatial::{self, Listener},
        },
        tag_edges::{self, TagEdges},
    },
    session::{SessionHost, audio_output::AudioPlayer},
};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{AudioTrigger, Cue, CueKind, Point},
};
use engine_schema::CounterId;
use engine_sim::{AbilityDiagnosticKind, Command, EntityId, ProductionDiagnosticKind, ScopeTarget};

use super::sidebar::LOCAL_HOUSE;

const UI_SEQUENCE: u32 = spatial::UNIT_PROMPT;
const CENTER: Point = Point { x: 0, y: 0, z: 0 };

struct NoArchives;

impl ArchiveSource for NoArchives {
    fn read(&self, _name: &str, _max: usize) -> Result<Option<SharedBytes>, AssetError> {
        Ok(None)
    }
}

pub(super) fn player(
    ini_path: Option<&Path>,
    assets: Option<&impl ArchiveSource>,
    config: &AudioConfig,
) -> AudioPlayer {
    let base = ini_path
        .and_then(Path::parent)
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    assets.map_or_else(
        || AudioPlayer::new(base, &NoArchives, config),
        |assets| AudioPlayer::new(base, assets, config),
    )
}

#[derive(Clone, Copy)]
struct Prompt {
    actor: Option<u64>,
    event: AudioEvent,
    template: Option<u32>,
    position: Point,
}

impl Prompt {
    fn for_entity(event: AudioEvent, entity: &Entity) -> Self {
        Self {
            event,
            actor: Some(entity.handle.0),
            template: Some(entity.template_id),
            position: Point {
                x: entity.x,
                y: entity.y,
                z: entity.z,
            },
        }
    }

    fn global(event: AudioEvent) -> Self {
        Self {
            event,
            actor: None,
            template: None,
            position: CENTER,
        }
    }

    fn trigger(
        self,
        config: &AudioConfig,
        side: Option<u32>,
        frame: u64,
        offset: u32,
    ) -> Option<AudioTrigger> {
        config.trigger_for_side(
            self.event,
            self.template,
            side,
            frame,
            if self.template.is_none() {
                spatial::GLOBAL_PROMPT
            } else {
                UI_SEQUENCE + offset
            },
            self.position,
        )
    }
}

fn owned(frame: &RenderFramePacket, handle: Handle) -> Option<&Entity> {
    frame
        .entities
        .iter()
        .find(|entity| entity.handle == handle && entity.house == LOCAL_HOUSE.0)
}

#[derive(Default)]
pub(super) struct AudioFeedback {
    selection: Option<Handle>,
    order: Option<Prompt>,
    eva: Option<Prompt>,
    speaker: Option<u64>,
    low_power: bool,
    result: Option<engine_sim::HouseOutcome>,
    tag_edges: TagEdges,
    movement: MovementAudio,
}

impl AudioFeedback {
    pub(super) fn prime_initial(
        &mut self,
        config: &AudioConfig,
        frame: &RenderFramePacket,
        host: &SessionHost,
    ) {
        self.movement.prime(config, frame);
        self.result = host.sim().house_outcome(LOCAL_HOUSE);
        self.watch_tags(config, host, frame);
    }

    fn watch_tags(
        &mut self,
        config: &AudioConfig,
        host: &SessionHost,
        frame: &RenderFramePacket,
    ) -> Vec<tag_edges::TagEdge> {
        let has = |handle: Handle, tag| {
            EntityId::from_wire(handle.0).is_some_and(|id| {
                host.sim()
                    .has_tag(ScopeTarget::Entity(id), engine_schema::TagId(tag))
            })
        };
        self.tag_edges.observe(
            LOCAL_HOUSE.0,
            frame,
            config,
            |e| {
                // snapshot_for already enforced target visibility (including the
                // detector test). Only inspect a granted, still concealed enemy.
                let houses = host.houses();
                frame.observer == Some(LOCAL_HOUSE.0)
                    && houses
                        .get(e.house as usize)
                        .zip(houses.get(LOCAL_HOUSE.0 as usize))
                        .is_some_and(|(owner, local)| owner.alliance != local.alliance)
                    && host
                        .rules()
                        .templates()
                        .get(e.template_id as usize)
                        .and_then(|d| d.visibility_hidden_tag)
                        .is_some_and(|tag| has(e.handle, tag.0))
            },
            has,
        )
    }

    pub(super) fn selected(&mut self, handle: Option<Handle>) {
        self.selection = handle;
    }

    pub(super) fn submitted(
        &mut self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        command: &Command,
        rejected: bool,
    ) {
        match command {
            Command::Move { entities, .. }
            | Command::Patrol { entities, .. }
            | Command::Gather { entities, .. }
            | Command::Scatter { entities, .. }
                if !rejected =>
            {
                self.order = order_voice(frame, AudioEvent::Move, entities);
            }
            Command::Attack { entities, .. }
            | Command::AttackMove { entities, .. }
            | Command::ForceAttack { entities, .. }
                if !rejected =>
            {
                self.order = order_voice(frame, AudioEvent::Attack, entities);
            }
            Command::RequestAbility {
                caster: engine_sim::AbilityCaster::Entity(caster),
                ability,
                ..
            } => {
                let Some(caster) = owned(frame, Handle(caster.to_wire())) else {
                    return;
                };
                let Some(definition) = host.rules().abilities.get(ability.0 as usize) else {
                    return;
                };
                let insufficient = if definition.queue_manager.is_some() {
                    host.sim()
                        .production_diagnostics()
                        .iter()
                        .any(|item| item.kind == ProductionDiagnosticKind::InsufficientFunds)
                } else {
                    host.sim()
                        .ability_diagnostics()
                        .iter()
                        .any(|item| item.kind == AbilityDiagnosticKind::InsufficientFunds)
                };
                if rejected && insufficient {
                    self.eva = Some(Prompt::for_entity(AudioEvent::Funds, caster));
                } else if !rejected && definition.queue_manager.is_some() {
                    self.eva = Some(Prompt::for_entity(AudioEvent::Building, caster));
                }
            }
            _ => {}
        }
    }

    pub(super) fn triggers(
        &mut self,
        config: &AudioConfig,
        host: &SessionHost,
        previous: &RenderFramePacket,
        current: &RenderFramePacket,
        cues: &[Cue],
        _now: Instant,
    ) -> Vec<AudioTrigger> {
        let side = host
            .houses()
            .get(current.observer.unwrap_or(LOCAL_HOUSE.0) as usize)
            .map(|house| house.side);
        let selected = self
            .selection
            .take()
            .and_then(|handle| owned(current, handle));
        let voice = self
            .order
            .take()
            .or_else(|| selected.map(|entity| Prompt::for_entity(AudioEvent::Select, entity)));
        self.speaker = voice.and_then(|v| v.actor);
        let voice = voice.and_then(|prompt| prompt.trigger(config, side, current.frame, 0));
        let low_power = std::mem::replace(&mut self.low_power, low_power(config, host));
        let low_power =
            (!low_power && self.low_power).then_some(Prompt::global(AudioEvent::LowPower));
        let ready = cues.iter().find_map(|cue| match cue.kind {
            CueKind::UnitProduced { entity, .. } => owned(current, entity).and_then(|entity| {
                Prompt::for_entity(AudioEvent::Ready, entity).trigger(
                    config,
                    side,
                    current.frame,
                    2,
                )
            }),
            _ => None,
        });
        let alerts = cues.iter().filter_map(|cue| {
            let (t, event) = match cue.kind {
                CueKind::DamageApplied { template, hit, .. } if !hit.environmental => {
                    use super::display::{Alert, attack_class};
                    (
                        template,
                        match attack_class(host.rules(), template) {
                            Alert::Collector => AudioEvent::HarvesterUnderAttack,
                            Alert::Base => AudioEvent::BaseUnderAttack,
                            Alert::Combat => return None,
                        },
                    )
                }
                CueKind::EntityDestroyed {
                    template, ability, ..
                } => {
                    if let Some(t) = ability.and_then(|id| {
                        config.trigger_for_side(
                            AudioEvent::RemovedBy(id),
                            None,
                            side,
                            current.frame,
                            UI_SEQUENCE + 4,
                            CENTER,
                        )
                    }) {
                        return Some(t);
                    }
                    if !config.removals.accepts(&cue.kind) {
                        return None;
                    }
                    (template, AudioEvent::UnitLost)
                }
                _ => return None,
            };
            config.trigger_for_side(event, Some(t), side, current.frame, UI_SEQUENCE + 4, CENTER)
        });
        let edges = self.watch_tags(config, host, current);
        let result = host.sim().house_outcome(LOCAL_HOUSE);
        let old = std::mem::replace(&mut self.result, result);
        use engine_sim::HouseOutcome::*;
        let end = match (old, result) {
            (Some(Active), Some(Defeated)) => Some(AudioEvent::Defeat),
            (Some(Active), Some(Victorious)) => Some(AudioEvent::Victory),
            _ => None,
        };
        let mut triggers: Vec<_> = [
            voice,
            end.and_then(|event| Prompt::global(event).trigger(config, side, current.frame, 5)),
            self.eva
                .take()
                .and_then(|prompt| prompt.trigger(config, side, current.frame, 1)),
            ready,
            low_power.and_then(|prompt| prompt.trigger(config, side, current.frame, 3)),
        ]
        .into_iter()
        .flatten()
        .collect();
        triggers.extend(alerts);
        triggers.extend(tag_edges::audio_triggers(
            current.frame,
            &edges,
            config,
            side,
        ));
        triggers.extend(self.movement.observe(config, previous, current));
        triggers
    }
}

impl super::App {
    pub(super) fn refresh_audio_view(&mut self) -> Option<Listener> {
        let c = self.camera.as_ref()?;
        let rect = self
            .hud_layout()
            .map_or([0., 0., c.size[0], c.size[1]], |l| l.tactical);
        let view = Listener::new(c, rect, self.audio.as_ref()?.config())?;
        if let Some(player) = &mut self.audio_player {
            player.set_listener(view);
        }
        Some(view)
    }

    pub(super) fn play_audio(&mut self, cues: &[Cue], extra: &[AudioTrigger]) {
        let listener = self.refresh_audio_view();
        let Some(audio) = &mut self.audio else {
            return;
        };
        let reset = spatial::listener_changed(&self.previous_frame, &self.frame);
        if let Some(player) = &mut self.audio_player {
            player.follow_motion(audio.config(), &self.previous_frame, &self.frame);
        }
        if reset {
            audio.reset_observer();
            self.audio_feedback = AudioFeedback::default();
            self.audio_feedback
                .prime_initial(audio.config(), &self.frame, &self.session.host);
            return;
        }
        audio.playback(
            self.audio_player
                .as_ref()
                .is_some_and(AudioPlayer::eva_busy),
        );
        let mut prompts = extra.to_vec();
        if self.visuals.take_cheer_sound()
            && let Some(t) =
                Prompt::global(AudioEvent::Cheer).trigger(audio.config(), None, self.frame.frame, 0)
        {
            prompts.push(t);
        }
        if let Some(up) = self.canvas.take_credit_step()
            && let Some(t) = Prompt::global(if up {
                AudioEvent::CreditUp
            } else {
                AudioEvent::CreditDown
            })
            .trigger(audio.config(), None, self.frame.frame, 0)
        {
            prompts.push(t)
        }
        let admitted = audio.advance_in_view(&self.frame, cues, &prompts, listener);
        self.audio_started = self.audio_started.saturating_add(admitted.starts.len());
        self.audio_dropped = self.audio_dropped.saturating_add(admitted.dropped);
        if let Some(player) = &mut self.audio_player {
            player.submit_voice(
                &admitted,
                self.audio_feedback.speaker.map(|h| (UI_SEQUENCE, h)),
            );
        }
    }
}

fn order_voice(frame: &RenderFramePacket, event: AudioEvent, ids: &[EntityId]) -> Option<Prompt> {
    ids.iter()
        .find_map(|id| owned(frame, Handle(id.to_wire())))
        .map(|entity| Prompt::for_entity(event, entity))
}

fn low_power(config: &AudioConfig, host: &SessionHost) -> bool {
    let value = |counter| {
        host.sim()
            .counter(ScopeTarget::House(LOCAL_HOUSE), CounterId(counter))
    };
    config
        .power_counter()
        .and_then(value)
        .is_some_and(|supply| supply < config.power_demand_counter().and_then(value).unwrap_or(0))
}

#[cfg(test)]
mod observed_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an owned RA2/YR installation in VERA_ASSET_ROOT"]
    fn retail_owned_retail_audio_decodes_without_opening_a_device() {
        let dir = std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
        let source = crate::app::retail::open_audio_sources(Path::new(&dir)).unwrap();
        let symbols = engine_schema::compile_ini(
            "rules.ini",
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/skirmish-regression/rules.ini"
            )),
        )
        .unwrap()
        .symbols;
        let config = AudioConfig::compile(
            "audio.ini",
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/skirmish-regression/audio.ini"
            )),
            &symbols,
        )
        .unwrap();
        let player = AudioPlayer::new(Path::new("."), &source, &config);
        assert_eq!(player.decoded_count(), 29);
    }

    #[test]
    #[ignore = "requires an owned RA2/YR installation in VERA_ASSET_ROOT"]
    fn retail_sandbox_declared_audio_decodes_without_opening_a_device() {
        let dir = std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
        let source = crate::app::retail::open_audio_sources(Path::new(&dir)).unwrap();
        let scenario = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/yr-sandbox");
        let rules = crate::app::session::RuleLayerFile::read(&scenario.join("rules.ini")).unwrap();
        let compiled = crate::app::session::compile_demo_rules(Some(&rules)).unwrap();
        let text = crate::ini::read_bundle(&scenario.join("audio.ini"), 1024 * 1024).unwrap();
        let config = AudioConfig::compile("audio.ini", &text, &compiled.symbols).unwrap();
        let expected: usize = engine_schema::ini_text::lines(&text)
            .filter_map(|line| line.pair())
            .filter(|(key, _)| key.trim() == "Sounds")
            .map(|(_, value)| value.split_whitespace().count())
            .sum();
        assert!(expected > 0);
        let player = AudioPlayer::new(&scenario, &source, &config);
        assert_eq!(player.decoded_count(), expected);
    }

    fn pack_audio() -> (std::path::PathBuf, AudioConfig) {
        let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
        let sources = engine_schema::RuleSources::read(&pack.join("rules.ini")).unwrap();
        let compiled =
            engine_schema::compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
        let text = crate::ini::read_bundle(&pack.join("audio.ini"), 1024 * 1024).unwrap();
        let config = AudioConfig::compile("audio.ini", &text, &compiled.symbols).unwrap();
        (pack, config)
    }

    #[test]
    fn pack_routes_each_eva_prompt_and_template_for_all_sides() {
        let (_, config) = pack_audio();
        let mut unique = std::collections::BTreeSet::new();
        let mut templates = 0;
        for (&(event, template), &default) in &config.events {
            if !matches!(
                event,
                AudioEvent::Building
                    | AudioEvent::Ready
                    | AudioEvent::Funds
                    | AudioEvent::LowPower
                    | AudioEvent::HarvesterUnderAttack
                    | AudioEvent::UnitLost
                    | AudioEvent::RemovedBy(_)
                    | AudioEvent::TagEntered(_)
                    | AudioEvent::Victory
                    | AudioEvent::Defeat
                    | AudioEvent::BaseUnderAttack
            ) {
                continue;
            }
            let prompt = Prompt {
                actor: None,
                event,
                template,
                position: CENTER,
            };
            let sound = |side| prompt.trigger(&config, side, 1, 0).unwrap().sound;
            let other = sound(Some(5));
            assert_ne!(default, other);
            for side in 0..=8 {
                assert_eq!(sound(Some(side)), if side <= 4 { default } else { other });
            }
            assert_eq!(sound(None), default);
            assert_eq!(sound(Some(99)), default);
            let third = sound(Some(9));
            assert_ne!(third, default);
            assert_ne!(third, other);
            assert_eq!(sound(Some(10)), default);
            unique.extend([default, other, third]);
            if template.is_some() {
                assert_eq!(event, AudioEvent::Ready);
                assert_ne!(default, config.events[&(event, None)]);
                templates += 1;
            }
        }
        assert_eq!(templates, 51);
        assert_eq!(unique.len(), 45);
    }

    #[test]
    #[ignore = "requires an owned RA2/YR installation in VERA_ASSET_ROOT"]
    fn retail_skirmish_pack_audio_decodes_without_opening_a_device() {
        let dir = std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
        let source = crate::app::retail::open_audio_sources(Path::new(&dir)).unwrap();
        let (pack, config) = pack_audio();
        assert!(config.playlist.repeat);
        assert_eq!(config.playlist.tracks.len(), 4);
        let expected: usize = config.sounds.iter().map(|sound| sound.variants.len()).sum();
        assert!(expected > 0);
        let player = AudioPlayer::new(&pack, &source, &config);
        if player.decoded_count() != expected {
            for sound in &config.sounds {
                let mut isolated = config.clone();
                isolated.sounds = vec![sound.clone()];
                let actual = AudioPlayer::new(&pack, &source, &isolated).decoded_count();
                if actual != sound.variants.len() {
                    for variant in &sound.variants {
                        isolated.sounds[0].variants = vec![variant.clone()];
                        assert_eq!(
                            AudioPlayer::new(&pack, &source, &isolated).decoded_count(),
                            1,
                            "unavailable variant: {variant}"
                        );
                    }
                }
            }
        }
        assert_eq!(
            player.decoded_count(),
            expected,
            "every declared sound variant must decode"
        );
    }
}
