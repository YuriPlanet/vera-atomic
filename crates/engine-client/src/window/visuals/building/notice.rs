// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Authored infantry clips started by an observer-authorized notice. A visible
//! one-shot replacement (for example deploying) owns the body until it ends.
use super::*;
use crate::visuals::VisualDef;

#[derive(Clone, Copy)]
pub(super) struct Action {
    pub template: u32,
    owner: u32,
    index: u8,
    started: Option<u64>,
    pub epoch: u64,
}

impl Slots {
    pub(in crate::window::visuals) fn notice_pose(
        &mut self,
        def: &VisualDef,
        entity: &Entity,
        replacement: Option<usize>,
        layers: &[VisualLayer],
        now: u64,
    ) -> Option<VisualPose> {
        if def.notice_actions.is_empty() || entity.blueprint_pending {
            return None;
        }
        let owner = entity.identity.known_house()?;
        let handle = entity.handle;
        let template = entity.template_id;
        if let Some(&(index, _)) = def.notice_actions.iter().find(|&&(_, tag)| {
            self.event_starts
                .contains(&(handle, Placement::Notice(tag), Some(template)))
        }) {
            self.notices.insert(
                handle,
                Action {
                    template,
                    owner,
                    index,
                    started: None,
                    epoch: self.epoch,
                },
            );
        }
        let action = self.notices.get_mut(&handle)?;
        if (action.template, action.owner) != (template, owner) {
            self.notices.remove(&handle);
            return None;
        }
        action.epoch = self.epoch;
        if let Some(i) = replacement {
            if layers[i].state.playback != Playback::OnceThenHide || action.started.is_some() {
                self.notices.remove(&handle);
            }
            return None;
        }
        let elapsed = now.saturating_sub(*action.started.get_or_insert(now));
        let sequence = def.infantry.as_ref()?;
        if elapsed >= sequence.layout(action.index)?.duration() {
            self.notices.remove(&handle);
            return None;
        }
        sequence.action_pose(usize::from(action.index), elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::visuals::runtime_tests::entity;
    const SEQUENCE: &str = "[Visual:Unit]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nFacingCount=8\nAction.Deployed.Start=0\nAction.Deployed.Frames=1\nAction.Deployed.Stride=0\nAction.DeployedFire.Start=1\nAction.DeployedFire.Frames=3\nAction.DeployedFire.Stride=0\n";

    #[test]
    fn valid_notice_gate_and_lifetime_require_an_authorized_current_subject() {
        let pack = engine_schema::compile_ini("rules", "[Entity:Unit]\n[Tag:Pulse]\n").unwrap();
        let parse = |fields: &str| {
            VisualConfig::compile(
                "views",
                &format!("{SEQUENCE}{fields}\n"),
                &pack.rules,
                &pack.symbols,
            )
        };
        for bad in [
            "ActionNotice.DeployedFire=Missing",
            "ActionNotice.Walk=Pulse",
            "ActionNotice.Deployed=Pulse\nActionNotice.DeployedFire=Pulse",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let config = parse("ActionNotice.DeployedFire=Pulse").unwrap();
        let actor = entity(11, pack.symbols.template("Unit").unwrap().0, 0, 0);
        let definition = config.definition(actor.template_id).unwrap();
        let mut slots = Slots::default();
        slots.event_starts.insert((
            actor.handle,
            Placement::Notice(pack.symbols.tag("Pulse").unwrap()),
            Some(actor.template_id),
        ));
        for tick in 0..5 {
            slots.begin();
            let pose = slots.notice_pose(definition, &actor, None, &[], tick);
            assert_eq!(
                pose,
                (tick < 3).then_some(VisualPose::Action {
                    action: 29,
                    elapsed_frames: tick
                })
            );
            slots.event_starts.clear();
            slots.finish();
        }
        assert!(slots.notices.is_empty());
    }
}
