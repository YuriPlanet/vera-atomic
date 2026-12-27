// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One byte of presence bits for the optional seed counter and empty-search callback.
use super::*;

const SEED: u8 = 1;
const SIGNAL: u8 = 2;

impl Encode for CellPlacementDef {
    fn encode(&self, out: &mut Vec<u8>) {
        self.span.encode(out);
        self.template.encode(out);
        self.alternate.encode(out);
        self.house.encode(out);
        self.land_types.encode(out);
        self.count_tag.encode(out);
        self.max_existing.encode(out);
        self.max_candidates.encode(out);
        self.seed.encode(out);
        let mut fields = 0;
        if self.seed_counter.is_some() {
            fields |= SEED;
        }
        if self.no_cell_signal.is_some() {
            fields |= SIGNAL;
        }
        fields.encode(out);
        if let Some(id) = self.seed_counter {
            id.encode(out);
        }
        if let Some(id) = self.no_cell_signal {
            id.encode(out);
        }
        self.order.encode(out);
    }
}
impl Decode for CellPlacementDef {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let span = Decode::decode(r)?;
        let template = Decode::decode(r)?;
        let alternate = Decode::decode(r)?;
        let house = Decode::decode(r)?;
        let land_types = Decode::decode(r)?;
        let count_tag = Decode::decode(r)?;
        let max_existing = Decode::decode(r)?;
        let max_candidates = Decode::decode(r)?;
        let seed = Decode::decode(r)?;
        let fields = u8::decode(r)?;
        if fields & !(SEED | SIGNAL) != 0 {
            return Err("invalid cell placement options");
        }
        Ok(Self {
            span,
            template,
            alternate,
            house,
            land_types,
            count_tag,
            max_existing,
            max_candidates,
            seed,
            seed_counter: (fields & SEED != 0)
                .then(|| Decode::decode(r))
                .transpose()?,
            no_cell_signal: (fields & SIGNAL != 0)
                .then(|| Decode::decode(r))
                .transpose()?,
            order: Decode::decode(r)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile_ini;

    const INI: &str = "[Counter:Bonus]\nScope=House\nMin=0\nMax=999\nInitial=0\n[Entity:Delivery]\n\
        [CellPlacement:Land]\nTemplate=Delivery\nHouse=1\nLandTypes=Clear\nCountTag=Delivery\nMaxExisting=3\nMaxCandidates=8\nSeed=0\nOrder=NearSubject\nNoCellSignal=Refund\n\
        [Event:Refund]\nGlobal=yes\nEvent=OnCustomSignal(Refund)\nEffect=Eff_AddCounter(OwnerHouse,Bonus,90)\n\
        [Event:Wrong]\nGlobal=yes\nEvent=OnSpawn\nEffect=Eff_AddCounter(OwnerHouse,Bonus,1)\n";

    #[test]
    fn no_cell_signal_checks_house_context_for_every_listener() {
        for bad in [
            INI.replace("NoCellSignal=Refund", "NoCellSignal=Gone"),
            INI.replace("NoCellSignal=Refund", "NoCellSignal=Wrong"),
            INI.replace("Global=yes", "Global=no"),
            INI.replace(
                "Eff_AddCounter(OwnerHouse,Bonus,90)",
                "Eff_DestroyEntity(Self)",
            ),
            INI.replace("Event=OnSpawn", "Event=OnCustomSignal(Refund)")
                .replace(
                    "Eff_AddCounter(OwnerHouse,Bonus,1)",
                    "Eff_DestroyEntity(Target)",
                ),
            INI.replace(
                "Seed=0\nOrder=NearSubject",
                "Span.Axis=X\nSpan.Endpoint=Delivery",
            )
            .replace("House=1", "House=OwnerHouse"),
        ] {
            assert!(compile_ini("bad", &bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn no_cell_signal_validates_compact_flags_and_binary_dispatch() {
        let compiled = compile_ini("test", INI).unwrap();
        let decode = super::super::super::decode::decode_tables;
        let mut bytes = compiled.rules.to_bytes();
        let p = compiled.rules.cell_placements[0];
        assert_eq!(p.no_cell_signal, Some(EventId(0)));
        assert_eq!(decode(&bytes).unwrap().cell_placements, [p]);
        let mut record = Vec::new();
        p.encode(&mut record);
        let end = bytes
            .windows(record.len())
            .position(|b| b == record)
            .unwrap()
            + record.len();
        assert_eq!(bytes[end - 6], SIGNAL);
        bytes[end - 6] |= 4;
        assert!(decode(&bytes).is_err());
        bytes[end - 6] = SIGNAL;
        for id in [1u32, u32::MAX] {
            bytes[end - 5..end - 1].copy_from_slice(&id.to_le_bytes());
            assert!(decode(&bytes).is_err());
        }
        let plain = compile_ini("plain", &INI.replace("NoCellSignal=Refund\n", "")).unwrap();
        let mut omitted = Vec::new();
        plain.rules.cell_placements[0].encode(&mut omitted);
        assert_eq!(omitted.len() + 4, record.len());
        assert_eq!(&omitted[omitted.len() - 2..], &[0, 2]);
    }
}
