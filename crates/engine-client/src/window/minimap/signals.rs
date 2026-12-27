// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{MAX_PULSES, Minimap, Point, Pulse, RenderFramePacket, project_point};
use crate::{
    session::SessionHost,
    visuals::TacticalStyle,
    window::{
        controls::EventHistory,
        display::{Alert, sensed_contact},
        sidebar::LOCAL_HOUSE,
    },
};

impl Minimap {
    pub(super) fn push_pulse(&mut self, pulse: Pulse) {
        if self.pulses.len() == MAX_PULSES {
            self.pulses.pop_front();
        }
        self.pulses.push_back(pulse);
    }

    pub(in crate::window) fn observe_signals(
        &mut self,
        history: &mut EventHistory,
        host: &SessionHost,
        frame: &RenderFramePacket,
        style: &TacticalStyle,
    ) {
        if frame.observer != Some(LOCAL_HOUSE.0)
            || frame
                .fog
                .as_ref()
                .is_some_and(|view| Some(view.observer) != frame.observer)
        {
            self.contacts.clear();
            return;
        }
        let locate = |map: &mut Self, history: &mut EventHistory, point, color| {
            history.push(project_point(point));
            if frame.radar_enabled {
                map.push_pulse(Pulse {
                    at: frame.frame,
                    point,
                    hit: None,
                    shown: style.pulse_ticks,
                    color,
                    spin: f32::from(style.spin) / 1000.,
                });
            }
        };
        // This disclosure exists even when the player has no operating radar.
        if let Some(color) = style.site_color {
            for event in host.sim().site_announcements(LOCAL_HOUSE) {
                locate(
                    self,
                    history,
                    Point {
                        x: event.position.x.to_bits(),
                        y: event.position.y.to_bits(),
                        z: event.z.to_bits(),
                    },
                    color,
                );
            }
        }
        let Some(color) = style.detection_color.filter(|_| frame.radar_enabled) else {
            self.contacts.clear();
            return;
        };
        for e in &frame.entities {
            if !sensed_contact(host, frame, e) {
                continue;
            }
            // Remember every contact, even if another signal suppresses its
            // ping. A continuous sighting must not restart after the cooldown.
            let key = e.observed_key();
            let previous = self.contacts.insert(e.handle, (key, frame.frame));
            if previous.is_some_and(|(prior, _)| prior == key)
                || !history.accept(
                    frame.frame,
                    Alert::Detected,
                    [(e.x >> 32) as i32, (e.y >> 32) as i32],
                    style.suppress_ticks,
                    style.detection_radius,
                )
            {
                continue;
            }
            locate(
                self,
                history,
                Point {
                    x: e.x,
                    y: e.y,
                    z: e.z,
                },
                color,
            );
        }
        self.contacts.retain(|_, (_, seen)| *seen == frame.frame);
    }
}
