// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

// FXAA quality search after Timothy Lottes, adapted from ppap11404/Oreo
// RenderFilters/Core/fxaa.wgsl at 84f868a312cd66d3c485fb90b207b670137202e1.
// Copyright (c) 2026 Halvor Nikolai Rusten and VERA20K contributors.
// Atomic changes: masked texel reads, VXL-only resolve and preserved alpha.
@group(1) @binding(2) var material: texture_2d<f32>;
@group(1) @binding(3) var fxaa_linear: sampler;
struct MaskedScene {
    @location(0) color: vec4f,
    @location(1) tag: f32,
};

fn neighbor(pixel: vec2i, fallback: vec3f) -> vec3f {
    // Match clamp-to-edge on the tactical rectangle, including diagonal taps.
    let at = clamp(pixel, params.clip.xy, params.clip.zw - 1);
    if textureLoad(material, at, 0).r < 0.25 { return fallback; }
    return textureLoad(source, at, 0).rgb;
}

fn luminance(rgb: vec3f) -> f32 {
    return sqrt(max(0.0, dot(rgb, vec3f(0.2126, 0.7152, 0.0722))));
}

struct Endpoint {
    distance: f32,
    delta: f32,
};

fn search_edge(at: vec2i, along: vec2i, normal: vec2i, center: vec3f,
               midpoint: f32, threshold: f32) -> Endpoint {
    // Cumulative distances for steps of 1, 1.5, 2, 2, 4, 8 pixels. The line
    // runs halfway between texels. Reconstruct bilinear RGB before taking
    // luma so every contributing texel goes through the visibility mask.
    let distances = array<f32, 6>(1.0, 2.5, 4.5, 6.5, 10.5, 18.5);
    var end = Endpoint(0.0, 0.0);
    for (var i = 0u; i < 6u; i++) {
        let d = distances[i];
        let p = at + along * i32(d);
        var pair = neighbor(p, center) + neighbor(p + normal, center);
        if i != 0u {
            let q = p + along;
            pair = 0.5 * (pair + neighbor(q, center) + neighbor(q + normal, center));
        }
        end = Endpoint(d, luminance(0.5 * pair) - midpoint);
        if abs(end.delta) >= threshold { break; }
    }
    return end;
}

@fragment fn fxaa(@builtin(position) p: vec4f, @location(0) uv: vec2f) -> @location(0) vec4f {
    let at = vec2i(p.xy);
    let center = textureLoad(source, at, 0);
    if textureLoad(material, at, 0).r < 0.75 { return center; }

    let dx = vec2i(1, 0);
    let dy = vec2i(0, 1);
    let c = center.rgb;
    let north = neighbor(at - dy, c);
    let south = neighbor(at + dy, c);
    let west = neighbor(at - dx, c);
    let east = neighbor(at + dx, c);
    let m = luminance(c);
    let n = luminance(north);
    let s = luminance(south);
    let w = luminance(west);
    let e = luminance(east);
    let hi = max(m, max(max(n, s), max(w, e)));
    let lo = min(m, min(min(n, s), min(w, e)));
    let contrast = hi - lo;
    if contrast < max(1.0 / 16.0, hi / 8.0) { return center; }

    let nw = luminance(neighbor(at - dy - dx, c));
    let ne = luminance(neighbor(at - dy + dx, c));
    let sw = luminance(neighbor(at + dy - dx, c));
    let se = luminance(neighbor(at + dy + dx, c));
    let horizontal = abs(nw + sw - 2.0 * w) + 2.0 * abs(n + s - 2.0 * m) + abs(ne + se - 2.0 * e);
    let vertical = abs(nw + ne - 2.0 * n) + 2.0 * abs(w + e - 2.0 * m) + abs(sw + se - 2.0 * s);
    let across_y = horizontal >= vertical;
    let first = select(w, n, across_y);
    let second = select(e, s, across_y);
    let negative = abs(first - m) >= abs(second - m);
    let other = select(second, first, negative);
    // The final sample can only blend these two texels. A clipped or
    // unauthorized axial tap returned c, so never filter across that boundary.
    let adjacent = select(select(east, west, negative), select(south, north, negative), across_y);
    if all(adjacent == c) { return center; }
    let normal = select(dx, dy, across_y) * select(1, -1, negative);
    let tangent = select(dy, dx, across_y);
    let midpoint = (m + other) * 0.5;
    let threshold = abs(other - m) * 0.25;

    var offset = 0.0;
    if threshold > 0.0 {
        let a = search_edge(at, -tangent, normal, c, midpoint, threshold);
        let b = search_edge(at, tangent, normal, c, midpoint, threshold);
        let delta = select(b.delta, a.delta, a.distance < b.distance);
        if abs(delta) >= threshold && (delta < 0.0) != (m < midpoint) {
            offset = 0.5 - min(a.distance, b.distance) / (a.distance + b.distance);
        }
    }

    let average = (2.0 * (n + s + w + e) + nw + ne + sw + se) / 12.0;
    let subpixel = smoothstep(0.0, 1.0, abs(average - m) / contrast);
    let shift = max(offset, 0.5 * subpixel * subpixel);
    // Use interpolated UVs for the final linear sample. Reconstructing UVs
    // from fragment coordinates can round the filter weights differently.
    let texel = 1.0 / vec2f(textureDimensions(source));
    let sample_uv = uv + vec2f(normal) * texel * shift;
    return vec4f(textureSampleLevel(source, fxaa_linear, sample_uv, 0.0).rgb, center.a);
}
