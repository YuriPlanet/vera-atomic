// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve playlist order and sparse side ranges after all sounds are known.
use super::*;
use crate::presentation::audio::{Playlist, SideVoice};

pub(super) fn validate_sound(event: AudioEvent, sound: &AudioSound) -> Result<(), &'static str> {
    use AudioEvent::*;
    match event {
        Victory
        | Defeat
        | Training
        | OnHold
        | Canceled
        | UnableToComply
        | RemovedBy(_)
        | Detected
        | OwnershipGained
        | CounterPositive(_)
        | Activated(_)
        | Broadcast(_)
        | Discovered
        | AlliedBaseUnderAttack
            if sound.channel != AudioChannel::Eva =>
        {
            Err("observer announcements require Channel=EVA")
        }
        Notice(_) | TagEntered(_) | CombatAlert | ConditionEntered(_) | ConditionExited(_)
            if sound.channel == AudioChannel::Music =>
        {
            Err("tag and combat sounds require Channel=EVA or Effect")
        }
        Notice(_) if matches!(sound.control, AudioControl::Loop(..)) => {
            Err("notices require one-shot sounds")
        }
        Ambient | MoveLoop | TurretLoop | SustainLoop
            if !matches!(sound.control, AudioControl::Loop(..))
                || sound.channel != AudioChannel::Effect =>
        {
            Err("continuous events require Control=loop and Channel=Effect")
        }
        ControlLost | ControlRestored | SelectDisabled | BaseAlarm | MoveStart
        | PassengerEntered | PassengerExited | PassengerReleased | Order(_) | Gather | Deliver
            if sound.channel != AudioChannel::Effect =>
        {
            Err("this event requires an Effect sound")
        }
        ControlLost | ControlRestored | SelectDisabled | ConditionEntered(_)
        | ConditionExited(_) | BaseAlarm | PassengerEntered | PassengerExited
        | PassengerReleased | Order(_) | Gather | Deliver | CombatAlert
            if matches!(sound.control, AudioControl::Loop(..)) =>
        {
            Err("this event requires a one-shot sound")
        }
        _ => Ok(()),
    }
}

pub(super) fn playlist(
    source: &str,
    startup: Option<(usize, String)>,
    section: Option<Reader<'_>>,
    definitions: &BTreeMap<String, u32>,
    config: &AudioConfig,
) -> Result<Playlist, IniError> {
    let (section, line, names, repeat) = if let Some(mut reader) = section {
        if startup.is_some() {
            return Err(reader.error(
                reader.section.line,
                "MusicPlaylist conflicts with StartupMusic",
            ));
        }
        let (line, names) = reader.text("Tracks")?;
        let repeat = reader.choice("Loop", true, &[("yes", true), ("no", false)])?;
        reader.finish()?;
        ("MusicPlaylist", line, names, repeat)
    } else if let Some((line, name)) = startup {
        ("Audio", line, name, false)
    } else {
        return Ok(Playlist::default());
    };
    let error = |msg| diagnostic(source, section, line, msg);
    let mut tracks = Vec::new();
    for name in names.split(',').map(str::trim) {
        let id = *definitions
            .get(name)
            .ok_or_else(|| error(format!("unknown sound {name}")))?;
        let sound = &config.sounds[id as usize];
        if sound.channel != AudioChannel::Music || sound.variants.len() != 1 {
            return Err(error(format!(
                "{section} requires one asset per Channel=Music sound"
            )));
        }
        tracks.push(id);
        if tracks.len() > MAX_TRACKS || (section == "Audio" && tracks.len() > 1) {
            return Err(error("too many music tracks".into()));
        }
    }
    Ok(Playlist { tracks, repeat })
}

pub(super) fn side_voices(
    reader: &mut Reader<'_>,
    definitions: &BTreeMap<String, u32>,
    config: &AudioConfig,
    default: u32,
    event: AudioEvent,
) -> Result<Vec<SideVoice>, IniError> {
    let mut voices = Vec::new();
    let keys: Vec<_> = reader
        .section
        .fields
        .keys()
        .filter(|k| k.starts_with("Side."))
        .cloned()
        .collect();
    for key in keys {
        let (line, name) = reader.section.fields.remove(&key).unwrap();
        let sound = *definitions
            .get(&name)
            .ok_or_else(|| reader.error(line, format!("unknown sound {name}")))?;
        if !matches!(
            event,
            AudioEvent::Building
                | AudioEvent::Training
                | AudioEvent::OnHold
                | AudioEvent::Canceled
                | AudioEvent::UnableToComply
                | AudioEvent::Ready
                | AudioEvent::LowPower
                | AudioEvent::HarvesterUnderAttack
                | AudioEvent::UnitLost
                | AudioEvent::Detected
                | AudioEvent::OwnershipGained
                | AudioEvent::Notice(_)
                | AudioEvent::CounterPositive(_)
                | AudioEvent::Activated(_)
                | AudioEvent::Broadcast(_)
                | AudioEvent::Discovered
                | AudioEvent::ConditionEntered(_)
                | AudioEvent::ConditionExited(_)
                | AudioEvent::AlliedBaseUnderAttack
                | AudioEvent::Victory
                | AudioEvent::Defeat
                | AudioEvent::TagEntered(_)
                | AudioEvent::RemovedBy(_)
                | AudioEvent::BaseUnderAttack
                | AudioEvent::Funds
                | AudioEvent::RallyPoint
                | AudioEvent::Select
                | AudioEvent::Move
                | AudioEvent::Attack
        ) || [sound, default]
            .iter()
            .any(|&id| config.sounds[id as usize].channel != AudioChannel::Eva)
        {
            return Err(reader.error(line, "Side overrides require EVA prompt sounds"));
        }
        let number = |v: &str| {
            v.trim()
                .parse::<u32>()
                .map_err(|_| reader.error(line, "invalid Side number"))
        };
        for entry in key[5..].split(',') {
            let (a, b) = entry.split_once("..").unwrap_or((entry, entry));
            let first = number(a)?;
            let last = number(b)?;
            if first > last {
                return Err(reader.error(line, "reversed Side range"));
            }
            voices.push(SideVoice { first, last, sound });
        }
    }
    voices.sort_unstable_by_key(|v| v.first);
    if voices.windows(2).any(|p| p[0].last >= p[1].first) {
        return Err(reader.error(reader.section.line, "overlapping Side bindings"));
    }
    Ok(voices)
}

impl Reader<'_> {
    pub(super) fn house_condition(
        &self,
        line: usize,
        name: Option<&str>,
        symbols: &Symbols,
    ) -> Result<engine_schema::ConditionId, IniError> {
        name.and_then(|name| {
            symbols
                .iter()
                .find(|s| s.kind == engine_schema::RuleKind::Condition && s.name == name)
        })
        .map(|s| engine_schema::ConditionId(s.id))
        .ok_or_else(|| self.error(line, "expected a published house condition"))
    }

    pub(super) fn house_counter(
        &self,
        line: usize,
        field: &str,
        name: &str,
        symbols: &Symbols,
        rules: Option<&engine_schema::Rules>,
    ) -> Result<u32, IniError> {
        let id = symbols
            .counter(name)
            .ok_or_else(|| self.error(line, format!("unknown {field} counter {name}")))?;
        if rules.is_some_and(|rules| {
            rules
                .counters()
                .get(id.0 as usize)
                .is_none_or(|c| c.scope != engine_schema::Scope::House)
        }) {
            return Err(self.error(line, format!("{field} requires a House counter")));
        }
        Ok(id.0)
    }
}

pub(super) fn event(
    mut reader: Reader<'_>,
    symbols: &Symbols,
    rules: Option<&engine_schema::Rules>,
    definitions: &BTreeMap<String, u32>,
    config: &mut AudioConfig,
) -> Result<(), IniError> {
    let name = &reader.section.name["Event:".len()..];
    let (kind, mut subject) = name
        .split_once(':')
        .map_or((name, None), |(a, b)| (a, Some(b)));
    let event = match kind {
        "Select" => AudioEvent::Select,
        "SelectDisabled" => AudioEvent::SelectDisabled,
        "ControlLost" => AudioEvent::ControlLost,
        "ControlRestored" => AudioEvent::ControlRestored,
        "Move" => AudioEvent::Move,
        "MoveLoop" => AudioEvent::MoveLoop,
        "TurretLoop" => AudioEvent::TurretLoop,
        "SustainLoop" => AudioEvent::SustainLoop,
        "Ambient" => AudioEvent::Ambient,
        "MoveStart" => AudioEvent::MoveStart,
        "PassengerEntered" => AudioEvent::PassengerEntered,
        "PassengerExited" => AudioEvent::PassengerExited,
        "PassengerReleased" => AudioEvent::PassengerReleased,
        "OwnershipGained" => AudioEvent::OwnershipGained,
        "CounterPositive" => {
            let name = subject.take().ok_or_else(|| {
                reader.error(
                    reader.section.line,
                    "CounterPositive requires a house counter",
                )
            })?;
            let id = reader.house_counter(
                reader.section.line,
                "CounterPositive",
                name,
                symbols,
                rules,
            )?;
            AudioEvent::CounterPositive(id)
        }
        "Attack" => AudioEvent::Attack,
        "CombatAlert" => AudioEvent::CombatAlert,
        "Gather" => AudioEvent::Gather,
        "Deliver" => AudioEvent::Deliver,
        "Building" => AudioEvent::Building,
        "Training" => AudioEvent::Training,
        "OnHold" => AudioEvent::OnHold,
        "Canceled" => AudioEvent::Canceled,
        "UnableToComply" => AudioEvent::UnableToComply,
        "Ready" => AudioEvent::Ready,
        "Funds" => AudioEvent::Funds,
        "RallyPoint" => AudioEvent::RallyPoint,
        "LowPower" => AudioEvent::LowPower,
        "HarvesterUnderAttack" => AudioEvent::HarvesterUnderAttack,
        "Cheer" => AudioEvent::Cheer,
        "CreditUp" => AudioEvent::CreditUp,
        "CreditDown" => AudioEvent::CreditDown,
        "UnitLost" => AudioEvent::UnitLost,
        "BaseUnderAttack" => AudioEvent::BaseUnderAttack,
        "AlliedBaseUnderAttack" => AudioEvent::AlliedBaseUnderAttack,
        "BaseAlarm" => AudioEvent::BaseAlarm,
        "Discovered" => AudioEvent::Discovered,
        edge @ ("ConditionEntered" | "ConditionExited") => {
            let condition = reader.house_condition(reader.section.line, subject.take(), symbols)?;
            config.watches.entry(condition.0).or_default();
            let event = if edge == "ConditionEntered" {
                AudioEvent::ConditionEntered(condition.0)
            } else {
                AudioEvent::ConditionExited(condition.0)
            };
            if config.watches.len() > 64 {
                return Err(reader.error(
                    reader.section.line,
                    "at most 64 house conditions can be watched",
                ));
            }
            event
        }
        "Cloak" => AudioEvent::Cloak,
        "Decloak" => AudioEvent::Decloak,
        "Victory" => AudioEvent::Victory,
        "Defeat" => AudioEvent::Defeat,
        "Detected" => AudioEvent::Detected,
        kind @ ("RemovedBy" | "Order" | "Activated" | "Broadcast") => {
            let skill = match (kind, subject.take()) {
                ("Order", Some(key)) => {
                    let (skill, actor) = key
                        .split_once(':')
                        .map_or((key, None), |(a, b)| (a, Some(b)));
                    subject = actor;
                    Some(skill)
                }
                (_, name) => name,
            };
            let id = skill.and_then(|s| symbols.ability(s)).ok_or_else(|| {
                reader.error(reader.section.line, format!("{kind} requires an ability"))
            })?;
            match kind {
                "Order" => AudioEvent::Order(id.0),
                "Broadcast" | "Activated" => {
                    let public = kind == "Broadcast";
                    if rules.is_some_and(|rules| {
                        !rules
                            .abilities
                            .get(id.0 as usize)
                            .is_some_and(|a| a.activation.public_activation == public)
                    }) {
                        return Err(reader.error(
                            reader.section.line,
                            "event audience conflicts with PublicActivation",
                        ));
                    }
                    if public {
                        AudioEvent::Broadcast(id.0)
                    } else {
                        AudioEvent::Activated(id.0)
                    }
                }
                _ => AudioEvent::RemovedBy(id.0),
            }
        }
        "Notice" => {
            let key = subject
                .take()
                .ok_or_else(|| reader.error(reader.section.line, "Notice requires a tag"))?;
            let (tag, template) = key
                .split_once(':')
                .map_or((key, None), |(tag, name)| (tag, Some(name)));
            subject = template;
            let id = symbols
                .tag(tag)
                .ok_or_else(|| reader.error(reader.section.line, "unknown notice tag"))?;
            AudioEvent::Notice(id.0)
        }
        "TagEntered" => {
            let id = subject
                .take()
                .and_then(|s| symbols.tag(s))
                .ok_or_else(|| reader.error(reader.section.line, "TagEntered requires a tag"))?;
            if config.watched_tags.len() >= u64::BITS as usize {
                return Err(
                    reader.error(reader.section.line, "at most 64 owner tags can be watched")
                );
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
        AudioEvent::SelectDisabled
            | AudioEvent::ControlLost
            | AudioEvent::ControlRestored
            | AudioEvent::MoveStart
            | AudioEvent::MoveLoop
            | AudioEvent::TurretLoop
            | AudioEvent::SustainLoop
            | AudioEvent::Ambient
            | AudioEvent::PassengerEntered
            | AudioEvent::PassengerExited
            | AudioEvent::PassengerReleased
            | AudioEvent::OwnershipGained
            | AudioEvent::Discovered
    ) && template.is_none()
    {
        return Err(reader.error(
            reader.section.line,
            "this event requires an entity template",
        ));
    }
    if matches!(
        event,
        AudioEvent::BaseAlarm
            | AudioEvent::Cheer
            | AudioEvent::Victory
            | AudioEvent::Defeat
            | AudioEvent::Training
            | AudioEvent::OnHold
            | AudioEvent::Canceled
            | AudioEvent::UnableToComply
    ) && template.is_some()
    {
        return Err(reader.error(reader.section.line, "this is a house-wide event"));
    }
    if let AudioEvent::ConditionEntered(id) = event {
        let interval = reader.number("RepeatTicks", Some(0u16), 0..=u16::MAX)?;
        config.watches.insert(id, interval);
    }
    if event == AudioEvent::Discovered
        && rules.is_some_and(|rules| {
            !template
                .and_then(|t| rules.templates().get(t as usize))
                .is_some_and(|t| t.public_sight)
        })
    {
        return Err(reader.error(
            reader.section.line,
            "site announcement requires a public sight source",
        ));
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
    bindings::validate_sound(event, &config.sounds[id as usize])
        .map_err(|message| reader.error(line, message))?;
    let voices = bindings::side_voices(&mut reader, definitions, config, id, event)?;
    if !voices.is_empty() {
        config.side_voices.insert((event, template), voices);
    }
    if config.events.insert((event, template), id).is_some() {
        return Err(reader.error(reader.section.line, "duplicate audio event binding"));
    }
    reader.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::fx::Point;

    fn compile(text: &str) -> Result<AudioConfig, IniError> {
        let symbols = engine_schema::compile_ini("rules.ini", "").unwrap().symbols;
        AudioConfig::compile("audio.ini", text, &symbols)
    }

    #[test]
    fn playlist_preserves_order_and_rejects_invalid_sources() {
        let sounds = "[Sound:A]\nAsset=a.wav\nDuration=1\nChannel=Music\n[Sound:B]\nChannel=Music\nAsset=b.wav\nDuration=1\n[Sound:C]\nAsset=c.wav\nDuration=1\n";
        let config = compile(&format!(
            "{sounds}[MusicPlaylist]\nTracks=B, A,B\nLoop=no\n"
        ))
        .unwrap();
        assert_eq!(config.playlist.tracks, [1, 0, 1]);
        assert!(!config.playlist.repeat);
        for bad in [
            "[MusicPlaylist]\nTracks=A,,B",
            "[MusicPlaylist]\nTracks=B,C",
            "[MusicPlaylist]\nTracks=X",
            "[Audio]\nStartupMusic=A\n[MusicPlaylist]\nTracks=A",
            "[Audio]\nSpatialRange=0",
            "[Audio]\nPanLimit=100",
            "[MusicPlaylist]\nTracks=B\nLoop=maybe",
        ] {
            assert!(compile(&format!("{sounds}{bad}")).is_err(), "{bad}");
        }
    }

    #[test]
    fn order_uses_exact_caster_then_ability_and_checks_both_references() {
        let rules = engine_schema::compile_ini(
            "rules.ini",
            "[Tag:Done]\n[Entity:A]\nAbilities=Act\n[Entity:B]\nAbilities=Act\n[Ability:Act]\nTriggerMode=Active\nEffects=Eff_SetTag(Self,Done,true)",
        ).unwrap();
        let bind = |key: &str| {
            AudioConfig::compile(
                "audio.ini",
                &format!(
                    "[Sound:Plain]\nAsset=p\nDuration=2\n[Sound:Specific]\nAsset=s\nDuration=4\n[Event:Order:Act]\nSound=Plain\n[Event:{key}]\nSound=Specific"
                ),
                &rules.symbols,
            )
        };
        let config = bind("Order:Act:B").unwrap();
        let event = AudioEvent::Order(rules.symbols.ability("Act").unwrap().0);
        for (name, expected) in [("A", "p"), ("B", "s")] {
            let actor = rules.symbols.template(name).unwrap().0;
            let t = config
                .trigger_ui(event, Some(actor), 0, 0, Point { x: 0, y: 0, z: 0 })
                .unwrap();
            assert_eq!(config.sound(t.sound).unwrap().asset, expected);
        }
        for bad in [
            "Order:Act:Missing",
            "Order:Missing:A",
            "Order:Act:",
            "Order:Act:A:B",
            "Activated:Act:B",
            "RemovedBy:Act:A",
        ] {
            assert!(bind(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn side_ranges_lists_and_errors() {
        let ini = "[Sound:A]\nAsset=a\nChannel=EVA\nDuration=1\n[Sound:B]\nAsset=b\nChannel=EVA\nDuration=1\n[Sound:C]\nAsset=c\nDuration=1\n[Event:Ready]\n";
        let config = compile(&format!("{ini}Sound=A\nSide.0,2..3,4294967295=B\n")).unwrap();
        for (side, expected) in [
            (None, 0),
            (Some(0), 1),
            (Some(1), 0),
            (Some(2), 1),
            (Some(3), 1),
            (Some(4), 0),
            (Some(u32::MAX), 1),
        ] {
            let t = config
                .trigger_for_side(
                    AudioEvent::Ready,
                    Some(7),
                    side,
                    1,
                    0,
                    Point { x: 0, y: 0, z: 0 },
                )
                .unwrap();
            assert_eq!(t.sound, expected);
        }
        for bad in [
            "Side.=",
            "Side.-1=B",
            "Side.1..=B",
            "Side.3..2=B",
            "Side.4294967296=B",
            "Side.1,1=B",
            "Side.1..4=A\nSide.4..5=B",
            "Side.1=A\nSide.1=B",
            "Side.1=C",
            "Side.1=X",
        ] {
            assert!(compile(&format!("{ini}Sound=A\n{bad}")).is_err(), "{bad}");
        }
        assert!(compile(&format!("{ini}Sound=C\nSide.1=A")).is_err());
    }
}
