// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

struct Camera { center_zoom: vec4<f32>, size: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var depth_picture: texture_2d<f32>;
struct OverlayInput { @location(0) rect: vec4<f32>, @location(1) uv: vec4<f32> };
struct Output { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) depth: f32, @location(2) opacity: f32, @location(3) tint: vec3<f32>, @location(4) lighting: vec4<f32>, @location(5) fog_pos: vec2<f32>, @location(6) @interpolate(flat) mask_fog: vec4<u32>, @location(7) @interpolate(flat) vertical: vec3<f32>, @location(8) @interpolate(flat) origin: vec3<f32> };
struct Fragment { @location(0) color: vec4<f32>, @builtin(frag_depth) depth: f32 };
fn quad_corner(index: u32) -> vec2<bool> {
    let corner = array<u32, 6>(0u, 1u, 2u, 0u, 2u, 3u)[index];
    return vec2<bool>(corner == 1u || corner == 2u, corner == 2u || corner == 3u);
}
@vertex fn vs_overlay(v: OverlayInput, @builtin(vertex_index) index: u32) -> Output {
    let corner = quad_corner(index);
    let position = select(v.rect.xy, v.rect.zw, corner);
    var o: Output;
    let p = (position - camera.center_zoom.xy) * camera.center_zoom.z;
    o.position = vec4<f32>(p.x * 2.0 / camera.size.x, -p.y * 2.0 / camera.size.y, 0.0, 1.0);
    o.uv = select(v.uv.xy, v.uv.zw, corner);
    o.opacity = 1.0; o.tint = vec3<f32>(1.0); o.lighting = vec4<f32>(1.0);
    return o;
}
struct InstanceInput {
    @location(0) rect: vec4<f32>,
    @location(1) anchor: vec2<f32>,
    @location(2) fog: vec2<f32>,
    @location(3) depth_opacity: vec2<f32>,
    @location(4) tint: vec3<f32>,
    @location(5) lighting: vec4<f32>,
    @location(6) vertical: vec3<f32>,
    @location(7) mask_fog: vec4<u32>,
};
@vertex fn vs_instance(v: InstanceInput, @builtin(vertex_index) index: u32) -> Output {
    let corner = quad_corner(index);
    let position = select(v.rect.xy, v.rect.zw, corner);
    var o: Output;
    let p = (position - camera.center_zoom.xy) * camera.center_zoom.z;
    o.position = vec4<f32>(p.x * 2.0 / camera.size.x, -p.y * 2.0 / camera.size.y, 0.0, 1.0);
    o.uv = select(vec2<f32>(0.0), vec2<f32>(1.0), corner);
    o.depth = v.depth_opacity.x;
    o.opacity = clamp(v.depth_opacity.y, 0.0, 1.0);
    o.mask_fog = v.mask_fog;
    o.tint = clamp(v.tint, vec3<f32>(0.0), vec3<f32>(1.0));
    o.lighting = clamp(v.lighting, vec4<f32>(0.0), vec4<f32>(2.0));
    let dx = (position.x - v.anchor.x) / __HALF_WIDTH__;
    let dy = (position.y - v.anchor.y) / __HALF_HEIGHT__;
    o.fog_pos = v.fog + vec2<f32>(dx + dy, dy - dx) * 0.5;
    o.vertical = v.vertical;
    o.origin = vec3<f32>(v.rect.xy, 1.0);
    return o;
}
fn sample_sprite(v: Output) -> Fragment {
    var o: Fragment;
    // The same texel must own both alpha and depth, including UV ties at fractional zoom.
    let dims = textureDimensions(depth_picture);
    // Adjacent world stamps must make the same decision at a texel tie.
    // Individual quad interpolation can round opposite ways at 1.5x.
    let world = (v.position.xy - camera.size.xy * 0.5) / camera.center_zoom.z + camera.center_zoom.xy;
    let texel = select(v.uv * vec2<f32>(dims), world - v.origin.xy, v.origin.z == 1.0);
    let at = clamp(vec2<i32>(texel), vec2<i32>(0), vec2<i32>(dims) - vec2<i32>(1));
    o.color = textureLoad(picture, at, 0);
    // Voxel masks have a transparent guard texel. Interpolate only coverage:
    // palette artwork and the TMP depth plane remain point sampled.
    if (v.vertical.z == -1.0) {
        let coord = texel - 0.5;
        let base = vec2<i32>(floor(coord));
        let weight = fract(coord);
        let last = vec2<i32>(dims) - 1;
        let lo = max(base, vec2<i32>(0));
        let hi = min(base + 1, last);
        o.color.a = mix(
            mix(textureLoad(picture, lo, 0).a, textureLoad(picture, vec2<i32>(hi.x,lo.y), 0).a, weight.x),
            mix(textureLoad(picture, vec2<i32>(lo.x,hi.y), 0).a, textureLoad(picture, hi, 0).a, weight.x),
            weight.y);
    }
    o.color.a *= v.opacity;
    if (o.color.a <= 0.0) { discard; }
    var lit = world_light(o.color.rgb, v.lighting.rgb * v.lighting.a) * v.tint;
    if (any(v.mask_fog.rgb != vec3<u32>(0u))) {
        let encoded = vec3<u32>(round(encode_rgb(lit) * 255.0));
        lit = decode_rgb(vec3<f32>(encoded | v.mask_fog.rgb) / 255.0);
    }
    o.color = vec4<f32>(lit, o.color.a);
    // Visibility is explicit. An unexplored anchor cannot exempt a whole building.
    if ((v.mask_fog.w & 1u) != 0u) {
        o.color = fog_ground(o.color, v.fog_pos, v.position.xy);
    }
    var local = textureLoad(depth_picture, at, 0).r;
    if (v.vertical.z < 0.0) {
        // Match the terrain raster's integer world row even at fractional zoom.
        local = floor(world.y) - v.vertical.y + 1.5;
    } else if (v.vertical.z > 0.5) {
        let row = v.vertical.x + f32(at.y);
        let own_bottom = v.vertical.x + f32(dims.y) - 1.0;
        let shared_bottom = v.vertical.y;
        local += (shared_bottom - floor((shared_bottom - row) / 3.0))
               - (own_bottom - floor((own_bottom - row) / 3.0));
    }
    o.depth = clamp(1.0 - (v.depth + local - camera.size.z) * camera.size.w, 0.0, 1.0);
    return o;
}
@fragment fn fs_main(v: Output) -> Fragment {
    return sample_sprite(v);
}
struct TaggedSprite { @location(0) color: vec4<f32>, @location(1) tag:f32, @builtin(frag_depth) depth:f32 };
@fragment fn fs_masked(v:Output)->TaggedSprite{
    let pixel=sample_sprite(v);
    let tag=select(0.5,1.,(v.mask_fog.w & 2u)!=0u);
    return TaggedSprite(pixel.color,select(0.,tag,light_sample_allowed(v.fog_pos)),pixel.depth);
}
@fragment fn fs_darken(v: Output) -> Fragment { return shade_shadow(v); }
@fragment fn fs_shadow_masked(v:Output)->TaggedSprite{
    let pixel=shade_shadow(v);
    return TaggedSprite(pixel.color,0.,pixel.depth);
}
fn shade_shadow(v: Output) -> Fragment {
    // A shadow is an observation of its receiving cell, even when its owner
    // remains authorized in unexplored terrain. Never mark the shroud itself.
    if (fog_uniform.options.x != 0u && (v.mask_fog.w & 1u) != 0u && fog_state(vec2<i32>(floor(v.fog_pos))) == 0u) { discard; }
    var o = sample_sprite(v);
    // White on an sRGB target becomes 0.5 encoded; other values retain
    // a constant linear-light multiplier, so their encoded ratios can differ.
    let factor = 1.0 - o.color.a * (1.0 - 0.21404114);
    o.color = vec4<f32>(vec3<f32>(factor), o.color.a);
    return o;
}
