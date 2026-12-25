// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Reactions are indexed once per visible event, never by scanning
//! entities around a source or consulting unobserved combat state.
use super::{Cue, Entity, Point};
use crate::visuals::{ImpactStyle, Rock, Shake};
use std::collections::{HashMap, HashSet};

const MAX_IMPACTS: usize = 256;
const MAX_LINKS: usize = 16384;

#[derive(Default)]
pub(super) struct Feedback {
    seen: HashSet<(u64, u32)>,
    current: Vec<(Cue, ImpactStyle)>,
    dropped: usize,
}
impl Feedback {
    pub fn begin(&mut self, now: u64) {
        self.current.clear();
        self.dropped = 0;
        self.seen.retain(|(frame, _)| *frame == now);
    }
    pub fn push(&mut self, cue: Cue, style: ImpactStyle) {
        if self.seen.len() >= MAX_IMPACTS {
            self.dropped += 1;
        } else if self.seen.insert((cue.frame, cue.sequence)) {
            self.current.push((cue, style));
        }
    }
    pub fn shakes(&self) -> impl Iterator<Item = (Point, Shake, u32)> + '_ {
        self.current.iter().filter_map(|(c, s)| {
            Some((
                super::cue_effects::cue_point(c.kind)?,
                s.shake?,
                c.sequence ^ c.frame as u32,
            ))
        })
    }
}

type Cell = (i32, i32, u16);
#[derive(Clone, Default)]
pub(super) struct Grid {
    heads: HashMap<Cell, usize>,
    links: Vec<(usize, Option<usize>)>,
    hits: Vec<(Point, Rock, [f32; 2])>,
}

fn delta(a: i64, b: i64) -> f32 {
    (i128::from(a) - i128::from(b)) as f32 / 4_294_967_296.
}

impl Grid {
    pub fn index(&mut self, feedback: &Feedback, prior: impl Fn(&Cue) -> Option<Entity>) -> usize {
        self.heads.clear();
        self.links.clear();
        self.hits.clear();
        let mut dropped = feedback.dropped;
        for &(cue, style) in &feedback.current {
            let Some(rock) = style.rock else { continue };
            let Some(pose) = super::cue_effects::cue_pose(cue.kind) else {
                continue;
            };
            let point = pose.position;
            let [cx, cy] = [point.x, point.y].map(|v| (v >> 32) as i32);
            let r = i32::from(rock.cells);
            if self.links.len() + (2 * r + 1).pow(2) as usize > MAX_LINKS {
                dropped += 1;
                continue;
            }
            let direction = prior(&cue)
                .and_then(|e| {
                    let [x, y] = [delta(point.x, e.x), delta(point.y, e.y)];
                    let len = x.hypot(y);
                    if len > 0. {
                        Some([x / len, y / len])
                    } else {
                        None
                    }
                })
                .unwrap_or([0., 0.]);
            let id = self.hits.len();
            self.hits.push((point, rock, direction));
            for y in cy.saturating_sub(r)..=cy.saturating_add(r) {
                for x in cx.saturating_sub(r)..=cx.saturating_add(r) {
                    let last = self.heads.insert((x, y, pose.surface_id), self.links.len());
                    self.links.push((id, last));
                }
            }
        }
        dropped
    }

    pub fn impulse(&self, e: &Entity, weight: f32) -> [f32; 2] {
        let mut out = [0.; 2];
        if self.links.is_empty() {
            return out;
        }
        let mut at = self
            .heads
            .get(&((e.x >> 32) as i32, (e.y >> 32) as i32, e.surface_id))
            .copied();
        while let Some(i) = at {
            let (id, next) = self.links[i];
            at = next;
            let (point, rock, axis) = self.hits[id];
            let (dx, dy) = (delta(e.x, point.x), delta(e.y, point.y));
            let dist = dx.hypot(dy).hypot(delta(e.z, point.z));
            let force = (1. - dist * rock.falloff).max(0.) * rock.radians / weight;
            if force < rock.minimum {
                continue;
            }
            let x = dx + axis[0] * rock.center_offset;
            let y = dy + axis[1] * rock.center_offset;
            let length = x.hypot(y);
            if length > 0. {
                let magnitude = force.min(rock.limit) * (65536. / std::f32::consts::TAU);
                out[0] += magnitude * (x / length);
                out[1] += magnitude * (y / length);
            }
        }
        out
    }
}
