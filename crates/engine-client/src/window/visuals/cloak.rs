// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use crate::{session::SessionHost, sprite::SpriteScene, visuals::VisualConfig};
use engine_render_proto::{Handle, RenderFramePacket};
use engine_sim::{EntityId, ScopeTarget};

const CLOAKED_OPACITY: f32 = 0.35;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Visible,
    Cloaking,
    Cloaked,
    Decloaking,
}

impl Phase {
    fn opacity(self) -> f32 {
        match self {
            Self::Visible | Self::Decloaking => 1.0,
            Self::Cloaking | Self::Cloaked => CLOAKED_OPACITY,
        }
    }
}

#[derive(Clone, Copy)]
struct Fade {
    phase: Phase,
    from: f32,
    started: u64,
    observed: u64,
    duration: u16,
}

impl Fade {
    fn opacity(self, frame: u64, alpha: f32) -> f32 {
        let target = self.phase.opacity();
        if self.duration == 0 {
            return target;
        }
        let elapsed = frame.saturating_sub(self.started) as f32 + alpha;
        let progress = (elapsed / f32::from(self.duration)).min(1.0);
        self.from + (target - self.from) * progress
    }

    fn next(previous: Option<Self>, phase: Phase, frames: u16, frame: u64) -> Self {
        if let Some(mut previous) = previous.filter(|old| old.phase == phase) {
            previous.observed = frame;
            return previous;
        }
        let from = previous.map_or_else(
            || {
                if phase == Phase::Decloaking {
                    CLOAKED_OPACITY
                } else {
                    1.0
                }
            },
            |old| old.opacity(frame, 0.0),
        );
        Self {
            phase,
            from,
            duration: if phase == Phase::Cloaked { 0 } else { frames },
            started: frame,
            observed: frame,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct CloakFades {
    tracked: BTreeMap<Handle, Fade>,
}

impl CloakFades {
    pub(super) fn observe(
        &mut self,
        frame: &RenderFramePacket,
        config: Option<&VisualConfig>,
        host: &SessionHost,
    ) {
        let Some(config) = config else {
            self.tracked.clear();
            return;
        };
        for entity in frame.entities.iter().filter(|e| e.identity.identified()) {
            let Some(fade) = config
                .definition(entity.template_id)
                .and_then(|visual| visual.cloak_fade)
            else {
                continue;
            };
            let Some(id) = EntityId::from_wire(entity.handle.0) else {
                continue;
            };
            let has = |tag| host.sim().has_tag(ScopeTarget::Entity(id), tag);
            let phase = if has(fade.in_tag) {
                Phase::Decloaking
            } else if has(fade.hidden_tag) {
                Phase::Cloaked
            } else if has(fade.out_tag) {
                Phase::Cloaking
            } else {
                Phase::Visible
            };
            let previous = self.tracked.get(&entity.handle).copied();
            if phase != Phase::Visible || previous.is_some() {
                self.tracked.insert(
                    entity.handle,
                    Fade::next(previous, phase, fade.frames, frame.frame),
                );
            }
        }
        self.tracked.retain(|_, fade| {
            fade.observed == frame.frame
                && (fade.phase != Phase::Visible || fade.opacity(frame.frame, 0.0) < 1.0)
        });
    }

    pub(super) fn suppressed(&self, handle: engine_render_proto::Handle) -> bool {
        self.tracked
            .get(&handle)
            .is_some_and(|fade| fade.phase != Phase::Visible)
    }

    pub(super) fn apply(&self, sprites: &mut SpriteScene, frame: u64, alpha: f32) {
        if self.tracked.is_empty() {
            return;
        }
        for sprite in &mut sprites.instances {
            if let Some(fade) = self.tracked.get(&sprite.entity) {
                sprite.opacity *= fade.opacity(frame, alpha);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_fade_binds_the_authored_state_tags() {
        let compiled = engine_schema::compile_ini(
            "cloak.ini",
            "[Tag:Cloaking]\n[Tag:Decloaking]\n[Tag:Hidden]\n[Tag:Detector]\n[Entity:Scout]\nVisibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n",
        ).unwrap();
        let source = "[Visual:Scout]\nKind=SHP\nImage=scout.shp\nPalette=unit.pal\nCloakFade=Cloaking,Decloaking,4\n";
        let parsed =
            VisualConfig::compile("visuals.ini", source, &compiled.rules, &compiled.symbols)
                .unwrap();
        let template = compiled.symbols.template("Scout").unwrap();
        let fade = parsed.definition(template.0).unwrap().cloak_fade.unwrap();
        assert_eq!(fade.hidden_tag, compiled.symbols.tag("Hidden").unwrap());
        assert_eq!(fade.frames, 4);
        assert!(
            VisualConfig::compile(
                "visuals.ini",
                &source.replace("Decloaking,4", "Hidden,0"),
                &compiled.rules,
                &compiled.symbols
            )
            .is_err()
        );
    }

    #[test]
    fn cloak_and_reveal_interpolate_between_observed_phases() {
        let entering = Fade::next(None, Phase::Cloaking, 4, 10);
        assert_eq!(entering.opacity(10, 0.0), 1.0);
        assert!(entering.opacity(11, 0.5) < entering.opacity(11, 0.0));
        let hidden = Fade::next(Some(entering), Phase::Cloaked, 4, 14);
        assert_eq!(hidden.opacity(14, 0.0), CLOAKED_OPACITY);
        let revealing = Fade::next(Some(hidden), Phase::Decloaking, 4, 18);
        assert_eq!(revealing.opacity(18, 0.0), CLOAKED_OPACITY);
        assert!(revealing.opacity(19, 0.5) > revealing.opacity(19, 0.0));
        assert_eq!(revealing.opacity(22, 0.0), 1.0);
    }
}
