// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded paletted PCX and fonT decoding. No archive or rendering policy.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
pub fn pcx(data: &[u8], limit: usize) -> Option<Image> {
    let header = data.get(..128)?;
    let u = |i: usize| usize::from(u16::from_le_bytes([header[i], header[i + 1]]));
    let w = u(8).checked_sub(u(4))? + 1;
    let h = u(10).checked_sub(u(6))? + 1;
    let pitch = u(66);
    if header[0] != 10
        || header[2] > 1
        || header[3] != 8
        || header[65] != 1
        || pitch < w
        || pitch > 4096
        || w * h > limit.min(4096 * 4096)
    {
        return None;
    }
    let index = data.len().checked_sub(769)?;
    if data[index] != 12 {
        return None;
    }
    let palette = &data[index + 1..];
    let mut input = data.get(128..index)?.iter().copied();
    let mut rgba = Vec::with_capacity(4 * w * h);
    for _ in 0..h {
        let mut x = 0;
        while x < pitch {
            let b = input.next()?;
            let (run, color) = if header[2] == 1 && b >= 192 {
                (usize::from(b & 63), input.next()?)
            } else {
                (1, b)
            };
            if run == 0 || x + run > pitch {
                return None;
            }
            let i = usize::from(color) * 3;
            for _ in x..(x + run).min(w) {
                rgba.extend_from_slice(&palette[i..i + 3]);
                rgba.push(255);
            }
            x += run;
        }
    }
    Some(Image {
        width: w as u32,
        height: h as u32,
        rgba,
    })
}

pub struct BitmapFont {
    data: Box<[u8]>,
    stride: usize,
    pitch: usize,
    refs: Vec<u32>,
    pub rows: usize,
    pub height: usize,
}
pub struct Glyph<'a> {
    pub width: usize,
    bits: &'a [u8],
    pitch: usize,
}
impl Glyph<'_> {
    pub fn set(&self, x: usize, y: usize) -> bool {
        x < self.width
            && y < self.bits.len() / self.pitch
            && self.bits[y * self.pitch + x / 8] & (128 >> (x % 8)) != 0
    }
}
impl BitmapFont {
    const START: usize = 28 + 2 * 65536;
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.get(..4)? != b"fonT" {
            return None;
        }
        let read =
            |i: usize| Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?) as usize);
        let (pitch, rows, height, n, stride) =
            (read(8)?, read(12)?, read(16)?, read(20)?, read(24)?);
        if !(1..=32).contains(&pitch)
            || !(1..=255).contains(&rows)
            || !(rows..=256).contains(&height)
            || !(1..=65535).contains(&n)
            || stride != 1 + pitch * rows
        {
            return None;
        }
        let end = Self::START + stride * n;
        if end > 32 * 1024 * 1024 {
            return None;
        }
        let data = bytes.get(..end)?;
        let mut refs = vec![0; n + 1];
        for &word in data[28..Self::START].as_chunks::<2>().0 {
            *refs.get_mut(usize::from(u16::from_le_bytes(word)))? += 1;
        }
        Some(Self {
            data: data.into(),
            pitch,
            rows,
            height,
            stride,
            refs,
        })
    }
    pub fn glyph(&self, c: char) -> Option<Glyph<'_>> {
        let i = 28 + usize::from(u16::try_from(c).ok()?) * 2;
        let id = usize::from(u16::from_le_bytes([self.data[i], self.data[i + 1]]));
        if id == 0 || self.refs[id] >= 64 {
            return None;
        }
        let at = Self::START + (id - 1) * self.stride;
        let width = usize::from(self.data[at]);
        (width > 0 && width <= self.pitch * 8).then(|| Glyph {
            width,
            bits: &self.data[at + 1..at + self.stride],
            pitch: self.pitch,
        })
    }
}
#[test]
fn malformed_or_truncated_bitmap_inputs_are_rejected() {
    let mut data = vec![0; 128];
    data[0] = 10;
    data[2] = 1;
    data[3] = 8;
    data[65] = 1;
    data[66] = 2;
    data.extend([194, 1, 12]);
    data.extend([0; 768]);
    data[134] = 33;
    assert_eq!(pcx(&data, 1).unwrap().rgba, [33, 0, 0, 255]);
    data[128] = 195;
    assert!(pcx(&data, 1).is_none());
    let mut d = vec![0; BitmapFont::START + 2];
    d[..4].copy_from_slice(b"fonT");
    for i in [8, 12, 16, 20] {
        d[i] = 1
    }
    d[24] = 2;
    d[28 + 65 * 2] = 1;
    d[BitmapFont::START] = 1;
    d[BitmapFont::START + 1] = 128;
    assert!(BitmapFont::parse(&d).unwrap().glyph('A').unwrap().set(0, 0));
    d.pop();
    assert!(BitmapFont::parse(&d).is_none())
}
