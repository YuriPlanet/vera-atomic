// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, deterministic starting forces. The final spawns and balances are
//! ordinary setup commands, so playback never has to run this sampler.
use super::*;
use crate::app::cncnet::pack::Recruit;
use engine_schema::TemplateId;
use std::collections::BTreeMap;

struct Start {
    house: HouseId,
    origin: CellCoord,
    bases: Vec<(TemplateId, CellCoord)>,
    main: Vec<Recruit>,
    reserve: Vec<Recruit>,
    spacing: u32,
    max_radius: u32,
    state: u64,
}

fn budget(prices: BTreeMap<u32, i64>, count: u32) -> io::Result<i64> {
    let n = prices.len() as i128;
    if n == 0 || count == 0 {
        return Ok(0);
    }
    let sum: i128 = prices.into_values().map(i128::from).sum();
    i64::try_from(((sum + n / 2) / n) * i128::from(count))
        .map_err(|_| io::Error::other("opening force budget overflow"))
}

struct Field<'a> {
    rules: &'a engine_schema::Rules,
    map: &'a StaticMap,
    occupied: BTreeSet<CellCoord>,
    claims: BTreeMap<CellCoord, engine_sim::GroundReservation>,
    origins: &'a [CellCoord],
}

impl Field<'_> {
    fn claim(&mut self, start: &Start, template: TemplateId, cell: CellCoord) -> bool {
        if self.map.is_playable(cell) != Some(true)
            || self.occupied.contains(&cell)
            || (cell != start.origin && self.origins.contains(&cell))
            || start.bases.iter().any(|(_, base)| {
                base.x.abs_diff(cell.x).max(base.y.abs_diff(cell.y)) < start.spacing
            })
        {
            return false;
        }
        let Some(terrain) = self.map.cell(cell) else {
            return false;
        };
        engine_sim::template_terrain_allows_cell(self.rules, template, terrain, false)
            && engine_sim::template_clearance_allows_cell(self.rules, template, self.map, cell)
            && self.claims.entry(cell).or_default().reserve(
                start.house,
                self.rules.templates()[template.0 as usize].sub_cell_slots,
            )
    }

    fn place(
        &mut self,
        start: &Start,
        template: TemplateId,
        first_radius: u32,
        mut state: u64,
    ) -> Option<CellCoord> {
        // The center is tried before the authored search radius. The second
        // pass scatters at most one cell around each of the eight rays.
        if self.claim(start, template, start.origin) {
            return Some(start.origin);
        }
        let bounds = self.map.playable_bounds()?;
        let min = bounds.min();
        let max_x = min.x.saturating_add(bounds.width() as i32 - 1);
        let max_y = min.y.saturating_add(bounds.height() as i32 - 1);
        const DIRECTIONS: [(i32, i32); 8] = [
            (0, -1),
            (1, -1),
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
        ];
        for radius in first_radius as i32..=start.max_radius as i32 {
            state = engine_math::mix_u64(state);
            let begin = state as usize % DIRECTIONS.len();
            for scatter in [false, true] {
                for step in 0..DIRECTIONS.len() {
                    let (dx, dy) = DIRECTIONS[(begin + step) % DIRECTIONS.len()];
                    let mut cell = CellCoord {
                        x: start
                            .origin
                            .x
                            .saturating_add(dx * radius)
                            .clamp(min.x, max_x),
                        y: start
                            .origin
                            .y
                            .saturating_add(dy * radius)
                            .clamp(min.y, max_y),
                    };
                    if scatter {
                        state = engine_math::mix_u64(state);
                        let offset = |bits: u64| (bits & 1) as i32 - ((bits >> 1) & 1) as i32;
                        cell.x = cell.x.saturating_add(offset(state)).clamp(min.x, max_x);
                        cell.y = cell
                            .y
                            .saturating_add(offset(state >> 2))
                            .clamp(min.y, max_y);
                    }
                    if cell != start.origin && self.claim(start, template, cell) {
                        return Some(cell);
                    }
                }
            }
        }
        None
    }
}

impl Start {
    fn choose(&mut self, remaining: i64, threshold: i64) -> Recruit {
        self.state = engine_math::mix_u64(self.state);
        let choices = if self.reserve.is_empty() || (remaining > threshold && !self.main.is_empty())
        {
            &self.main
        } else {
            &self.reserve
        };
        choices[(self.state % choices.len() as u64) as usize]
    }
}

pub(super) fn assemble(
    pack: &Pack,
    config: &MatchConfig,
    room: &Room,
    map: &StaticMap,
    origins: &[CellCoord],
    occupied: BTreeSet<CellCoord>,
    setup: &mut Vec<Command>,
) -> io::Result<usize> {
    let mut spawn_count = 0;
    let mut field = Field {
        map,
        occupied,
        claims: BTreeMap::new(),
        origins,
        rules: &pack.compiled.rules,
    };
    let money = pack.money_counter()?;
    let def = &pack.compiled.rules.counters()[money.0 as usize];
    let defaults = &pack.forces;
    let count = config.unit_count.unwrap_or(defaults.default_count);
    let initial_credits = config
        .credits
        .or(defaults.default_credits)
        .map_or(def.initial, i64::from);
    let mut starts = Vec::with_capacity(config.players.len());
    let mut prices = BTreeMap::new();
    // Reserve every active player's bases before selecting any extra forces.
    for (index, (player, &origin)) in config.players.iter().zip(origins).enumerate() {
        let side = pack.side(player.side)?;
        let roster = pack.roster(side, room.tech_level)?;
        if count != 0 && roster.is_empty() {
            return Err(io::Error::other(format!(
                "Side:{} has no eligible starting forces at this TechLevel",
                player.side
            )));
        }
        prices.extend(roster.iter().map(|r| (r.template.0, r.price)));
        let (reserve, main) = roster.into_iter().partition(|r| r.reserve);
        let mut start = Start {
            house: HouseId(index as u32),
            origin,
            bases: Vec::new(),
            main,
            reserve,
            spacing: side.base_spacing,
            max_radius: side.max_radius.unwrap_or(defaults.max_radius),
            state: (u64::from(config.seed) << 32) | player.slot as u64,
        };
        if room.with_bases {
            spawn_count = checked_spawn_count(spawn_count, side.base.len())?;
            for name in &side.base {
                let template = pack.starting_template(name)?;
                let cell = field
                    .place(&start, template, defaults.base_start_radius, start.state)
                    .ok_or_else(|| io::Error::other(format!("no free starting cell for {name}")))?;
                start.bases.push((template, cell));
            }
        }
        starts.push(start);
    }
    let total = budget(prices, count)?;
    let threshold = total / i64::from(defaults.reserve_divisor);
    for mut start in starts {
        let house = start.house;
        let mut remaining = total;
        let mut attempts = defaults.retry_limit;
        let mut spawns = Vec::new();
        while remaining > 0 && attempts > 0 {
            let item = start.choose(remaining, threshold);
            let Some(cell) = field.place(
                &start,
                item.template,
                defaults.start_radius,
                engine_math::mix_u64(start.state),
            ) else {
                attempts -= 1;
                continue;
            };
            spawn_count = checked_spawn_count(spawn_count, 1)?;
            spawns.push((item.template, cell));
            // The last successful purchase may exceed the remainder. Never
            // debit this excess from the player's ordinary starting money.
            remaining -= item.price;
        }
        let credits = initial_credits
            .checked_add(remaining.max(0))
            .ok_or_else(|| io::Error::other("opening credits overflow"))?;
        let delta = crate::app::scenario::scene::initial_house_delta(def, credits)
            .map_err(|reason| io::Error::other(format!("MoneyCounter: {reason}")))?;
        setup.push(Command::AddCounter {
            target: ScopeTarget::House(house),
            counter: money,
            delta,
        });
        setup.extend(
            start
                .bases
                .into_iter()
                .chain(spawns)
                .map(|(template, cell)| Command::Spawn {
                    template,
                    house,
                    position: Position {
                        x: center_coordinate(cell.x),
                        y: center_coordinate(cell.y),
                    },
                }),
        );
    }
    Ok(spawn_count)
}
