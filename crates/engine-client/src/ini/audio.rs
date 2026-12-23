// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{IniError, Section, diagnostic, sections};
use crate::presentation::{
    AudioKey,
    audio::{AudioChannel, AudioConfig, AudioControl, AudioEvent, AudioPriority, AudioSound},
};
use engine_schema::Symbols;
use std::{collections::BTreeMap, ops::RangeInclusive};

mod bindings;

const MAX_SOUNDS: usize = 1024;
const MAX_TRACKS: usize = 256;
const MAX_SECTIONS: usize = 4096;

struct Reader<'a> {
    source: &'a str,
    section: Section,
}

impl Reader<'_> {
    fn error(&self, line: usize, message: impl Into<String>) -> IniError {
        diagnostic(self.source, &self.section.name, line, message)
    }

    fn text(&mut self, key: &str) -> Result<(usize, String), IniError> {
        let (line, value) = self
            .section
            .fields
            .remove(key)
            .ok_or_else(|| self.error(self.section.line, format!("{key} is required")))?;
        if value.is_empty() {
            return Err(self.error(line, format!("{key} must name a value")));
        }
        Ok((line, value))
    }

    fn number(
        &mut self,
        key: &str,
        default: Option<u16>,
        range: RangeInclusive<u16>,
    ) -> Result<u16, IniError> {
        let Some((line, text)) = self.section.fields.remove(key) else {
            return default
                .ok_or_else(|| self.error(self.section.line, format!("{key} is required")));
        };
        text.parse()
            .ok()
            .filter(|value| range.contains(value))
            .ok_or_else(|| {
                self.error(
                    line,
                    format!("{key} must be in {}..={}", range.start(), range.end()),
                )
            })
    }

    fn choice<T: Copy>(
        &mut self,
        key: &str,
        default: T,
        choices: &[(&str, T)],
    ) -> Result<T, IniError> {
        let Some((line, text)) = self.section.fields.remove(key) else {
            return Ok(default);
        };
        choices
            .iter()
            .find_map(|&(name, value)| (text == name).then_some(value))
            .ok_or_else(|| self.error(line, format!("invalid {key}")))
    }

    fn finish(self) -> Result<(), IniError> {
        if let Some((key, (line, _))) = self
            .section
            .fields
            .iter()
            .min_by_key(|(_, (line, _))| *line)
        {
            return Err(self.error(*line, format!("unknown field {key}")));
        }
        Ok(())
    }
}

impl AudioConfig {
    /// Compile named audio bindings against the current scenario's rule symbols.
    pub fn compile(source: &str, text: &str, symbols: &Symbols) -> Result<Self, IniError> {
        if text.len() > Self::MAX_BYTES {
            return Err(diagnostic(source, "", 0, "audio INI exceeds size limit"));
        }
        let mut config = Self::default();
        let mut definitions = BTreeMap::new();
        let mut cues = Vec::new();
        let mut events = Vec::new();
        let mut animations = Vec::new();
        let mut startup_music = None;
        let mut playlist = None;
        let mut all_sections = sections(source, text, MAX_SECTIONS)?;
        all_sections.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        for section in all_sections {
            let name = section.name.clone();
            let mut reader = Reader { source, section };
            if name == "Audio" {
                config.removals = crate::presentation::RemovalFilter::parse(
                    &mut reader.section.fields,
                    source,
                    &name,
                    symbols,
                )?;
                startup_music = reader.section.fields.remove("StartupMusic");
                config.spatial_range =
                    reader.number("SpatialRange", Some(config.spatial_range), 1..=1024)?;
                config.pan_limit = reader.number("PanLimit", Some(config.pan_limit), 0..=99)?;
                config.effect_limit = reader.number("Limit", Some(config.effect_limit), 1..=256)?;
                config.sample_cache_mib =
                    reader.number("SampleCacheMiB", Some(config.sample_cache_mib), 1..=128)?;
                config.eva_queue = reader.number("EVAQueue", Some(config.eva_queue), 0..=64)?;
                if let Some((line, name)) = reader.section.fields.remove("PowerCounter") {
                    config.power_counter = Some(
                        symbols
                            .counter(&name)
                            .ok_or_else(|| reader.error(line, "unknown power counter"))?
                            .0,
                    );
                }
                if let Some((line, name)) = reader.section.fields.remove("PowerDemandCounter") {
                    config.power_demand_counter = Some(
                        symbols
                            .counter(&name)
                            .ok_or_else(|| reader.error(line, "unknown power demand counter"))?
                            .0,
                    );
                }
            } else if name == "MusicPlaylist" {
                playlist = Some(reader);
                continue;
            } else if let Some(sound) = name.strip_prefix("Sound:") {
                if sound.is_empty() || sound.contains(':') || config.sounds.len() == MAX_SOUNDS {
                    return Err(reader.error(
                        reader.section.line,
                        "invalid sound name or sound limit exceeded",
                    ));
                }
                let definition = read_sound(&mut reader)?;
                definitions.insert(sound.to_owned(), config.sounds.len() as u32);
                config.sounds.push(definition);
            } else if name.starts_with("Event:") {
                events.push(reader);
                continue;
            } else if name.starts_with("Cue:") {
                cues.push(reader);
                continue;
            } else if name.starts_with("AnimationSound:") {
                animations.push(reader);
                continue;
            } else {
                return Err(reader.error(reader.section.line, "unknown audio section"));
            }
            reader.finish()?;
        }

        config.playlist =
            bindings::playlist(source, startup_music, playlist, &definitions, &config)?;
        for mut reader in cues {
            let name = &reader.section.name["Cue:".len()..];
            let key = cue_key(name, symbols).ok_or_else(|| {
                reader.error(reader.section.line, "unknown cue kind or rule symbol")
            })?;
            let (line, sound) = reader.text("Sound")?;
            let id = definitions
                .get(&sound)
                .copied()
                .ok_or_else(|| reader.error(line, format!("unknown sound {sound}")))?;
            if config.rules.insert(key, id).is_some() {
                return Err(reader.error(reader.section.line, "duplicate audio cue binding"));
            }
            reader.finish()?;
        }
        for mut reader in events {
            let name = &reader.section.name["Event:".len()..];
            let (kind, mut subject) = name
                .split_once(':')
                .map_or((name, None), |(a, b)| (a, Some(b)));
            let event = match kind {
                "Select" => AudioEvent::Select,
                "Move" => AudioEvent::Move,
                "MoveLoop" => AudioEvent::MoveLoop,
                "Ambient" => AudioEvent::Ambient,
                "MoveStart" => AudioEvent::MoveStart,
                "Attack" => AudioEvent::Attack,
                "Building" => AudioEvent::Building,
                "Ready" => AudioEvent::Ready,
                "Funds" => AudioEvent::Funds,
                "LowPower" => AudioEvent::LowPower,
                "HarvesterUnderAttack" => AudioEvent::HarvesterUnderAttack,
                "Cheer" => AudioEvent::Cheer,
                "CreditUp" => AudioEvent::CreditUp,
                "CreditDown" => AudioEvent::CreditDown,
                "UnitLost" => AudioEvent::UnitLost,
                "BaseUnderAttack" => AudioEvent::BaseUnderAttack,
                "Cloak" => AudioEvent::Cloak,
                "Decloak" => AudioEvent::Decloak,
                "Victory" => AudioEvent::Victory,
                "Defeat" => AudioEvent::Defeat,
                "Detected" => AudioEvent::Detected,
                "RemovedBy" => {
                    let id = subject
                        .take()
                        .and_then(|s| symbols.ability(s))
                        .ok_or_else(|| {
                            reader.error(reader.section.line, "RemovedBy requires an ability")
                        })?;
                    AudioEvent::RemovedBy(id.0)
                }
                "TagEntered" => {
                    let id = subject.take().and_then(|s| symbols.tag(s)).ok_or_else(|| {
                        reader.error(reader.section.line, "TagEntered requires a tag")
                    })?;
                    if config.watched_tags.len() >= u64::BITS as usize {
                        return Err(reader
                            .error(reader.section.line, "at most 64 owner tags can be watched"));
                    }
                    config.watched_tags.push(id.0);
                    AudioEvent::TagEntered(id.0)
                }
                _ => return Err(reader.error(reader.section.line, "unknown audio event")),
            };
            let template = match subject {
                Some(name) => Some(
                    symbols
                        .template(name)
                        .ok_or_else(|| reader.error(reader.section.line, "unknown event template"))?
                        .0,
                ),
                None => None,
            };
            if matches!(
                event,
                AudioEvent::MoveStart | AudioEvent::MoveLoop | AudioEvent::Ambient
            ) && template.is_none()
            {
                return Err(
                    reader.error(reader.section.line, "MoveStart requires an entity template")
                );
            }
            if matches!(
                event,
                AudioEvent::Cheer | AudioEvent::Victory | AudioEvent::Defeat
            ) && template.is_some()
            {
                return Err(reader.error(reader.section.line, "this is a house-wide event"));
            }
            if matches!(event, AudioEvent::Cloak | AudioEvent::Decloak) {
                let template = template.ok_or_else(|| {
                    reader.error(reader.section.line, "tag edge requires an entity template")
                })?;
                let (line, name) = reader.text("Tag")?;
                let tag = symbols
                    .tag(&name)
                    .ok_or_else(|| reader.error(line, "unknown event tag"))?;
                config.tag_edges.insert((template, event), tag.0);
            }
            let (line, sound) = reader.text("Sound")?;
            let id = definitions
                .get(&sound)
                .copied()
                .ok_or_else(|| reader.error(line, format!("unknown sound {sound}")))?;
            let sound = &config.sounds[id as usize];
            if matches!(
                event,
                AudioEvent::Victory
                    | AudioEvent::Defeat
                    | AudioEvent::RemovedBy(_)
                    | AudioEvent::TagEntered(_)
                    | AudioEvent::Detected
            ) && sound.channel != AudioChannel::Eva
            {
                return Err(reader.error(line, "observer announcements require Channel=EVA"));
            }
            if matches!(event, AudioEvent::Ambient | AudioEvent::MoveLoop)
                && (!matches!(sound.control, AudioControl::Loop(..))
                    || sound.channel != AudioChannel::Effect)
            {
                return Err(reader.error(
                    line,
                    "continuous events require Control=loop and Channel=Effect",
                ));
            }
            if event == AudioEvent::MoveStart
                && config.sounds[id as usize].channel != AudioChannel::Effect
            {
                return Err(reader.error(line, "MoveStart requires an Effect sound"));
            }
            let voices = bindings::side_voices(&mut reader, &definitions, &config, id, event)?;
            if !voices.is_empty() {
                config.side_voices.insert((event, template), voices);
            }
            if config.events.insert((event, template), id).is_some() {
                return Err(reader.error(reader.section.line, "duplicate audio event binding"));
            }
            reader.finish()?;
        }
        for mut reader in animations {
            let name = reader.section.name["AnimationSound:".len()..].to_owned();
            if name.is_empty() || name.contains(':') {
                return Err(reader.error(reader.section.line, "invalid animation sound name"));
            }
            let mut sound = |key: &str| -> Result<Option<u32>, IniError> {
                reader
                    .section
                    .fields
                    .remove(key)
                    .map(|(line, name)| {
                        definitions.get(&name).copied().ok_or_else(|| {
                            diagnostic(
                                source,
                                &reader.section.name,
                                line,
                                format!("unknown sound {name}"),
                            )
                        })
                    })
                    .transpose()
            };
            let start = sound("Start")?;
            let stop = sound("Stop")?;
            if start.is_none() && stop.is_none() {
                return Err(reader.error(
                    reader.section.line,
                    "animation sound requires Start or Stop",
                ));
            }
            config.animation_sounds.insert(name, (start, stop));
            reader.finish()?;
        }
        config.watched_tags.sort_unstable();
        Ok(config)
    }
}

fn read_sound(reader: &mut Reader<'_>) -> Result<AudioSound, IniError> {
    use AudioPriority::{Critical, High, Low, Lowest, Normal};
    let asset = reader.section.fields.remove("Asset");
    let sounds = reader.section.fields.remove("Sounds");
    let names = match (asset, sounds) {
        (Some((_, asset)), None) if !asset.is_empty() => vec![asset],
        (None, Some((line, sounds))) => {
            let names: Vec<_> = sounds
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|part| !part.is_empty())
                .map(|name| name.strip_prefix('$').unwrap_or(name).to_owned())
                .collect();
            if names.is_empty()
                || names.len() > 64
                || names
                    .iter()
                    .any(|name| name.is_empty() || name.starts_with('$'))
            {
                return Err(reader.error(line, "Sounds must contain 1..=64 asset names"));
            }
            names
        }
        _ => {
            return Err(reader.error(
                reader.section.line,
                "specify exactly one of Asset or Sounds",
            ));
        }
    };
    let control = reader.choice(
        "Control",
        AudioControl::Random,
        &[
            ("random", AudioControl::Random),
            ("all", AudioControl::All),
            ("radio", AudioControl::Radio(0, 0)),
            ("loop", AudioControl::Loop(0, 0)),
        ],
    )?;
    let control = if matches!(control, AudioControl::Loop(..) | AudioControl::Radio(..)) {
        let min = if matches!(control, AudioControl::Loop(..)) {
            0
        } else {
            1
        };
        let attack = reader.number("Attack", None, min..=62)?;
        let decay = reader.number("Decay", None, min..=62)?;
        if usize::from(attack + decay) >= names.len() {
            return Err(reader.error(reader.section.line, "missing sustain variants"));
        }
        if matches!(control, AudioControl::Loop(..)) {
            AudioControl::Loop(attack as u8, decay as u8)
        } else {
            AudioControl::Radio(attack as u8, decay as u8)
        }
    } else {
        control
    };
    use crate::presentation::audio::{Policy, SourceMode, SourceVisibility};
    let channel = reader.choice(
        "Channel",
        AudioChannel::Effect,
        &[
            ("Effect", AudioChannel::Effect),
            ("EVA", AudioChannel::Eva),
            ("Music", AudioChannel::Music),
        ],
    )?;
    let visibility = if channel == AudioChannel::Effect {
        reader.choice(
            "Visibility",
            SourceVisibility::Visible,
            &[
                ("Visible", SourceVisibility::Visible),
                ("Explored", SourceVisibility::Explored),
            ],
        )?
    } else {
        SourceVisibility::Visible
    };
    let pan = reader.number("PanLimit", Some(101), 0..=100)?;
    Ok(AudioSound {
        volume: reader.number("Volume", Some(100), 0..=100)?,
        spatial: Policy {
            visibility,
            mode: reader.choice(
                "Source",
                SourceMode::Screen,
                &[
                    ("Screen", SourceMode::Screen),
                    ("Local", SourceMode::Local),
                    ("Global", SourceMode::Global),
                ],
            )?,
            range: reader.number("Range", Some(0), 0..=512)?,
            min_volume: reader.number("MinVolume", Some(0), 0..=100)?,
            pan: (pan != 101).then_some(pan),
        },
        asset: names[0].clone(),
        variants: names,
        control,
        channel,
        duration: reader.number("Duration", None, 1..=u16::MAX)?,
        limit: reader.number("Limit", Some(1), 1..=256)?,
        cooldown: reader.number("Cooldown", Some(0), 0..=u16::MAX)?,
        priority: reader.choice(
            "Priority",
            Normal,
            &[
                ("Lowest", Lowest),
                ("Low", Low),
                ("Normal", Normal),
                ("High", High),
                ("Critical", Critical),
            ],
        )?,
        dedup: reader.choice("Dedup", false, &[("yes", true), ("no", false)])?,
    })
}

fn cue_key(name: &str, symbols: &Symbols) -> Option<AudioKey> {
    let (kind, subject) = name.split_once(':')?;
    if kind == "Assist" {
        return symbols.ability(subject).map(|id| AudioKey::Assist(id.0));
    }
    if kind == "Charge" {
        return symbols.ability(subject).map(|id| AudioKey::Charge(id.0));
    }
    if kind == "Weapon" {
        return symbols.ability(subject).map(|id| AudioKey::Weapon(id.0));
    }
    let id = symbols.template(subject)?.0;
    Some(match kind {
        "ProjectileLaunch" => AudioKey::ProjectileLaunch(id),
        "ProjectileArrival" => AudioKey::ProjectileArrival(id),
        "EntityDestroyed" => AudioKey::EntityDestroyed(id),
        "DamageApplied" => AudioKey::DamageApplied(id),
        "Emitted" => AudioKey::Emitted(id),
        "UnitProduced" => AudioKey::UnitProduced(id),
        "BlueprintPlaced" => AudioKey::BlueprintPlaced(id),
        "Transformed" => AudioKey::Transformed(id),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presentation::{Handoff, audio::AudioScheduler};
    use engine_render_proto::{
        Handle, Layer,
        fx::{Cue, CueFrame, CueKind, Point, Pose},
    };
    use engine_schema::compile_ini;

    const AUDIO: &str = include_str!("../../tests/fixtures/skirmish-regression/audio.ini");
    const RULES: &str = include_str!("../../tests/fixtures/skirmish-regression/rules.ini");

    #[test]
    fn startup_music_resolves_and_requires_a_music_channel() {
        let symbols = compile_ini("rules.ini", "").unwrap().symbols;
        let config = AudioConfig::compile("audio.ini", "[Audio]\nStartupMusic=Theme\n[Sound:Theme]\nAsset=theme.aud\nChannel=Music\nDuration=1\n", &symbols).unwrap();
        assert_eq!(config.playlist.tracks, [0]);
        assert!(!config.playlist.repeat);
        assert!(
            AudioConfig::compile(
                "audio.ini",
                "[Audio]\nStartupMusic=Theme\n[Sound:Theme]\nAsset=theme.aud\nDuration=1\n",
                &symbols
            )
            .is_err()
        );
        assert!(
            AudioConfig::compile("audio.ini", "[Audio]\nStartupMusic=Missing\n", &symbols).is_err()
        );
    }

    #[test]
    fn authored_tag_edges_drive_audio_without_replaying_unseen_history() {
        use crate::presentation::tag_edges::{TagEdges, audio_triggers};
        use engine_render_proto::{Entity, RenderFramePacket};
        let symbols = compile_ini(
            "rules.ini",
            "[Tag:Entering]\n[Tag:Leaving]\n[Entity:Unit]\n",
        )
        .unwrap()
        .symbols;
        let text = "[Sound:In]\nAsset=in\nDuration=1\n[Sound:Out]\nAsset=out\nDuration=1\n[Event:Cloak:Unit]\nTag=Entering\nSound=In\n[Event:Decloak:Unit]\nTag=Leaving\nSound=Out\n";
        let config = AudioConfig::compile("audio.ini", text, &symbols).unwrap();
        let mut frame = RenderFramePacket::default();
        frame.entities.push(Entity {
            handle: Handle(1),
            x: 1,
            y: 2,
            z: 3,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            house: 0,
            template_id: symbols.template("Unit").unwrap().0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        });
        let entering = symbols.tag("Entering").unwrap().0;
        let leaving = symbols.tag("Leaving").unwrap().0;
        let mut tracker = TagEdges::default();
        assert!(
            tracker
                .observe(0, &frame, &config, |_| false, |_, _| false)
                .is_empty()
        );
        let edges = tracker.observe(0, &frame, &config, |_| false, |_, tag| tag == entering);
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].event, AudioEvent::Cloak);
        let mut scheduler = AudioScheduler::new(config.clone());
        let starts = scheduler
            .advance(1, &audio_triggers(1, &edges, &config, None))
            .starts;
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].trigger.position, Point { x: 1, y: 2, z: 3 });
        assert!(
            tracker
                .observe(0, &frame, &config, |_| false, |_, tag| tag == entering)
                .is_empty()
        );
        let edges = tracker.observe(0, &frame, &config, |_| false, |_, tag| tag == leaving);
        assert_eq!(edges[0].event, AudioEvent::Decloak);
        frame.entities.clear();
        assert!(
            tracker
                .observe(0, &frame, &config, |_| false, |_, _| true)
                .is_empty()
        );
        frame.entities.push(Entity {
            handle: Handle(1),
            x: 1,
            y: 2,
            z: 3,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            house: 0,
            template_id: symbols.template("Unit").unwrap().0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        });
        assert!(
            tracker
                .observe(0, &frame, &config, |_| false, |_, _| true)
                .is_empty()
        );
        assert!(
            tracker
                .observe(1, &frame, &config, |_| false, |_, _| true)
                .is_empty()
        );
    }

    #[test]
    fn authoring_capacity_is_independent_from_resident_memory_and_voice_limits() {
        let symbols = compile_ini("rules.ini", RULES).unwrap().symbols;
        let mut ini = String::from("[Audio]\nSampleCacheMiB=64\nLimit=3\n");
        for i in 0..MAX_SOUNDS {
            ini.push_str(&format!("[Sound:S{i}]\nSounds=clip\nDuration=1\n"));
        }
        let config = AudioConfig::compile("audio.ini", &ini, &symbols).unwrap();
        assert_eq!(config.sounds.len(), MAX_SOUNDS);
        assert_eq!((config.sample_cache_mib, config.effect_limit), (64, 3));
        for invalid in ["0", "129", "-1"] {
            let invalid = ini.replace("MiB=64", &format!("MiB={invalid}"));
            assert!(AudioConfig::compile("audio.ini", &invalid, &symbols).is_err());
        }
        ini.push_str("[Sound:Beyond]\nSounds=clip\nDuration=1\n");
        assert!(AudioConfig::compile("audio.ini", &ini, &symbols).is_err());
    }

    #[test]
    fn anytown_audio_resolves_symbols_and_delivers_through_the_frame_handoff() {
        let symbols = compile_ini("rules.ini", RULES).unwrap().symbols;
        let config = AudioConfig::compile("audio.ini", AUDIO, &symbols).unwrap();
        let ability = symbols.ability("InfantryFire").unwrap().0;
        let pose = Pose {
            position: Point { x: 1, y: 2, z: 3 },
            layer: Layer::Ground,
            surface_id: 0,
        };
        let cues = vec![Cue {
            frame: 4,
            sequence: 0,
            kind: CueKind::WeaponFired {
                port: None,
                source: Handle(1),
                source_template: symbols.template("Infantry").unwrap().0,
                ability,
                source_pose: pose,
                facing: 0,
                target: None,
                aim: pose,
            },
        }];
        let audio_triggers = config.triggers(&cues);
        assert_eq!(audio_triggers.len(), 1);
        assert_eq!(audio_triggers[0].position, pose.position);
        assert_eq!(
            config.sound(audio_triggers[0].sound).unwrap().asset,
            "igiat1a"
        );
        let mut handoff = Handoff::new(2);
        handoff
            .publish(&CueFrame {
                frame: 4,
                cues,
                audio_triggers,
                dropped: 0,
            })
            .unwrap();
        let mut scheduler = AudioScheduler::new(config);
        let starts = scheduler.advance(4, &handoff.take().audio_triggers).starts;
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].start_frame, 4);
    }

    #[test]
    fn weapon_cues_resolve_sound_by_ability() {
        let symbols = compile_ini(
            "rules.ini",
            "[Ability:Primary]\n[Ability:Secondary]\n[Ability:Silent]\n",
        )
        .unwrap()
        .symbols;
        let text = "[Sound:A]\nAsset=a.wav\nDuration=1\n[Sound:B]\nAsset=b.wav\nDuration=1\n[Cue:Weapon:Primary]\nSound=A\n[Cue:Weapon:Secondary]\nSound=B\n";
        let config = AudioConfig::compile("audio.ini", text, &symbols).unwrap();
        let pose = Pose {
            position: Point { x: 1, y: 2, z: 3 },
            layer: Layer::Ground,
            surface_id: 0,
        };
        let cue = |name| Cue {
            frame: 1,
            sequence: 0,
            kind: CueKind::WeaponFired {
                port: None,
                source: Handle(1),
                source_template: 0,
                ability: symbols.ability(name).unwrap().0,
                source_pose: pose,
                facing: 0,
                target: None,
                aim: pose,
            },
        };
        let triggers = config.triggers(&[cue("Primary"), cue("Secondary"), cue("Silent")]);
        assert_eq!(triggers.len(), 2);
        assert_eq!(config.sound(triggers[0].sound).unwrap().asset, "a.wav");
        assert_eq!(config.sound(triggers[1].sound).unwrap().asset, "b.wav");
        assert!(
            AudioConfig::compile(
                "audio.ini",
                &text.replace("Cue:Weapon:Primary", "Cue:Weapon:Missing"),
                &symbols
            )
            .is_err()
        );
    }

    #[test]
    fn invalid_range_or_reference_reports_the_authored_location() {
        let symbols = compile_ini("rules.ini", RULES).unwrap().symbols;
        let source = "[Sound:Shot]\nAsset=shot\nDuration=0\n";
        let error = AudioConfig::compile("audio.ini", source, &symbols).unwrap_err();
        assert_eq!(
            (error.source.as_str(), error.section.as_str(), error.line),
            ("audio.ini", "Sound:Shot", 3)
        );
        let source = "[Cue:UnitProduced:Tank]\nSound=Missing\n";
        let error = AudioConfig::compile("audio.ini", source, &symbols).unwrap_err();
        assert_eq!(error.line, 2);
        assert!(error.message.contains("unknown sound Missing"));
        let source = "[Cue:Weapon:Tank]\nSound=Missing\n";
        let error = AudioConfig::compile("audio.ini", source, &symbols).unwrap_err();
        assert_eq!(error.line, 1);
        assert!(error.message.contains("unknown cue kind or rule symbol"));
    }

    #[test]
    fn declaration_order_does_not_change_numeric_sound_ids() {
        let symbols = compile_ini("rules.ini", RULES).unwrap().symbols;
        let a = "[Sound:A]\nAsset=a\nDuration=1\n";
        let b = "[Cue:Weapon:TankFire]\nSound=B\n[Sound:B]\nAsset=b\nDuration=2\n";
        assert_eq!(
            AudioConfig::compile("audio.ini", &format!("{a}{b}"), &symbols).unwrap(),
            AudioConfig::compile("audio.ini", &format!("{b}{a}"), &symbols).unwrap()
        );
    }

    #[test]
    fn window_events_resolve_template_fallback_and_counter() {
        use engine_render_proto::fx::Point;
        let symbols = compile_ini("rules.ini", RULES).unwrap().symbols;
        let ini = "[Sound:Generic]\nAsset=g.wav\nDuration=2\n[Sound:Specific]\nAsset=s.wav\nDuration=2\n[Event:Select]\nSound=Generic\n[Event:Select:Infantry]\nSound=Specific\n";
        let config = AudioConfig::compile("audio.ini", ini, &symbols).unwrap();
        let position = Point { x: 0, y: 0, z: 0 };
        let specific = config
            .trigger_ui(
                AudioEvent::Select,
                Some(symbols.template("Infantry").unwrap().0),
                1,
                0,
                position,
            )
            .unwrap();
        let fallback = config
            .trigger_ui(AudioEvent::Select, None, 1, 1, position)
            .unwrap();
        assert_eq!(config.sound(specific.sound).unwrap().asset, "s.wav");
        assert_eq!(config.sound(fallback.sound).unwrap().asset, "g.wav");
        assert!(
            config
                .trigger_ui(AudioEvent::Attack, None, 1, 2, position)
                .is_none()
        );
        assert!(
            AudioConfig::compile("audio.ini", "[Audio]\nPowerCounter=Missing\n", &symbols).is_err()
        );
    }

    #[test]
    fn sound_variants_accept_traditional_and_comma_separators() {
        let symbols = compile_ini("rules.ini", RULES).unwrap().symbols;
        let ini = "[Sound:Voice]\nSounds=$one $two,three.wav\nControl=all\nDuration=3\n";
        let config = AudioConfig::compile("audio.ini", ini, &symbols).unwrap();
        assert_eq!(config.sounds[0].variants, ["one", "two", "three.wav"]);
        assert_eq!(config.sounds[0].control, AudioControl::All);
        assert!(
            AudioConfig::compile(
                "audio.ini",
                "[Sound:A]\nAsset=a\nSounds=b\nDuration=1\n",
                &symbols
            )
            .is_err()
        );
        assert!(
            AudioConfig::compile("audio.ini", "[Sound:A]\nSounds=$$a\nDuration=1\n", &symbols)
                .is_err()
        );
    }
}
