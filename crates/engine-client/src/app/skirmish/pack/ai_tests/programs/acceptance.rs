// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One isolated battle per imported candidate, using only the compiled native
//! library. No campaign identifiers or synthetic orders enter the AI.
use super::*;
use crate::ini::Section;
use engine_map::{StaticMap, TerrainCell};
use engine_sim::{HouseSetup, InitialEntitySpawn, InitialScene};
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::{Arc, LazyLock};

mod arena;
mod trace;

type Library = BTreeMap<String, Section>;
fn field<'a>(s: &'a Section, key: &str) -> &'a str {
    s.fields.get(key).map_or("", |(_, v)| v)
}

struct Case<'a> {
    id: &'a str,
    tactic: &'a Section,
    squads: Vec<&'a str>,
    members: Vec<&'a str>,
    scripts: Vec<Vec<&'a str>>,
}

impl<'a> Case<'a> {
    fn new(id: &'a str, t: &'a Section, book: &'a Library) -> Self {
        let mut squads = Vec::new();
        let mut members = Vec::new();
        let mut scripts = Vec::new();
        for name in [field(t, "Primary"), field(t, "Secondary")] {
            if name.is_empty() {
                continue;
            }
            if squads.first() == Some(&name) && field(&book[&format!("Squad:{name}")], "Max") == "1"
            {
                continue;
            }
            squads.push(name);
            let s = &book[&format!("Squad:{name}")];
            let force = &book[&format!("Force:{}", field(s, "Force"))];
            for term in field(force, "Members").split("Count(").skip(1) {
                let (unit, count) = term.split_once(')').unwrap().0.split_once(',').unwrap();
                members.extend(std::iter::repeat_n(unit, count.parse().unwrap()));
            }
            let script = &book[&format!("Script:{}", field(s, "Script"))];
            scripts.push(
                (0..script.fields.len())
                    .map(|i| field(script, &i.to_string()))
                    .collect(),
            );
        }
        Self {
            id,
            tactic: t,
            squads,
            members,
            scripts,
        }
    }

    fn masked(&self) -> bool {
        field(self.tactic, "Difficulties") == "0"
    }

    fn profile(&self, src: &str, base: &Section, probe: bool) -> String {
        let mut text = src.split_once("[Order:").unwrap().0.to_owned();
        if probe && self.masked() {
            // Only in this candidate's independent positive control.
            let start = text.find(&format!("[Tactic:{}]", self.id)).unwrap();
            let start =
                start + text[start..].find("Difficulties=0").unwrap() + "Difficulties=".len();
            text.replace_range(start..start + 1, "7");
        }
        if probe && field(self.tactic, "Require").contains(",LE,") {
            let gate = field(self.tactic, "Require");
            let start = text.find(&format!("[Tactic:{}]", self.id)).unwrap();
            let start = start + text[start..].find(gate).unwrap();
            text.replace_range(start..start + gate.len(), "Opponent");
        }
        let mask = field(self.tactic, "Difficulties").parse::<u8>().unwrap();
        let difficulty = if mask == 0 { 1 } else { mask.trailing_zeros() };
        let faction = field(self.tactic, "Faction");
        let country = field(self.tactic, "Country");
        text.push_str(&format!("[Commander:0]\nFaction={faction}\nDifficulty={difficulty}\nTactics={}\nInitialDelay=8\nTeamInterval=100000\nProduce=no\n",self.id));
        if !country.is_empty() {
            text.push_str(&format!("Country={country}\n"));
        }
        for (key, (_, value)) in &base.fields {
            if !matches!(
                key.as_str(),
                "Country"
                    | "Faction"
                    | "Difficulty"
                    | "Tactics"
                    | "Orders"
                    | "InitialDelay"
                    | "TeamInterval"
                    | "Produce"
                    | "Scout"
                    | "Providers"
                    | "Structures"
                    | "Hunt"
                    | "QuietTime"
                    | "Sell"
            ) {
                text.push_str(&format!("{key}={value}\n"));
            }
        }
        text
    }
}

#[derive(Default)]
struct Evidence {
    full: bool,
    steps: [usize; 2],
    success: bool,
    accepted: usize,
    denied: usize,
    orders: Vec<&'static str>,
    moved: bool,
    gathering: bool,
    wounded: bool,
    captured: bool,
    cargo: usize,
    deployed: bool,
    spent: bool,
    ready: bool,
}

impl Evidence {
    fn effective(&self) -> bool {
        self.moved || self.wounded || self.captured || self.cargo > 0 || self.deployed || self.spent
    }
    fn observe(&mut self, h: &SessionHost, case: &Case<'_>, arena: &arena::Actors) {
        let active = h.ai_missions();
        self.full |= active.len() == case.squads.len()
            && active
                .iter()
                .zip(&case.squads)
                .enumerate()
                .all(|(i, (m, &name))| m.squad == name && m.primary == (i == 0))
            && active.iter().map(|m| m.members).sum::<usize>() == case.members.len();
        for m in active {
            let i = usize::from(!m.primary);
            assert_eq!(case.squads[i], m.squad, "{}", case.id);
            self.steps[i] = self.steps[i].max(m.step);
            self.success |= i == 0 && m.success;
        }
        for (cmd, error) in h.ai_commands() {
            if error.is_some() {
                self.denied += 1;
                continue;
            }
            self.accepted += 1;
            let name = match cmd {
                Command::Move { .. } => "move",
                Command::AttackMove { .. } => "advance",
                Command::MoveWithThreatAvoidance { .. } => "route",
                Command::Attack { .. } => "attack",
                Command::Guard { .. } => "guard",
                Command::RequestAbility { .. } => "request",
                Command::SelectAbilityTarget { .. } => "aim",
                Command::DispatchAbility { .. } => "cast",
                _ => "other",
            };
            if !self.orders.contains(&name) {
                self.orders.push(name);
            }
        }
        let sim = h.sim();
        for &(id, cell, template) in &arena.team {
            self.gathering |= sim.gather_resource(id).is_some();
            self.moved |= sim.position(id).is_some_and(|v| v.cell_floor() != cell);
            self.deployed |= sim.template(id).is_some_and(|v| v != template);
        }
        for &(id, hp) in &arena.targets {
            self.wounded |= !sim.is_alive(id) || sim.health(id).is_some_and(|v| v.0 < hp);
            self.captured |= sim.owner(id) == Some(PLAYER);
        }
        for &id in &arena.hosts {
            self.cargo = self.cargo.max(sim.container_templates(id).count());
        }
        for &(id, counter) in &arena.stock {
            self.spent |= self.ready && sim.counter(ScopeTarget::Entity(id), counter) == Some(1);
            self.ready |= sim.counter(ScopeTarget::Entity(id), counter) == Some(2);
        }
    }
}

fn trial(case: &Case<'_>, profile: &str, negative: bool, out: Option<&std::path::Path>) -> String {
    let mut h = case.session();
    let plan = AiPlan::compile("matrix", profile, h.rules(), h.symbols(), 3);
    if negative && case.masked() {
        assert_eq!(plan.err().unwrap().message, "no tactics for commander");
    } else {
        h.configure_ai(Some(plan.unwrap())).unwrap();
    }
    h.start_recording().unwrap();
    let actors = case.prepare(&mut h);
    let mut e = Evidence::default();
    let charged = field(case.tactic, "Require").starts_with("Charged,");
    let mut trace = trace::Battle::new(case, negative, out);
    let limit = if negative { 48 } else { 16000 };
    for _ in 0..limit {
        h.step(&[]).unwrap();
        e.observe(&h, case, &actors);
        if !negative && e.full && trace.record(&h, case, &actors) && e.effective() {
            break;
        }
    }
    let replay = h.finish_recording().unwrap();
    let hash = h.sim().state_hash();
    assert_eq!(
        h.verify(&replay).unwrap().last(),
        Some(&hash),
        "{}",
        case.id
    );
    if let Some(path) = out {
        let suffix = if negative { "-negative" } else { "" };
        replay
            .write_file(path.join(format!("{}{suffix}.vareplay", case.id)))
            .unwrap();
    }
    if negative {
        assert!(
            !e.full && e.accepted == 0 && e.denied == 0 && h.ai_missions().is_empty(),
            "{}",
            case.id
        );
    } else {
        assert!(e.full, "{} incomplete primary/secondary", case.id);
        assert_eq!(e.denied, 0, "{} rejected orders", case.id);
        assert!(
            e.accepted > 0 || (e.gathering && e.steps[0] == case.scripts[0].len()),
            "{} no effective order",
            case.id
        );
        assert!(e.effective(), "{} no observable effect", case.id);
        for (role, script) in case.scripts.iter().enumerate() {
            if script
                .iter()
                .take(e.steps[role])
                .any(|step| step.starts_with("Board,"))
            {
                assert!(
                    e.cargo > 0,
                    "{} advanced boarding without a passenger",
                    case.id
                );
            }
        }
        if charged {
            assert!(e.spent, "{} device did not fire", case.id);
        }
        if field(case.tactic, "Require").starts_with("Neutral,") {
            assert!(e.captured, "{} neutral site not captured", case.id);
        }
    }
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{hash:016x}\t{}\t{}\t{}\t{}",
        case.id,
        if negative {
            "masked"
        } else if case.masked() {
            "probe"
        } else {
            "normal"
        },
        field(case.tactic, "Require"),
        case.squads.join(","),
        case.members.len(),
        e.full,
        e.steps[0],
        e.steps[1],
        e.success,
        e.accepted,
        e.denied,
        e.orders.join(","),
        e.moved,
        e.wounded,
        e.captured,
        e.cargo,
        e.deployed,
        e.spent,
        e.gathering,
        replay.frame_count(),
        trace.result(0),
        trace.result(1),
        trace.steps(0),
        trace.steps(1)
    )
}

#[test]
fn m11_candidate_battles() {
    let Some(file) = std::env::var_os("VERA_M11_IMPORT") else {
        return;
    };
    let src = std::fs::read_to_string(file).unwrap();
    let sections = crate::ini::sections("native", &src, 4096).unwrap();
    let ids: Vec<_> = sections
        .iter()
        .filter_map(|s| s.name.strip_prefix("Tactic:").map(str::to_owned))
        .collect();
    assert_eq!(ids.len(), 165);
    let book: Library = sections.into_iter().map(|s| (s.name.clone(), s)).collect();
    let out = std::env::var_os("VERA_M11_OUT").map(PathBuf::from);
    let mut file=out.as_ref().map(|dir|{
        std::fs::create_dir_all(dir).unwrap();
        let mut f=std::fs::File::create(dir.join("battles.tsv")).unwrap();
        writeln!(f,"id\tmode\trequire\tsquads\tsize\tfull\tpc1\tpc2\tsuccess\taccepted\tdenied\torders\tmoved\tdamaged\tcaptured\tseats\tdeployed\tspent\tgathering\tframes\thash\texit1\texit2\tsteps1\tsteps2").unwrap();
        f
    });
    let filter = std::env::var("VERA_M11_CASE").ok();
    let selected: Vec<_> = ids
        .iter()
        .filter(|id| {
            filter
                .as_ref()
                .is_none_or(|list| list.split(',').any(|v| v == *id))
        })
        .collect();
    if let Some(list) = filter {
        assert_eq!(
            selected.len(),
            list.split(',').count(),
            "unknown or repeated case"
        );
    }
    let run = |id: &String| {
        let case = Case::new(id, &book[&format!("Tactic:{id}")], &book);
        let mut rows = Vec::new();
        for probe in [false, true]
            .into_iter()
            .take(1 + usize::from(case.masked()))
        {
            let profile = case.profile(&src, &book["Commander:0"], probe);
            let row = trial(&case, &profile, case.masked() && !probe, out.as_deref());
            eprintln!("{row}");
            rows.push(row);
        }
        rows
    };
    // Only the read-only map and rules are shared. Keep publication in source order.
    let n = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    let mut rows = std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..n)
            .map(|i| {
                let iter = selected.iter().enumerate().skip(i).step_by(n);
                let run = &run;
                scope.spawn(move || iter.map(|(j, id)| (j, run(id))).collect::<Vec<_>>())
            })
            .collect();
        jobs.into_iter()
            .flat_map(|job| job.join().unwrap())
            .collect::<Vec<_>>()
    });
    rows.sort_by_key(|r| r.0);
    if selected.len() == ids.len() {
        assert_eq!(rows.iter().filter(|(_, r)| r.len() == 2).count(), 7);
    }
    if let Some(f) = &mut file {
        for (_, group) in rows {
            for row in group {
                writeln!(f, "{row}").unwrap();
            }
        }
    }
}
