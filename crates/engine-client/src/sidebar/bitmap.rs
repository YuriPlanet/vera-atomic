// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

thread_local! {
    static BITMAP:std::cell::RefCell<Option<engine_assets::hud::BitmapFont>>=const{std::cell::RefCell::new(None)};
}
#[cfg(feature = "window")]
pub(crate) fn install_font(source: Option<&impl engine_assets::ArchiveSource>) {
    let font = source
        .and_then(|s| s.read("game.fnt", 32 << 20).ok().flatten())
        .and_then(|b| engine_assets::hud::BitmapFont::parse(&b));
    BITMAP.set(font);
}
pub(crate) fn with_glyph<T>(
    ch: char,
    render: impl FnOnce(engine_assets::hud::Glyph<'_>, usize, f32) -> T,
) -> Option<T> {
    BITMAP.with_borrow(|font| {
        let f = font.as_ref()?;
        Some(render(f.glyph(ch)?, f.rows, 8. / f.height as f32))
    })
}
