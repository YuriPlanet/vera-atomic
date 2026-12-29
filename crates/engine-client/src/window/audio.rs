// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;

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
use engine_sim::{
    AbilityDiagnosticKind, Command, CommandRejection, EntityId, ProductionDiagnosticKind,
    ScopeTarget,
};

use super::sidebar::LOCAL_HOUSE;

mod operations;
mod sources;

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
            if self.actor.is_none() {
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
        .find(|entity| entity.handle == handle && entity.identity.controlled_by(LOCAL_HOUSE.0))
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
    notice_frame: Option<u64>,
    sources: sources::SourceEdges,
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
        self.low_power = low_power(config, host) && operations::power_alert_allowed(config, host);
        self.notice_frame = Some(frame.frame);
        self.result = host.sim().house_outcome(LOCAL_HOUSE);
        self.watch_tags(config, host, frame);
        self.sources.observe(config, host, frame, &mut Vec::new());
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
            |e| super::display::sensed_contact(host, frame, e),
            has,
            |handle| {
                let id = EntityId::from_wire(handle.0)?;
                (host.sim().owner(id) == Some(LOCAL_HOUSE))
                    .then(|| host.sim().container_templates(id).count())
            },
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
        rejection: Option<CommandRejection>,
    ) {
        let rejected = rejection.is_some();
        match command {
            Command::SetRallyPoint {
                house,
                factories,
                target,
            } if *house == LOCAL_HOUSE && !rejected => {
                if let Some(actor) = factories.iter().find_map(|&id| {
                    (host.sim().factory_rally_point(id) == Some(*target)
                        && super::controls::rally::rally_offsets(host, id)
                            .next()
                            .is_some())
                    .then(|| owned(frame, Handle(id.to_wire())))?
                }) {
                    self.eva = Some(Prompt::for_entity(AudioEvent::RallyPoint, actor));
                }
            }
            Command::Gather {
                entities, target, ..
            } if !rejected => {
                self.order = order_voice(frame, AudioEvent::Gather, entities).map(|mut prompt| {
                    if let Some((depot, _)) = prompt
                        .actor
                        .and_then(EntityId::from_wire)
                        .and_then(|id| host.sim().route_delivery(id))
                        && host
                            .sim()
                            .position(depot)
                            .is_some_and(|p| Some(p.cell_floor()) == *target)
                    {
                        prompt.event = AudioEvent::Deliver;
                    }
                    prompt
                });
            }
            Command::Move { entities, .. }
            | Command::MoveOnSurface { entities, .. }
            | Command::AttackMove { entities, .. }
            | Command::Patrol { entities, .. }
            | Command::Scatter { entities, .. }
                if !rejected =>
            {
                self.order = order_voice(frame, AudioEvent::Move, entities);
            }
            Command::Attack { entities, .. } | Command::ForceAttack { entities, .. }
                if !rejected =>
            {
                self.order = order_voice(frame, AudioEvent::Attack, entities);
            }
            Command::SelectAbilityTarget {
                house,
                caster: engine_sim::AbilityCaster::Entity(id),
                cast,
                stage: 0,
                attempt,
                target,
            } if !rejected && *house == LOCAL_HOUSE => {
                if let Some(actor) = owned(frame, Handle(id.to_wire()))
                    && let Some(ability) =
                        sources::targeted_order(host, *id, *cast, Some((*attempt, *target)))
                {
                    self.order = Some(Prompt::for_entity(AudioEvent::Order(ability.0), actor));
                }
            }
            Command::RequestAbility {
                caster: engine_sim::AbilityCaster::Entity(caster),
                ..
            } => {
                let Some(caster) = owned(frame, Handle(caster.to_wire())) else {
                    return;
                };
                if matches!(
                    rejection,
                    Some(
                        CommandRejection::Production(ProductionDiagnosticKind::InsufficientFunds)
                            | CommandRejection::Ability(AbilityDiagnosticKind::InsufficientFunds)
                    )
                ) {
                    self.eva = Some(Prompt::for_entity(AudioEvent::Funds, caster));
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
        style: Option<&crate::visuals::TacticalStyle>,
    ) -> Vec<AudioTrigger> {
        if current.observer != Some(LOCAL_HOUSE.0) || spatial::listener_changed(previous, current) {
            *self = Self::default();
            return Vec::new();
        }
        let side = host
            .houses()
            .get(LOCAL_HOUSE.0 as usize)
            .map(|house| house.side);
        let selected = self.selection.take().and_then(|handle| {
            current.entities.iter().find(|entity| {
                entity.handle == handle && entity.identity.known_house() == Some(LOCAL_HOUSE.0)
            })
        });
        let voice = self
            .order
            .take()
            .map(|p| p.order_response(config, host, cues))
            .filter(|p| config.event_binding(p.event, p.template).is_some())
            .or_else(|| self.sources.admitted_voice(config, host, previous, current))
            .or_else(|| {
                selected.map(|entity| {
                    let event = if entity.identity.controlled_by(LOCAL_HOUSE.0) {
                        AudioEvent::Select
                    } else {
                        AudioEvent::SelectDisabled
                    };
                    Prompt::for_entity(event, entity)
                })
            });
        self.speaker = voice.and_then(|v| v.actor);
        let voice = voice.and_then(|prompt| prompt.trigger(config, side, current.frame, 0));
        // An interrupted warning stays acknowledged until the grid recovers.
        let warned = self.low_power;
        self.low_power =
            low_power(config, host) && (warned || operations::power_alert_allowed(config, host));
        let low_power =
            (!warned && self.low_power && !operations::manual_switch(config, host, current))
                .then_some(Prompt::global(AudioEvent::LowPower));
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
        let mut alarm = false;
        let mut removed = operations::LocalRemovals::default();
        let alerts = cues.iter().filter_map(|cue| {
            let (t, event) = match cue.kind {
                CueKind::DamageApplied { template, hit, .. }
                    if hit.alerts_owner || hit.alerts_ally =>
                {
                    use super::display::{Alert, attack_class};
                    (
                        template,
                        match attack_class(
                            host.rules(),
                            template,
                            hit.alerts_ally && !hit.alerts_owner,
                            style,
                        )? {
                            Alert::Collector => AudioEvent::HarvesterUnderAttack,
                            Alert::Base => {
                                alarm = true;
                                AudioEvent::BaseUnderAttack
                            }
                            Alert::AlliedBase => {
                                alarm = true;
                                AudioEvent::AlliedBaseUnderAttack
                            }
                            Alert::Detected | Alert::Notice(_) => return None,
                            Alert::Combat => {
                                let event = if config.alert_use_attack
                                    && !config
                                        .events
                                        .contains_key(&(AudioEvent::CombatAlert, Some(template)))
                                    && config
                                        .events
                                        .contains_key(&(AudioEvent::Attack, Some(template)))
                                {
                                    AudioEvent::Attack
                                } else {
                                    AudioEvent::CombatAlert
                                };
                                return config.trigger_for_side(
                                    event,
                                    Some(template),
                                    side,
                                    current.frame,
                                    spatial::GLOBAL_PROMPT,
                                    CENTER,
                                );
                            }
                        },
                    )
                }
                CueKind::EntityDestroyed {
                    entity,
                    template,
                    ability,
                    pose,
                    ..
                } => {
                    if !removed.owned(previous, entity) {
                        return None;
                    }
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
                    if pose.is_none()
                        || !config.removals.accepts(&cue.kind)
                        || !operations::reports_loss(config, host, template)
                    {
                        return None;
                    }
                    (template, AudioEvent::UnitLost)
                }
                _ => return None,
            };
            config.trigger_for_side(event, Some(t), side, current.frame, UI_SEQUENCE + 4, CENTER)
        });
        let mut edges = self.watch_tags(config, host, current);
        let announcements = self.sources.observe(config, host, current, &mut edges);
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
        if alarm {
            triggers.extend(Prompt::global(AudioEvent::BaseAlarm).trigger(
                config,
                side,
                current.frame,
                4,
            ));
        }
        triggers.extend(
            announcements
                .into_iter()
                .filter_map(|p| p.trigger(config, side, current.frame, 0)),
        );
        triggers.extend(tag_edges::audio_triggers(
            current.frame,
            &edges,
            config,
            side,
        ));
        if current.frame == host.sim().frame()
            && self.notice_frame.replace(current.frame) != Some(current.frame)
        {
            for (index, (tag, template, point)) in
                super::display::notices(host, current).enumerate()
            {
                triggers.extend(config.trigger_for_side(
                    AudioEvent::Notice(tag),
                    Some(template),
                    side,
                    current.frame,
                    index as u32,
                    point,
                ));
            }
        }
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
            player.follow_motion(
                audio.config(),
                &self.previous_frame,
                &self.frame,
                |handle| {
                    self.session
                        .host
                        .observed_sustain(self.frame.frame, self.frame.observer, handle)
                        .is_some()
                },
            );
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
    let (Some(supply), Some(demand)) = (config.power_counter(), config.power_demand_counter())
    else {
        return false;
    };
    crate::sidebar::power_meter::supply_demand(
        CounterId(supply),
        CounterId(demand),
        config.power_offline_counter().map(CounterId),
        |counter| host.sim().counter(ScopeTarget::House(LOCAL_HOUSE), counter),
    )
    .is_some_and(|(supply, demand)| supply < demand)
}

#[cfg(test)]
mod alerts_tests;
#[cfg(test)]
mod observed_tests;
#[cfg(test)]
mod operations_tests;
#[cfg(test)]
mod pack_tests;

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

    pub(super) fn pack_audio() -> (std::path::PathBuf, AudioConfig, engine_schema::Compilation) {
        pack_audio_with(None)
    }

    pub(super) fn pack_audio_with(
        overlay: Option<engine_schema::IniLayer<'_>>,
    ) -> (std::path::PathBuf, AudioConfig, engine_schema::Compilation) {
        let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
        let sources = engine_schema::RuleSources::read(&pack.join("rules.ini")).unwrap();
        let compiled =
            engine_schema::compile_layers(&sources.layers().chain(overlay).collect::<Vec<_>>())
                .unwrap();
        let text = crate::ini::read_bundle(&pack.join("audio.ini"), 1024 * 1024).unwrap();
        let config =
            AudioConfig::compile_bound("audio.ini", &text, &compiled.symbols, &compiled.rules)
                .unwrap();
        (pack, config, compiled)
    }

    #[test]
    fn pack_routes_each_eva_prompt_and_template_for_all_sides() {
        let (_, config, compiled) = pack_audio();
        let acquired = AudioEvent::Notice(compiled.symbols.tag("Economy_SiteAcquired").unwrap().0);
        let mut unique = std::collections::BTreeSet::new();
        let mut templates = 0;
        let mut service = Vec::new();
        for (&(event, template), &default) in &config.events {
            if matches!(event, AudioEvent::Notice(_)) && (event != acquired || template.is_none()) {
                continue; // Intelligence, orders and service notices have dedicated tests.
            }
            if config.sounds[default as usize].channel
                != crate::presentation::audio::AudioChannel::Eva
                || !matches!(
                    event,
                    AudioEvent::Building
                        | AudioEvent::Training
                        | AudioEvent::OnHold
                        | AudioEvent::Canceled
                        | AudioEvent::UnableToComply
                        | AudioEvent::Ready
                        | AudioEvent::Funds
                        | AudioEvent::LowPower
                        | AudioEvent::HarvesterUnderAttack
                        | AudioEvent::UnitLost
                        | AudioEvent::RemovedBy(_)
                        | AudioEvent::TagEntered(_)
                        | AudioEvent::OwnershipGained
                        | AudioEvent::Notice(_)
                        | AudioEvent::Activated(_)
                        | AudioEvent::AlliedBaseUnderAttack
                        | AudioEvent::Broadcast(_)
                        | AudioEvent::Discovered
                        | AudioEvent::ConditionEntered(_)
                        | AudioEvent::CounterPositive(_)
                        | AudioEvent::Victory
                        | AudioEvent::Defeat
                        | AudioEvent::BaseUnderAttack
                )
            {
                continue;
            }
            let prompt = Prompt {
                actor: None,
                event,
                template,
                position: CENTER,
            };
            let sound = |side| prompt.trigger(&config, side, 1, 0).unwrap().sound;
            if config.sounds[default as usize].asset == "spsyread" {
                assert!(matches!(event, AudioEvent::CounterPositive(_)));
                assert!((0..=9).all(|side| sound(Some(side)) == default));
                continue;
            }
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
            if matches!(
                event,
                AudioEvent::OwnershipGained
                    | AudioEvent::Notice(_)
                    | AudioEvent::Activated(_)
                    | AudioEvent::CounterPositive(_)
            ) {
                assert_eq!(
                    template.is_some(),
                    matches!(event, AudioEvent::OwnershipGained | AudioEvent::Notice(_))
                );
                service.push(
                    [default, other, third].map(|id| config.sounds[id as usize].asset.as_str()),
                );
            } else if event == AudioEvent::Discovered {
                assert!(template.is_some());
            } else if template.is_some() {
                assert_eq!(event, AudioEvent::Ready);
                assert_ne!(default, config.events[&(event, None)]);
                templates += 1;
            }
        }
        assert_eq!(templates, 51);
        service.sort_unstable();
        assert_eq!(
            service,
            [
                ["ceva105", "csof105", "cyur105"],
                ["ceva121", "csof121", "cyur121"],
                ["ceva133", "csof133", "cyur133"],
                // The two authored hospital types share one voice.
                ["ceva134", "csof134", "cyur134"],
                ["ceva134", "csof134", "cyur134"],
                ["ceva135", "csof135", "cyur135"],
                ["ceva136", "csof136", "cyur136"],
                ["ceva137", "csof137", "cyur137"],
                ["ceva138", "csof138", "cyur138"],
                ["ceva139", "csof139", "cyur139"],
                ["ceva142", "csof142", "cyur142"],
                ["ceva150", "csof150", "cyur151"],
                ["ceva153", "csof153", "cyur153"]
            ]
        );
        service.dedup();
        assert_eq!(unique.len(), 108 + service.len() * 3);
    }

    #[test]
    #[ignore = "requires an owned RA2/YR installation in VERA_ASSET_ROOT"]
    fn retail_skirmish_pack_audio_decodes_without_opening_a_device() {
        let dir = std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
        let mut source = crate::app::retail::open_visual_sources(Path::new(&dir)).unwrap();
        let (pack, config, _) = pack_audio();
        source.mount_pack(&pack).unwrap();
        assert!(config.playlist.repeat);
        assert_eq!(config.playlist.tracks.len(), 4);
        let expected: usize = config.sounds.iter().map(|sound| sound.variants.len()).sum();
        assert!(expected > 0);
        let start = std::time::Instant::now();
        let player = AudioPlayer::new(&pack, &source, &config);
        let after = source.archive_usage();
        eprintln!(
            "mounted audio decode={:?}, archives={after:?}",
            start.elapsed()
        );
        let (used, missing) = player.decoded_usage(&config);
        eprintln!(
            "pack audio: {} sounds, {} playable variants, {} decoded bytes excluding music",
            config.sounds.len(),
            player.decoded_count(),
            used
        );
        assert!(
            missing.is_empty(),
            "unavailable variants (missing or beyond budget): {missing:?}"
        );
        assert_eq!(
            player.decoded_count(),
            expected,
            "every declared sound variant must decode"
        );
        for name in [
            "cyur137", "iensata", "genter1a", "gexit1a", "vfloat1a", "uplace", "vsladepa",
        ] {
            let (sound, variant) = config
                .sounds
                .iter()
                .enumerate()
                .find_map(|(index, s)| {
                    s.variants
                        .iter()
                        .position(|asset| asset == name)
                        .map(|v| (index, v))
                })
                .unwrap();
            let clip = player.decoded_variant(sound, variant).unwrap();
            let peak = clip.samples.iter().map(|v| v.unsigned_abs()).max().unwrap();
            assert!(peak > 0, "silent sample {name}");
            eprintln!("PCM {name} samples={} peak={peak}", clip.samples.len());
        }
        assert_eq!(source.archive_usage(), after);
    }
}
