// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A movement emitter samples consecutive poses. Staged emitters follow the
//! current shot's own clock, even if the observer first saw it after launch.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Movement,
    Mounted,
    Released,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Trail {
    phase: Phase,
    interval: u16,
    pub offset: [i16; 3],
}

impl Trail {
    pub(super) fn read(
        section: &mut ini::Section,
        source: &str,
        rules: &Rules,
        subject: Option<u32>,
    ) -> Result<Self, IniError> {
        let interval = number(
            &mut section.fields,
            source,
            &section.name,
            "Interval",
            1_u16,
        )?;
        let invalid = || {
            error(
                source,
                &section.name,
                section.line,
                "FlightTrail needs Interval=1..600 and Offset=x,y,z in leptons",
            )
        };
        if !(1..=600).contains(&interval) {
            return Err(invalid());
        }
        let offset = if let Some((_, s)) = section.fields.remove("Offset") {
            s.split(',')
                .map(|v| v.trim().parse())
                .collect::<Result<Vec<i16>, _>>()
                .map_err(|_| invalid())?
                .try_into()
                .map_err(|_| invalid())?
        } else {
            [0; 3]
        };
        let phase = match section.fields.remove("Phase") {
            None => Phase::Movement,
            Some((_, name)) if name == "Movement" => Phase::Movement,
            Some((line, name)) => {
                if !subject
                    .and_then(|id| rules.templates()[id as usize].locomotor)
                    .and_then(|id| rules.locomotors[id.0 as usize].vector_motion.as_ref())
                    .is_some_and(|motion| motion.launch.hold.is_some())
                {
                    return Err(error(
                        source,
                        &section.name,
                        line,
                        "Mounted/Released needs a staged projectile subject",
                    ));
                }
                match name.as_str() {
                    "Mounted" => Phase::Mounted,
                    "Released" => Phase::Released,
                    _ => {
                        return Err(error(
                            source,
                            &section.name,
                            line,
                            "Phase needs Movement, Mounted or Released",
                        ));
                    }
                }
            }
        };
        Ok(Self {
            phase,
            interval,
            offset,
        })
    }

    /// Return the emission ordinal and world point before the current step.
    /// Mounted plumes start before the ascent increment. On release, use the
    /// actual launch point, which includes the entire mounted ascent.
    #[cfg(feature = "window")]
    pub(crate) fn sample(
        self,
        now: u64,
        previous: Option<([i64; 3], Option<u32>)>,
        current: [i64; 3],
        clock: Option<(u32, u16)>,
    ) -> Option<(u64, [i64; 3])> {
        let (elapsed, position) = match self.phase {
            Phase::Movement => {
                let (old, _) = previous?;
                if old == current {
                    return None;
                }
                (now, old)
            }
            phase => {
                let (age, release) = clock?;
                let release = u32::from(release);
                if previous.is_some_and(|(_, last)| last == Some(age)) {
                    return None;
                }
                match phase {
                    Phase::Mounted if age < release => {
                        let elapsed = age.checked_sub(1)?;
                        let position = previous
                            .filter(|(_, last)| *last == Some(elapsed))
                            .map_or(current, |(position, _)| position);
                        (u64::from(elapsed), position)
                    }
                    Phase::Released if age == release => (0, current),
                    Phase::Released if age > release => (u64::from(age - release), previous?.0),
                    _ => return None,
                }
            }
        };
        let period = u64::from(self.interval);
        elapsed
            .is_multiple_of(period)
            .then_some((elapsed / period, position))
    }
}
