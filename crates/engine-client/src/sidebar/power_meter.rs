// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only supply and demand bindings.
use engine_render_proto::ui::CounterValue;
use engine_schema::CounterId;

pub(crate) fn ratio(value: i64, other: i64) -> f32 {
    let value = value.max(0);
    let other = other.max(0);
    (value as f64 / value.max(other).max(1) as f64) as f32
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PowerMeterConfig {
    pub supply: CounterId,
    pub demand: CounterId,
    pub offline: Option<CounterId>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PowerReading {
    pub supply: i64,
    pub demand: i64,
    pub supply_ratio: f32,
    pub demand_ratio: f32,
    pub low: bool,
}

pub(crate) fn supply_demand(
    supply: CounterId,
    demand: CounterId,
    offline: Option<CounterId>,
    read: impl Fn(CounterId) -> Option<i64>,
) -> Option<(i64, i64)> {
    let supply = read(supply)?;
    let demand = read(demand)?;
    if supply < 0 || demand < 0 {
        return None;
    }
    let disabled = match offline {
        Some(id) => read(id)? > 0,
        None => false,
    };
    Some((if disabled { 0 } else { supply }, demand))
}

impl PowerMeterConfig {
    pub fn reading(self, resources: &[CounterValue]) -> Option<PowerReading> {
        let find = |id: CounterId| {
            resources
                .iter()
                .find(|value| value.counter == id.0)
                .map(|value| value.value)
        };
        let (supply, demand) = supply_demand(self.supply, self.demand, self.offline, find)?;
        Some(PowerReading {
            supply,
            demand,
            supply_ratio: ratio(supply, demand),
            demand_ratio: ratio(demand, supply),
            low: supply < demand,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(counter: u32, value: i64) -> CounterValue {
        CounterValue {
            counter,
            value,
            min: 0,
            max: i64::MAX,
        }
    }

    #[test]
    fn readings_cover_surplus_shortage_zero_and_unknown() {
        let config = PowerMeterConfig {
            supply: CounterId(1),
            demand: CounterId(2),
            offline: None,
        };
        let reading = |supply, demand| {
            config
                .reading(&[value(1, supply), value(2, demand)])
                .unwrap()
        };
        let offline = PowerMeterConfig {
            offline: Some(CounterId(3)),
            ..config
        };
        for (flag, expected) in [(0, 100), (1, 0)] {
            let projected = offline
                .reading(&[value(1, 100), value(2, 50), value(3, flag)])
                .unwrap();
            assert_eq!(projected.supply, expected);
            assert_eq!(projected.low, flag > 0);
        }
        let normal = reading(100, 50);
        assert_eq!(
            (normal.supply_ratio, normal.demand_ratio, normal.low),
            (1.0, 0.5, false)
        );
        let low = reading(50, 100);
        assert_eq!(
            (low.supply_ratio, low.demand_ratio, low.low),
            (0.5, 1.0, true)
        );
        let zero = reading(0, 0);
        assert_eq!(
            (zero.supply_ratio, zero.demand_ratio, zero.low),
            (0.0, 0.0, false)
        );
        assert!(config.reading(&[value(1, 1)]).is_none());
        assert!(config.reading(&[value(1, -1), value(2, 1)]).is_none());
    }
}
