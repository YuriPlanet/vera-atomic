// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::super::super::{App, LOCAL_HOUSE};
use crate::{
    Camera,
    sidebar::SidebarDraw,
    ui_canvas::{
        ImageSpec, Widget,
        assets::CanvasAssets,
        layout::{Rect, contains, intersect},
    },
};

fn label(
    out: &mut Vec<SidebarDraw>,
    text: &str,
    [x, y]: [f32; 2],
    clip: Rect,
    color: [u8; 3],
    scale: f32,
) {
    let color = super::super::tactical::text_rgba(color);
    for (delta, tint) in [(scale, [0., 0., 0., 1.]), (0., color)] {
        out.push(SidebarDraw::ClippedText {
            role: crate::ui_canvas::FontRole::Body,
            origin: [x.round() + delta, y.round() + delta],
            text: text.into(),
            color: tint,
            scale,
            clip,
        });
    }
}

fn beacon_frame(count: usize, frame: u64, active: Option<bool>) -> Option<u32> {
    if count == 0 {
        return None;
    }
    match active {
        Some(select) => {
            let half = (count / 2).max(1);
            Some((frame % half as u64) as u32 + if select && count >= 2 { half as u32 } else { 0 })
        }
        None => {
            let f = frame % (count as u64 * 4);
            (f < count as u64).then_some(f as u32)
        }
    }
}

struct MarkerArt<'a> {
    assets: &'a mut CanvasAssets,
    out: &'a mut Vec<SidebarDraw>,
    color: [u8; 3],
    frame: u64,
}
impl MarkerArt<'_> {
    fn append(
        &mut self,
        spec: Option<&ImageSpec>,
        point: [f32; 2],
        clip: Rect,
        active: Option<bool>,
        scale: f32,
    ) {
        if !contains(clip, point) {
            return;
        }
        if let Some(spec) = spec
            && let Some([w, h]) = self.assets.image_size(spec)
        {
            let Some(f) = beacon_frame(self.assets.frame_count(spec), self.frame, active) else {
                return;
            };
            let [hw, hh] = [w as f32 * scale * 0.5, h as f32 * scale * 0.5];
            let [x, y] = point;
            let area = [x - hw, y - hh, x + hw, y + hh];
            self.out
                .extend(self.assets.draw(spec, Some(f), area, clip, scale));
        } else {
            label(
                self.out,
                if active == Some(true) { "[!]" } else { "!" },
                point,
                clip,
                self.color,
                scale,
            );
        }
    }
}

impl App {
    /// Render only the local player's own markers. The radar uses its normal
    /// content projection and visibility gates. No visibility query can reveal targets.
    pub(in crate::window) fn append_comms(&mut self, out: &mut Vec<SidebarDraw>, camera: &Camera) {
        let messages = &self.controls.comms;
        if (messages.markers.is_empty() && messages.lines.is_empty() && !messages.editing())
            || self.canvas.modal()
            || !self.comms_allowed()
        {
            return;
        }
        let Some(layout) = self.canvas.layout.as_deref() else {
            return;
        };
        let cfg = &self.canvas.config.comms;
        let clip = layout.tactical;
        let s = layout.scale;
        let color = self
            .visuals
            .config()
            .and_then(|v| v.representative_color(LOCAL_HOUSE.0))
            .unwrap_or([255; 3]);
        let mut art = MarkerArt {
            assets: &mut self.canvas.assets,
            out,
            color,
            frame: self.frame.frame,
        };
        for (index, m) in messages.markers.iter().enumerate() {
            let point = camera.screen(m.point);
            art.append(
                cfg.beacon.as_ref(),
                point,
                clip,
                Some(messages.selected == Some(index)),
                camera.zoom,
            );
            if !m.note.is_empty() && contains(clip, point) {
                label(
                    art.out,
                    &m.note,
                    [point[0] + 8. * s, point[1] + 10. * s],
                    clip,
                    color,
                    s,
                );
            }
        }
        if let Some(map) = self.minimap.as_ref()
            && self.frame.radar_enabled
            && self
                .frame
                .fog
                .as_ref()
                .is_none_or(|f| self.frame.observer == Some(f.observer))
        {
            for p in &layout.nodes {
                if let Some(Widget::Minimap(radar)) =
                    self.canvas.config.node(p.id).map(|n| &n.widget)
                    && !self.canvas.disabled.contains(&p.id)
                {
                    let dst = radar.content_rect(p.rect, s);
                    let clipped = intersect(map.content_rect(dst), p.clip);
                    for m in &messages.markers {
                        art.append(
                            cfg.radar_beacon.as_ref(),
                            map.screen(dst, m.point),
                            clipped,
                            None,
                            s,
                        );
                    }
                    break;
                }
            }
        }
        let x = clip[0] + 10. * s;
        let bottom = clip[3] - 20. * s;
        for (row, (_, text)) in messages.lines.iter().rev().enumerate() {
            label(
                art.out,
                &format!("Local: {text}"),
                [x, bottom - (row + 1) as f32 * 15. * s],
                clip,
                color,
                s,
            );
        }
        if let Some(edit) = &messages.editing {
            let prefix = if edit.marker.is_some() {
                "Beacon"
            } else {
                "Local"
            };
            label(
                art.out,
                &format!("{prefix}: {}{}_", edit.text, edit.preedit),
                [x, bottom],
                clip,
                [255; 3],
                s,
            );
        }
    }
}

#[test]
fn comms_labels_keep_house_ink_and_an_opaque_shadow() {
    let mut draws = Vec::new();
    label(
        &mut draws,
        "Local",
        [1., 2.],
        [0., 0., 120., 80.],
        [147, 89, 211],
        1.,
    );
    let [
        SidebarDraw::ClippedText { color: shadow, .. },
        SidebarDraw::ClippedText { color: ink, .. },
    ] = draws.as_slice()
    else {
        panic!("expected a shadow and local label");
    };
    assert_eq!(*shadow, [0., 0., 0., 1.]);
    assert_eq!(ink.map(|v| (v * 255.).round() as u8), [147, 89, 211, 255]);
}

#[test]
fn beacon_halves_and_radar_pulse_period() {
    assert_eq!(beacon_frame(0, 1, None), None);
    assert_eq!(beacon_frame(8, 5, Some(false)), Some(1));
    assert_eq!(beacon_frame(8, 5, Some(true)), Some(5));
    assert_eq!(beacon_frame(3, 2, None), Some(2));
    for t in 3..12 {
        assert_eq!(beacon_frame(3, t, None), None);
    }
    assert_eq!(beacon_frame(3, 12, None), Some(0));
}
