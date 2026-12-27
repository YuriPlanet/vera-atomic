// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Encode for DepotSelector {
    fn encode(&self, out: &mut Vec<u8>) {
        match (self.link, self.return_empty) {
            (None, _) => 1u8,
            (Some(_), false) => 2,
            (Some(_), true) => 3,
        }
        .encode(out);
        self.filter.encode(out);
        if let Some(link) = self.link {
            link.encode(out);
            if self.return_empty {
                self.recall_tag.encode(out);
            }
        }
    }
}
impl Decode for DepotSelector {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let kind = u8::decode(r)?;
        if !matches!(kind, 1..=3) {
            return Err("invalid depot selector");
        }
        Ok(Self {
            filter: Decode::decode(r)?,
            link: (kind >= 2).then(|| DataLinkId::decode(r)).transpose()?,
            return_empty: kind == 3,
            recall_tag: if kind == 3 { Decode::decode(r)? } else { None },
        })
    }
}
record!(DockDef { offset, reverse });
impl Encode for RouteStarts {
    fn encode(&self, out: &mut Vec<u8>) {
        (u8::from(self.on_spawn)
            | (u8::from(self.on_idle_guard) << 1)
            | (u8::from(self.rescan_after_unload) << 2)
            | (u8::from(self.search_radius.is_some()) << 3))
            .encode(out);
        if let Some(radius) = self.search_radius {
            radius.encode(out);
        }
    }
}
impl Decode for RouteStarts {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let bits = u8::decode(r)?;
        if bits & !15 != 0 {
            return Err("unknown route start policy");
        }
        Ok(Self {
            on_spawn: bits & 1 != 0,
            on_idle_guard: bits & 2 != 0,
            rescan_after_unload: bits & 4 != 0,
            search_radius: (bits & 8 != 0).then(|| u16::decode(r)).transpose()?,
        })
    }
}

record!(RouteCycleDef {
    source,
    counters,
    depot,
    signal,
    period,
    starts,
    dock,
    load_ticks,
    unload_ticks,
    continue_radius,
    shared_capacity,
    mix_resources,
    return_motion,
    transfer_range
});
