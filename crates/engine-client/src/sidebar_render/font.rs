// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional local font; missing fonts and missing glyphs retain the bitmap fallback.
//! On Linux, provide a font through the sidebar Font setting or VERA_UI_FONT.
use ab_glyph::{Font, FontArc, PxScale, point};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

type Pixels = Vec<(i32, i32, u8)>;
type GlyphKey = (Option<PathBuf>, char, u32);
type GlyphCache = BTreeMap<GlyphKey, Option<Pixels>>;
static FONT: OnceLock<Option<FontArc>> = OnceLock::new();
type FontSlot = Option<(PathBuf, Option<FontArc>)>;
static FONTS: OnceLock<Mutex<FontSlot>> = OnceLock::new();
static CACHE: OnceLock<Mutex<GlyphCache>> = OnceLock::new();

fn load(path: &Path) -> Option<FontArc> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > 32 * 1024 * 1024 {
        return None;
    }
    FontArc::try_from_vec(std::fs::read(path).ok()?).ok()
}

fn font() -> Option<FontArc> {
    let mut paths = Vec::<PathBuf>::new();
    if let Some(path) = std::env::var_os("VERA_UI_FONT") {
        paths.push(path.into());
    }
    if let Some(root) = std::env::var_os("WINDIR") {
        let dir = PathBuf::from(root).join("Fonts");
        for name in ["msyh.ttc", "simsun.ttc"] {
            paths.push(dir.join(name));
        }
    }
    paths
        .into_iter()
        .filter_map(|path| load(&path))
        .find(|font| font.glyph_id('中').0 != 0)
}

pub(super) fn pixels(ch: char, scale: u32, path: Option<&Path>) -> Option<Pixels> {
    if ch.is_ascii() || scale == 0 || scale > 2 {
        return None;
    }
    let selected = path.and_then(|path| {
        let mut fonts = FONTS.get_or_init(|| Mutex::new(None)).lock().ok()?;
        if fonts
            .as_ref()
            .is_none_or(|(current, _)| current.as_path() != path)
        {
            *fonts = Some((path.to_path_buf(), load(path)));
        }
        fonts.as_ref().and_then(|(_, font)| font.clone())
    });
    let font = selected
        .filter(|font| font.glyph_id(ch).0 != 0)
        .or_else(|| FONT.get_or_init(font).clone())?;
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut cache = cache.lock().ok()?;
    let key = (path.map(Path::to_path_buf), ch, scale);
    if let Some(pixels) = cache.get(&key) {
        return pixels.clone();
    }
    let id = font.glyph_id(ch);
    let result = if id.0 == 0 {
        None
    } else {
        let glyph = id.with_scale_and_position(
            PxScale::from(11.0 * scale as f32),
            point(0.0, 9.0 * scale as f32),
        );
        font.outline_glyph(glyph).map(|outline| {
            let bounds = outline.px_bounds();
            let mut pixels = Vec::new();
            outline.draw(|x, y, alpha| {
                let x = x as i32 + bounds.min.x as i32;
                let y = y as i32 + bounds.min.y as i32;
                if x >= 0 && x < 12 * scale as i32 && y >= 0 && y < 11 * scale as i32 && alpha > 0.0
                {
                    pixels.push((x, y, (alpha * 255.0).round() as u8));
                }
            });
            pixels
        })
    };
    if cache.len() < 2048 {
        cache.insert(key, result.clone());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires VERA_UI_FONT or an installed Windows CJK font"]
    fn cjk_font_rasterizes_distinct_characters() {
        let first = pixels('中', 2, None).expect("CJK font and 中 glyph");
        let second = pixels('文', 2, None).expect("CJK font and 文 glyph");
        assert!(!first.is_empty(), "中 must have visible pixels");
        assert!(!second.is_empty(), "文 must have visible pixels");
        assert_ne!(
            first, second,
            "different Chinese characters must not share a fallback box"
        );
    }
}
