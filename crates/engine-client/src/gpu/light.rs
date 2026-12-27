// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Palette-like shading in encoded color space for sRGB texture samples.
pub(super) const SHADER: &str = r#"
fn encode_rgb(linear: vec3<f32>) -> vec3<f32> {
    let source = max(linear, vec3<f32>(0.0));
    return select(1.055 * pow(source, vec3<f32>(1.0 / 2.4)) - 0.055,
                         source * 12.92, source <= vec3<f32>(0.0031308));
}
fn decode_rgb(lit: vec3<f32>) -> vec3<f32> {
    return select(pow((lit + 0.055) / 1.055, vec3<f32>(2.4)),
                  lit / 12.92, lit <= vec3<f32>(0.04045));
}
fn world_light(linear: vec3<f32>, scale: vec3<f32>) -> vec3<f32> {
    // Most sprites have identity light. Preserve their exact sample and avoid pow.
    if (all(scale == vec3<f32>(1.0))) { return linear; }
    return decode_rgb(clamp(encode_rgb(linear) * scale, vec3<f32>(0.0), vec3<f32>(1.0)));
}
"#;
