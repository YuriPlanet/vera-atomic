// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only


// Blur only the projected authorization masks. Adjacent taps of the
// 17-sample Gaussian (sigma 3.5) are combined by linear interpolation.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var blur_sampler: sampler;

@vertex fn fullscreen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}
fn blur(pixel: vec2<f32>, axis: vec2<f32>) -> vec2<f32> {
    let inv = 1.0 / vec2<f32>(textureDimensions(source));
    let uv = pixel * inv;
    var result = textureSampleLevel(source, blur_sampler, uv, 0.).rg * 0.11569763;
    let offsets = vec4<f32>(1.469426, 3.429053, 5.389603, 7.351547);
    let weights = vec4<f32>(0.20933997, 0.14034347, 0.06832108, 0.02414667);
    for (var i = 0; i < 4; i++) {
        let delta = offsets[i] * axis * inv;
        result += weights[i] * (textureSampleLevel(source, blur_sampler, uv - delta, 0.).rg
                               + textureSampleLevel(source, blur_sampler, uv + delta, 0.).rg);
    }
    return result;
}
@fragment fn horizontal(@builtin(position) p: vec4<f32>) -> @location(0) vec2<f32> {
    return blur(p.xy, vec2<f32>(1., 0.));
}
@fragment fn vertical(@builtin(position) p: vec4<f32>) -> @location(0) vec2<f32> {
    return blur(p.xy, vec2<f32>(0., 1.));
}
