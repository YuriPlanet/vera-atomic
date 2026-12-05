// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded reader for the type 99 Westwood AUD container.
//! Container framing: https://github.com/FFmpeg/FFmpeg/blob/master/libavformat/westwood_aud.c

use super::{AudioClip, ImaState, MAX_SAMPLES, u16le, u32le};

/// Decode type 99 IMA data, preserving channel state across chunks.
pub fn decode_aud(bytes: &[u8]) -> Result<AudioClip, &'static str> {
    const HEADER: usize = 12;
    const CHUNK_HEADER: usize = 8;
    const INPUT_LIMIT: usize = 16 * 1024 * 1024;
    if bytes.len() < HEADER || bytes.len() > INPUT_LIMIT {
        return Err("invalid AUD header or size");
    }
    let rate = u32::from(u16le(bytes, 0).ok_or("truncated AUD header")?);
    let payload = u32le(bytes, 2).ok_or("truncated AUD header")? as usize;
    let end = HEADER.checked_add(payload).ok_or("AUD size overflow")?;
    if end != bytes.len() || !(4000..=65535).contains(&rate) || bytes[10] & !3 != 0 {
        return Err("invalid AUD dimensions");
    }
    if bytes[11] != 99 {
        return Err("unsupported AUD encoding");
    }
    let channels = usize::from((bytes[10] & 1) + 1);
    let mut states = [ImaState::default(); 2];
    let mut samples = Vec::new();
    let mut position = HEADER;
    while position < end {
        let chunk_end = position
            .checked_add(CHUNK_HEADER)
            .ok_or("AUD chunk overflow")?;
        let header = bytes
            .get(position..chunk_end)
            .ok_or("truncated AUD chunk header")?;
        let length = usize::from(u16le(header, 0).ok_or("truncated AUD chunk header")?);
        if u32le(header, 4) != Some(0x0000_deaf) || length == 0 || !length.is_multiple_of(channels)
        {
            return Err("invalid AUD chunk");
        }
        let next = chunk_end.checked_add(length).ok_or("AUD chunk overflow")?;
        let compressed = bytes.get(chunk_end..next).ok_or("truncated AUD chunk")?;
        let count = length.checked_mul(2).ok_or("AUD sample overflow")?;
        if count > MAX_SAMPLES.saturating_sub(samples.len()) {
            return Err("decoded audio too large");
        }
        for group in compressed.chunks_exact(channels) {
            let mut second = [0i16; 2];
            for channel in 0..channels {
                let byte = group[channel];
                samples.push(states[channel].decode(byte & 15));
                second[channel] = states[channel].decode(byte >> 4);
            }
            samples.extend_from_slice(&second[..channels]);
        }
        position = next;
    }
    if samples.is_empty() {
        return Err("empty AUD");
    }
    Ok(AudioClip {
        sample_rate: rate,
        channels: channels as u16,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aud(flags: u8, chunks: &[&[u8]], claimed_output: u32) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend(22050_u16.to_le_bytes());
        let compressed = chunks.iter().map(|c| c.len() + 8).sum::<usize>();
        data.extend((compressed as u32).to_le_bytes());
        data.extend(claimed_output.to_le_bytes());
        data.extend([flags, 99]);
        for chunk in chunks {
            data.extend((chunk.len() as u16).to_le_bytes());
            data.extend(((chunk.len() * 4) as u16).to_le_bytes());
            data.extend(0x0000_deaf_u32.to_le_bytes());
            data.extend(*chunk);
        }
        data
    }

    #[test]
    fn mono_retains_predictor_and_does_not_pad_declared_output() {
        let clip = decode_aud(&aud(2, &[&[0x11], &[0x11]], 100)).unwrap();
        assert_eq!(clip.channels, 1);
        assert_eq!(clip.sample_rate, 22050);
        assert_eq!(clip.samples, [1, 2, 3, 4]);
    }

    #[test]
    fn stereo_uses_independent_channel_state_and_interleaves_frames() {
        let clip = decode_aud(&aud(3, &[&[0x11, 0x99], &[0x11, 0x99]], 16)).unwrap();
        assert_eq!(clip.channels, 2);
        assert_eq!(clip.samples, [1, -1, 2, -2, 3, -3, 4, -4]);
    }

    #[test]
    fn rejects_bad_ranges_magic_format_and_sample_limits() {
        let valid = aud(2, &[&[0x11]], 4);
        for truncated in 0..valid.len() {
            assert!(decode_aud(&valid[..truncated]).is_err());
        }
        let mut bad = valid.clone();
        bad[16] = 0;
        assert!(decode_aud(&bad).is_err());
        bad = valid.clone();
        bad[11] = 1;
        assert!(decode_aud(&bad).is_err());
        bad = valid.clone();
        bad[10] = 3;
        assert!(decode_aud(&bad).is_err());
        let chunk = vec![0_u8; 60000];
        let chunks: Vec<&[u8]> = (0..36).map(|_| chunk.as_slice()).collect();
        assert!(decode_aud(&aud(2, &chunks, 0)).is_err());
    }
}
