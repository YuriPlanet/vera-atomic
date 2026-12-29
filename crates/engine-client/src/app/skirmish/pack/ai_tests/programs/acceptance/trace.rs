// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Offline observer only. Never feeds paths or opponent information to the AI.
use super::*;
use std::fs::File;
use std::io::BufWriter;

#[derive(Default)]
struct Role {
    history: Vec<usize>,
    exit: Option<&'static str>,
    last: String,
}

pub(super) struct Battle {
    roles: [Role; 2],
    log: Option<BufWriter<File>>,
}

impl Battle {
    pub(super) fn new(case: &Case<'_>, negative: bool, out: Option<&std::path::Path>) -> Self {
        let log=out.filter(|_|!negative).map(|dir|{
            let mut f=BufWriter::new(File::create(dir.join(format!("{}.steps.tsv",case.id))).unwrap());
            writeln!(f,"frame\trole\tstep\taction\tstate\tlastProgress\ttarget\tdestination\tunits(id,cell,order,pathLength,goal,cast,distanceSquared)\tseats\tcommandsAndReceipts").unwrap();
            f
        });
        Self {
            roles: Default::default(),
            log,
        }
    }

    pub(super) fn record(&mut self, h: &SessionHost, case: &Case<'_>, a: &arena::Actors) -> bool {
        let sim = h.sim();
        let frame = sim.frame();
        for (primary, reason) in h.ai_departures() {
            let i = usize::from(!primary);
            if self.roles[i].exit.is_none() {
                self.roles[i].exit = Some(reason);
                if let Some(f) = &mut self.log {
                    writeln!(f, "{frame}\t{i}\t-\t-\t{reason}\t-\t-\t-\t-\t-\t-").unwrap();
                }
            }
        }
        for m in h.ai_missions() {
            let i = usize::from(!m.primary);
            let role = &mut self.roles[i];
            let action = case.scripts[i].get(m.step).copied().unwrap_or("end");
            if role.history.last() != Some(&m.step) {
                if role.history.contains(&m.step) {
                    role.exit = Some("loop");
                }
                role.history.push(m.step);
            }
            if action == "Hold" && m.dispatched.is_some() {
                role.exit = Some("hold");
            }
            if action == "end" {
                role.exit = Some("end");
            }
            if let Some(f) = &mut self.log {
                let goal = m.destination.or_else(|| {
                    m.target
                        .and_then(|v| sim.position(v))
                        .map(|p| p.cell_floor())
                });
                let mut moving = false;
                let mut casting = false;
                let roster = m
                    .roster
                    .iter()
                    .map(|&id| {
                        let cell = sim.position(id).map(|v| v.cell_floor());
                        let debug = sim.debug_movement(id);
                        let path = debug.as_ref().map_or(0, |v| v.path.len());
                        let order = debug.as_ref().and_then(|v| v.order);
                        let dest = debug.and_then(|v| v.goal).map(|v| v.cell);
                        let casts = sim.cast_sessions(id).len();
                        moving |= path > 0;
                        casting |= casts > 0;
                        let d2 = cell.zip(goal).map(|(v, g)| {
                            u64::from(v.x.abs_diff(g.x)).pow(2)
                                + u64::from(v.y.abs_diff(g.y)).pow(2)
                        });
                        (id, cell, order, path, dest, casts, d2)
                    })
                    .collect::<Vec<_>>();
                let seats = a
                    .hosts
                    .iter()
                    .flat_map(|&id| {
                        (0..sim.container_templates(id).count())
                            .filter_map(move |n| sim.seat_handle(id, n).map(|v| (id, v)))
                    })
                    .collect::<Vec<_>>();
                let state = role.exit.unwrap_or(if !m.started {
                    "recruit"
                } else if casting {
                    "casting"
                } else if moving {
                    "moving"
                } else if m.target.is_some() {
                    "target"
                } else if m.dispatched.is_some() {
                    "dispatched"
                } else {
                    "select"
                });
                let commands = h.ai_commands().collect::<Vec<_>>();
                let row = format!(
                    "{i}\t{}\t{action}\t{state}\t{}\t{:?}\t{:?}\t{roster:?}\t{seats:?}\t{commands:?}",
                    m.step, m.last_progress, m.target, m.destination
                );
                if row != role.last || !commands.is_empty() {
                    writeln!(f, "{frame}\t{row}").unwrap();
                    role.last = row;
                }
            }
        }
        self.roles[..case.squads.len()]
            .iter()
            .all(|r| r.exit.is_some())
    }

    pub(super) fn result(&self, i: usize) -> &'static str {
        let r = &self.roles[i];
        r.exit
            .unwrap_or(if r.history.is_empty() { "-" } else { "window" })
    }
    pub(super) fn steps(&self, i: usize) -> String {
        self.roles[i]
            .history
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }
}
