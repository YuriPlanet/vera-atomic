// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded decoding of WAVE, indexed audio and Westwood AUD data.

mod aud;
pub use aud::decode_aud;

const MAX_SAMPLES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioClip {
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved signed PCM.
    pub samples: Vec<i16>,
}

fn u16le(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}
fn u32le(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

/// Decode a bounded RIFF/WAVE. Unknown chunks are skipped, including padding.
pub fn decode_wav(bytes: &[u8]) -> Result<AudioClip, &'static str> {
    decode_wav_bounded(bytes, MAX_SAMPLES)
}

/// Decode a music track with a larger, still bounded sample budget.
pub fn decode_music_wav(bytes: &[u8]) -> Result<AudioClip, &'static str> {
    decode_wav_bounded(bytes, 16 * 1024 * 1024)
}

fn decode_wav_bounded(bytes: &[u8], max_samples: usize) -> Result<AudioClip, &'static str> {
    if bytes.len() > 16 * 1024 * 1024
        || bytes.get(..4) != Some(b"RIFF")
        || bytes.get(8..12) != Some(b"WAVE")
    {
        return Err("invalid WAVE header or size");
    }
    let end = (u32le(bytes, 4).ok_or("truncated RIFF")? as usize)
        .checked_add(8)
        .ok_or("RIFF overflow")?;
    if end > bytes.len() || end < 12 {
        return Err("truncated RIFF");
    }
    let mut pos = 12;
    let mut fmt = None;
    let mut data = None;
    while pos < end {
        let header = bytes.get(pos..pos + 8).ok_or("truncated chunk")?;
        let len = u32le(header, 4).ok_or("truncated chunk")? as usize;
        let start = pos + 8;
        let next = start.checked_add(len).ok_or("chunk overflow")?;
        if next > end {
            return Err("truncated chunk");
        }
        match &header[..4] {
            b"fmt " if fmt.is_none() => fmt = Some(&bytes[start..next]),
            b"data" if data.is_none() => data = Some(&bytes[start..next]),
            _ => {}
        }
        pos = next.checked_add(len & 1).ok_or("chunk overflow")?;
        if pos > end {
            return Err("missing chunk padding");
        }
    }
    let fmt = fmt.ok_or("missing format")?;
    let data = data.ok_or("missing samples")?;
    let format = u16le(fmt, 0).ok_or("truncated format")?;
    let channels = u16le(fmt, 2).ok_or("truncated format")?;
    let rate = u32le(fmt, 4).ok_or("truncated format")?;
    let block = u16le(fmt, 12).ok_or("truncated format")?;
    let bits = u16le(fmt, 14).ok_or("truncated format")?;
    decode_raw_bounded(data, format, channels, rate, block, bits, max_samples)
}

/// Decode raw data described by an IDX entry or WAVE format chunk.
pub fn decode_raw(
    data: &[u8],
    format: u16,
    channels: u16,
    rate: u32,
    block: u16,
    bits: u16,
) -> Result<AudioClip, &'static str> {
    decode_raw_bounded(data, format, channels, rate, block, bits, MAX_SAMPLES)
}

fn decode_raw_bounded(
    data: &[u8],
    format: u16,
    channels: u16,
    rate: u32,
    block: u16,
    bits: u16,
    max_samples: usize,
) -> Result<AudioClip, &'static str> {
    if !(1..=2).contains(&channels)
        || !(4000..=192000).contains(&rate)
        || data.len() > 16 * 1024 * 1024
    {
        return Err("unsupported audio dimensions");
    }
    let mut samples = Vec::new();
    match (format, bits) {
        (1, 8) => {
            if block != channels
                || !data.len().is_multiple_of(channels as usize)
                || data.len() > max_samples
            {
                return Err("invalid PCM");
            }
            samples.extend(data.iter().map(|&b| (i16::from(b) - 128) << 8));
        }
        (1, 16) => {
            if block != channels * 2
                || !data.len().is_multiple_of(usize::from(block))
                || data.len() / 2 > max_samples
            {
                return Err("invalid PCM");
            }
            samples.extend(
                data.as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(i16::from_le_bytes),
            );
        }
        (17, 4) => decode_ima(data, channels, block, &mut samples, max_samples)?,
        _ => return Err("unsupported audio encoding"),
    }
    Ok(AudioClip {
        sample_rate: rate,
        channels,
        samples,
    })
}

/// Resolve a stock RA2 IDX entry into a bounded decoded clip.
/// The index layout is documented by OpenRA's IdxReader and IdxEntry:
/// https://github.com/OpenRA/OpenRA/tree/bleed/OpenRA.Mods.Cnc/FileFormats
pub fn decode_bag(idx: &[u8], bag: &[u8], name: &str) -> Result<Option<AudioClip>, &'static str> {
    if idx.len() > 4 * 1024 * 1024 || idx.get(..4) != Some(b"GABA") {
        return Err("invalid IDX header");
    }
    let record = match u32le(idx, 4) {
        Some(1) => 32,
        Some(2) => 36,
        _ => return Err("unsupported IDX version"),
    };
    let count = u32le(idx, 8).ok_or("truncated IDX")? as usize;
    if count > 65536 || count.checked_mul(record).and_then(|n| n.checked_add(12)) != Some(idx.len())
    {
        return Err("invalid IDX length");
    }
    let name = name
        .strip_suffix(".wav")
        .or_else(|| name.strip_suffix(".WAV"))
        .unwrap_or(name);
    for entry in idx[12..].chunks_exact(record) {
        let end = entry[..16].iter().position(|&b| b == 0).unwrap_or(16);
        let entry_name = std::str::from_utf8(&entry[..end]).map_err(|_| "invalid IDX name")?;
        if !entry_name.eq_ignore_ascii_case(name) {
            continue;
        }
        let offset = u32le(entry, 16).ok_or("truncated IDX")? as usize;
        let len = u32le(entry, 20).ok_or("truncated IDX")? as usize;
        let rate = u32le(entry, 24).ok_or("truncated IDX")?;
        let flags = u32le(entry, 28).ok_or("truncated IDX")?;
        let block = if record == 36 {
            u32le(entry, 32).ok_or("truncated IDX")?
        } else {
            0
        };
        let samples = bag
            .get(offset..offset.checked_add(len).ok_or("IDX range overflow")?)
            .ok_or("IDX outside BAG")?;
        if flags & !15 != 0 {
            return Err("unsupported IDX audio flags");
        }
        let channels = if flags & 1 != 0 { 2 } else { 1 };
        let (format, bits) = if flags & 8 != 0 {
            (17, 4)
        } else if flags & 4 != 0 {
            (1, 16)
        } else {
            (1, 8)
        };
        let block = if format == 1 {
            channels * (bits / 8)
        } else {
            u16::try_from(block).map_err(|_| "invalid IDX block size")?
        };
        return decode_raw(samples, format, channels, rate, block, bits).map(Some);
    }
    Ok(None)
}

const STEP: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];
const INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

#[derive(Clone, Copy, Default)]
struct ImaState {
    value: i32,
    index: i32,
}

impl ImaState {
    fn decode(&mut self, code: u8) -> i16 {
        let step = STEP[self.index as usize];
        let mut delta = step >> 3;
        if code & 1 != 0 {
            delta += step >> 2;
        }
        if code & 2 != 0 {
            delta += step >> 1;
        }
        if code & 4 != 0 {
            delta += step;
        }
        self.value = (self.value + if code & 8 != 0 { -delta } else { delta }).clamp(-32768, 32767);
        self.index = (self.index + INDEX[(code & 7) as usize]).clamp(0, 88);
        self.value as i16
    }
}

fn decode_ima(
    data: &[u8],
    channels: u16,
    block: u16,
    out: &mut Vec<i16>,
    max_samples: usize,
) -> Result<(), &'static str> {
    let ch = usize::from(channels);
    let block = usize::from(block);
    if block < 4 * ch || data.is_empty() || (block - 4 * ch) % (4 * ch) != 0 {
        return Err("invalid IMA blocks");
    }
    if data.len().saturating_mul(2) > max_samples {
        return Err("decoded audio too large");
    }
    for bytes in data.chunks(block) {
        if bytes.len() < 4 * ch {
            return Err("truncated IMA header");
        }
        let mut states = [ImaState::default(); 2];
        for (c, state) in states.iter_mut().enumerate().take(ch) {
            state.value = i32::from(i16::from_le_bytes([bytes[c * 4], bytes[c * 4 + 1]]));
            state.index = i32::from(bytes[c * 4 + 2]);
            if state.index > 88 || bytes[c * 4 + 3] != 0 {
                return Err("invalid IMA header");
            }
            out.push(state.value as i16);
        }
        for group in bytes[4 * ch..].chunks(4 * ch) {
            if group.len() % ch != 0 {
                return Err("truncated stereo IMA group");
            }
            let per_channel = group.len() / ch;
            let mut decoded = [[0i16; 8]; 2];
            for c in 0..ch {
                for (i, &byte) in group[c * per_channel..(c + 1) * per_channel]
                    .iter()
                    .enumerate()
                {
                    for n in 0..2 {
                        let code = if n == 0 { byte & 15 } else { byte >> 4 };
                        decoded[c][i * 2 + n] = states[c].decode(code);
                    }
                }
            }
            for i in 0..per_channel * 2 {
                for channel in decoded.iter().take(ch) {
                    out.push(channel[i]);
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pcm_and_ima_validate_and_decode() {
        assert_eq!(
            decode_raw(&[0, 128, 255], 1, 1, 22050, 1, 8)
                .unwrap()
                .samples,
            [-32768, 0, 32512]
        );
        assert_eq!(
            decode_raw(&[0, 0, 0, 0, 0, 0, 0, 0], 17, 1, 22050, 8, 4)
                .unwrap()
                .samples,
            [0; 9]
        );
        assert_eq!(
            decode_raw(&[0; 7], 17, 1, 22050, 8, 4).unwrap().samples,
            [0; 7]
        );
        assert!(decode_raw(&[0; 3], 17, 1, 22050, 8, 4).is_err());
        assert!(decode_wav(b"RIFF").is_err());
    }

    #[test]
    fn idx_ranges_and_audio_flags_are_checked() {
        let mut idx = Vec::from(&b"GABA"[..]);
        idx.extend_from_slice(&2u32.to_le_bytes());
        idx.extend_from_slice(&1u32.to_le_bytes());
        let mut name = [0u8; 16];
        name[..4].copy_from_slice(b"test");
        idx.extend_from_slice(&name);
        for number in [0u32, 4, 22050, 6, 0] {
            idx.extend_from_slice(&number.to_le_bytes());
        }
        assert_eq!(
            decode_bag(&idx, &[1, 0, 2, 0], "TEST.wav")
                .unwrap()
                .unwrap()
                .samples,
            [1, 2]
        );
        assert!(decode_bag(&idx, &[0; 3], "test").is_err());
        assert!(decode_bag(&idx, &[0; 4], "missing").unwrap().is_none());
        let mut v1 = idx.clone();
        v1[4..8].copy_from_slice(&1u32.to_le_bytes());
        v1.truncate(v1.len() - 4);
        assert_eq!(
            decode_bag(&v1, &[1, 0, 2, 0], "test")
                .unwrap()
                .unwrap()
                .samples,
            [1, 2]
        );
        idx.truncate(idx.len() - 1);
        assert!(decode_bag(&idx, &[0; 4], "test").is_err());
    }
}
