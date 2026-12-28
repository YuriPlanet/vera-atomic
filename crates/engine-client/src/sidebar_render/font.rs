// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve and measure each run with the same ordered face list used at draw time.
//! Keep small, often repeated labels resident in the existing GPU overlay cache.
use crate::{
    sidebar::bitmap::with_glyph,
    sprite::SpriteFrame,
    ui_canvas::{FontRole, FontSource, FontStyles},
};
use ab_glyph::{Font, FontArc, ScaleFont, point};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

const MAX_FACE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RUN_BYTES: usize = 16 * 1024 * 1024;
const MAX_LABELS: usize = 1024;
const EM: f32 = 13.;
const MAX_HEIGHT: f32 = 128.;

fn load(path: &Path) -> Option<FontArc> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FACE_BYTES {
        return None;
    }
    FontArc::try_from_vec(std::fs::read(path).ok()?).ok()
}

fn installed() -> &'static [FontArc] {
    static FONTS: OnceLock<Vec<FontArc>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut paths = Vec::new();
        if let Some(root) = std::env::var_os("WINDIR") {
            let dir = PathBuf::from(root).join("Fonts");
            paths.extend(["segoeui.ttf", "msyh.ttc", "simsun.ttc"].map(|s| dir.join(s)));
        } else {
            paths.extend(
                [
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
                    "/System/Library/Fonts/Helvetica.ttc",
                    "/System/Library/Fonts/PingFang.ttc",
                ]
                .map(PathBuf::from),
            );
        }
        paths.into_iter().filter_map(|path| load(&path)).collect()
    })
}

#[derive(Clone)]
enum Face {
    TrueType(FontArc),
    Game,
}
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    role: FontRole,
    text: String,
    scale: u32,
    color: [u8; 4],
}
#[derive(Default)]
struct Fonts {
    faces: BTreeMap<FontRole, Vec<Face>>,
    cache: BTreeMap<Key, Arc<SpriteFrame>>,
    bytes: usize,
    sidebar: Option<PathBuf>,
}

thread_local! {
    static CURRENT:RefCell<Fonts>= RefCell::new(Fonts::default());
}

/// Relative paths are owned by the UI entry file. Arc clones share the face data.
pub fn install(styles: &FontStyles, layout: Option<&Path>, sidebar: Option<&Path>) {
    let mut fonts = Fonts {
        sidebar: sidebar.map(Path::to_owned),
        ..Default::default()
    };
    let mut files = BTreeMap::new();
    let mut remaining = 64 * 1024 * 1024_u64;
    let mut local = |path: &Path| -> Option<FontArc> {
        files
            .entry(path.to_owned())
            .or_insert_with(|| {
                let size = path.metadata().ok()?.len();
                if size > remaining {
                    return None;
                }
                let font = load(path)?;
                remaining -= size;
                Some(font)
            })
            .clone()
    };
    let custom = sidebar.and_then(&mut local);
    for role in [
        FontRole::Body,
        FontRole::Shortcut,
        FontRole::Countdown,
        FontRole::Funds,
        FontRole::Group,
    ] {
        let default: &[FontSource] = match role {
            FontRole::Group => &[FontSource::Game],
            FontRole::Countdown | FontRole::Funds => &[FontSource::Game, FontSource::System],
            FontRole::Body | FontRole::Shortcut => &[FontSource::System],
        };
        let mut stack = Vec::new();
        let sources = styles.0.get(&role).map_or(default, Vec::as_slice);
        for source in sources {
            match source {
                FontSource::Game => stack.push(Face::Game),
                FontSource::System => stack.extend(
                    custom
                        .iter()
                        .chain(installed())
                        .cloned()
                        .map(Face::TrueType),
                ),
                FontSource::File(name) => {
                    let path = layout
                        .and_then(Path::parent)
                        .unwrap_or(Path::new(""))
                        .join(name);
                    if let Some(face) = local(&path) {
                        stack.push(Face::TrueType(face))
                    } else {
                        eprintln!("UI font {} unavailable, using fallback", name.display());
                    }
                }
            }
        }
        // World badges stay on the built-in pixel grid unless an outline face was requested.
        if role != FontRole::Group && !sources.contains(&FontSource::System) {
            stack.extend(installed().iter().cloned().map(Face::TrueType));
        }
        fonts.faces.insert(role, stack);
    }
    CURRENT.set(fonts);
}

pub(super) fn ensure(sidebar: Option<&Path>) {
    if CURRENT.with_borrow(|f| {
        f.faces.is_empty() || (sidebar.is_some() && f.sidebar.as_deref() != sidebar)
    }) {
        install(&FontStyles::default(), None, sidebar);
    }
}

enum Shape<'a> {
    Outline(&'a FontArc),
    Bitmap(f32),
    Builtin,
}
impl Fonts {
    fn face(&self, role: FontRole, ch: char) -> (Shape<'_>, f32) {
        for face in self.faces.get(&role).into_iter().flatten() {
            match face {
                Face::TrueType(font) => {
                    let id = font.glyph_id(ch);
                    if id.0 != 0 {
                        let advance = font.as_scaled(EM).h_advance(id);
                        if (0. ..=EM * 4.).contains(&advance) {
                            return (Shape::Outline(font), advance);
                        }
                    }
                }
                Face::Game => {
                    if let Some(metrics) =
                        with_glyph(ch, |g, _, s| (Shape::Bitmap(s), g.width as f32 * s))
                    {
                        return metrics;
                    }
                }
            }
        }
        (Shape::Builtin, if ch.is_ascii() { 6. } else { 12. })
    }

    fn width(&self, role: FontRole, text: &str) -> f32 {
        text.chars().map(|ch| self.face(role, ch).1).sum()
    }

    fn render(&mut self, key: Key, scale: f32) -> Option<Arc<SpriteFrame>> {
        if let Some(image) = self.cache.get(&key) {
            return Some(image.clone());
        }
        let width = (self.width(key.role, &key.text) * scale).ceil() as usize;
        let height = (EM * scale).ceil() as usize;
        if !(1..=4096).contains(&width) || !(1..=MAX_HEIGHT as usize).contains(&height) {
            return None;
        }
        let mut rgba = vec![0; width * height * 4];
        let mut origin = 0.;
        for ch in key.text.chars() {
            let (shape, advance) = self.face(key.role, ch);
            let x = (origin * scale).round();
            let mut put = |dx: i32, dy: i32, a: f32| {
                if !(0..width as i32).contains(&dx) || !(0..height as i32).contains(&dy) {
                    return;
                }
                let offset = (dy as usize * width + dx as usize) * 4;
                let alpha = (a * f32::from(key.color[3])).round() as u8;
                if alpha > rgba[offset + 3] {
                    rgba[offset..offset + 3].copy_from_slice(&key.color[..3]);
                    rgba[offset + 3] = alpha;
                }
            };
            match shape {
                Shape::Outline(font) => {
                    let scaled = font.as_scaled(EM * scale);
                    let glyph = font
                        .glyph_id(ch)
                        .with_scale_and_position(EM * scale, point(x, scaled.ascent().round()));
                    if let Some(outline) = font.outline_glyph(glyph) {
                        let min = outline.px_bounds().min;
                        outline.draw(|dx, dy, a| {
                            put(min.x as i32 + dx as i32, min.y as i32 + dy as i32, a)
                        });
                    }
                }
                Shape::Bitmap(s) => {
                    with_glyph(ch, |glyph, rows, _| {
                        let unit = scale * s;
                        for y in 0..(rows as f32 * unit).round() as usize {
                            let row = ((y as f32 + 0.5) / unit) as usize;
                            for dx in 0..((origin + advance) * scale).round() as i32 - x as i32 {
                                let col = ((dx as f32 + 0.5) / unit) as usize;
                                if row < rows && col < glyph.width && glyph.set(col, row) {
                                    put(x as i32 + dx, y as i32, 1.);
                                }
                            }
                        }
                    });
                }
                Shape::Builtin => {
                    let rows = super::glyph::rows(ch);
                    for y in 0..(rows.len() as f32 * scale).round() as usize {
                        let Some(&row) = rows.get((y as f32 / scale) as usize) else {
                            continue;
                        };
                        for dx in 0..(5. * scale).round() as usize {
                            if row & (16 >> (dx as f32 / scale) as usize) != 0 {
                                put(x as i32 + dx as i32, y as i32, 1.)
                            }
                        }
                    }
                }
            }
            origin += advance;
        }
        let image = Arc::new(SpriteFrame::new(
            width as u32,
            height as u32,
            0,
            0,
            rgba,
            vec![0.; width * height],
        ));
        let cost = width * height * 8 + key.text.len();
        if self.cache.len() >= MAX_LABELS || self.bytes + cost > MAX_RUN_BYTES {
            self.cache.clear();
            self.bytes = 0;
        }
        self.bytes += cost;
        self.cache.insert(key, image.clone());
        Some(image)
    }
}

/// The same resolved face drives both the group frame and the glyph. This
/// lookup can precede the first sidebar draw, including in an offscreen scene.
#[cfg(feature = "window")]
pub(crate) fn native_bitmap_scale(role: FontRole, ch: char) -> Option<f32> {
    ensure(None);
    CURRENT.with_borrow(|book| match book.face(role, ch).0 {
        Shape::Bitmap(unit) => Some(unit.recip()),
        _ => None,
    })
}

pub fn measure_height(role: FontRole, text: &str, scale: f32) -> f32 {
    CURRENT.with_borrow(|book| {
        if text
            .chars()
            .any(|ch| matches!(book.face(role, ch).0, Shape::Outline(_)))
        {
            EM
        } else {
            8.
        }
    }) * scale
}

pub fn measure(role: FontRole, text: &str, scale: f32) -> f32 {
    CURRENT.with_borrow(|fonts| fonts.width(role, text) * scale)
}

// At high battlefield zoom a single group digit can exceed the label cache's
// height limit. Scale its texture instead of silently switching to a different face.
pub(super) fn raster_scale(role: FontRole, scale: f32) -> f32 {
    if role == FontRole::Group {
        scale.min(MAX_HEIGHT / EM)
    } else {
        scale
    }
}

pub(super) fn texture(
    role: FontRole,
    text: &str,
    scale: f32,
    color: [u8; 4],
) -> Option<Arc<SpriteFrame>> {
    if !scale.is_finite() || scale <= 0. || text.len() > 4096 {
        return None;
    }
    let key = Key {
        role,
        text: text.to_owned(),
        scale: scale.to_bits(),
        color,
    };
    CURRENT.with_borrow_mut(|f| f.render(key, scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_glyph_cache_keeps_opaque_srgb_and_separates_colours() {
        install(&FontStyles::default(), None, None);
        let run = |rgba| texture(FontRole::Group, "0", 2., rgba).unwrap();
        let yellow = [240, 248, 64, 255];
        let green = [24, 171, 92, 255];
        let first = run(yellow);
        let second = run(green);
        assert!(!Arc::ptr_eq(&first, &second));
        assert!(Arc::ptr_eq(&first, &run(yellow)));
        for (image, expected) in [(first, yellow), (second, green)] {
            let pixels = image.rgba().as_chunks::<4>().0;
            assert!(pixels.contains(&expected));
            assert!(pixels.iter().all(|&p| p == expected || p == [0; 4]));
        }
    }

    #[test]
    #[ignore = "requires an installed Windows CJK font"]
    fn font_cjk_font_rasterizes_distinct_characters() {
        install(&FontStyles::default(), None, None);
        for ch in ['中', '文', 'A', '8'] {
            assert!(
                CURRENT.with_borrow(|f| matches!(f.face(FontRole::Body, ch).0, Shape::Outline(_)))
            );
        }
        let run = |s| texture(FontRole::Body, s, 2., [255; 4]).unwrap();
        let first = run("中");
        let second = run("文");
        assert_ne!(first.rgba(), second.rgba());
        assert!(Arc::ptr_eq(&first, &run("中")));
        assert_eq!(
            run("中 Ctrl+8").width,
            measure(FontRole::Body, "中 Ctrl+8", 2.).ceil() as u32
        );
        assert!(!Arc::ptr_eq(
            &first,
            &texture(FontRole::Body, "中", 1.5, [255; 4]).unwrap()
        ));
        install(&FontStyles::default(), None, None);
        assert!(!Arc::ptr_eq(&first, &run("中")));
    }
}
