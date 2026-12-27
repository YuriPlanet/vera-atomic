// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Committed one-frame notices. No status, counter or extra simulation clock.
use super::*;
use crate::HouseId;
use engine_schema::TagId;

/// A granted point and its subject. No source, relation or hidden state is exposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    pub tag: TagId,
    pub anchor: EntityId,
    pub template: TemplateId,
    pub pose: SpatialPose,
}

impl Sim {
    pub(crate) fn record_notice(
        &mut self,
        slot: SlotHandle,
        receiver: Option<HouseId>,
        tag: TagId,
    ) {
        if self.presentation.is_none() {
            return;
        }
        let (Some(anchor), Some(pose)) = (self.registry.id(slot), self.spatial_pose_slot(slot))
        else {
            return;
        };
        let template = self.entities.templates[slot.slot as usize];
        if let Some(capture) = self.presentation.as_mut() {
            if capture.notices.len() >= MAX_PRESENTATION_EVENTS_PER_FRAME {
                capture.dropped = capture.dropped.saturating_add(1);
            } else {
                capture.notices.push((
                    receiver,
                    Notice {
                        tag,
                        anchor,
                        template,
                        pose,
                    },
                ));
            }
        }
    }

    /// Only an explicit party grant can survive the loss of live sight on
    /// commit. Ambient notices require the exact, currently identified anchor.
    pub fn notices(&self, observer: HouseId) -> impl Iterator<Item = Notice> + '_ {
        let mut budget = crate::MAX_FRAME_AREA_WORK;
        self.presentation
            .as_ref()
            .filter(move |_| self.house_setup.get(observer.0 as usize).is_some())
            .into_iter()
            .flat_map(|capture| capture.notices.iter())
            .filter_map(move |&(receiver, notice)| {
                if let Some(house) = receiver {
                    return (house == observer).then_some(notice);
                }
                if self.template(notice.anchor) != Some(notice.template)
                    || self.fog_at(observer, notice.pose.position.cell_floor())
                        != Some(crate::FogCell::Visible)
                {
                    return None;
                }
                let access = self
                    .visibility_access(observer, notice.anchor, &mut budget)
                    .ok()?;
                (access.visible && access.identified).then_some(notice)
            })
    }
}
