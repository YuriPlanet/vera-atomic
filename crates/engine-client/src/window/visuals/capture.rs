// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional, lossless snapshots of actual offscreen draws. Never copy source art.
pub(super) fn png(group: &str, name: &str, [width, height]: [u32; 2], pixels: &[u8]) {
    let Some(root) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(root).join("world").join(group);
    std::fs::create_dir_all(&dir).unwrap();
    let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
    let mut image = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    image.set_color(png::ColorType::Rgba);
    image.set_depth(png::BitDepth::Eight);
    let mut writer = image.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
    writer.finish().unwrap();
}
