// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

// Rasterize posed VXL materials into the ordinary world sprite cache.
// All parts of a frame share the same output span. No CPU readback is
// necessary to bind the resulting colour and world-depth textures.
struct Pose {
    base: vec4f,          // limb minimum, HVA translation scale
    step: vec4f,          // voxel size, signed scanline gradient
    hx: vec4f, hy: vec4f, hz: vec4f,
    yaw: vec4f,           // (sin, cos) for part and body
    tilt: vec4f,          // roll and pitch
    rock: vec4f,          // body roll and pitch
    normal: vec4f,        // tangent basis, rock enabled
    pivot: vec4f,         // scale pivot and scale (0 for plain heading)
    barrel: vec4f,
    mount: vec4f,
    receiver: vec4f,      // slope, shadow scale (0 for body), columns
}
struct Draw {
    pose: Pose,
    source: vec4u,        // model word offset, count, VPL offset + 1, tie base
    shape: vec4u,         // grid dimensions, camera-facing XYZ flags and bit 3 (multiple sections)
    image: vec4u,         // first depth word, padded row, width, height
    placement: vec4f,     // projected origin, sprite bottom, depth bias
    surface: vec4i,       // mask word offset, width (0 disables), height, host seed
    local: vec4i,         // crop origin in mask, local top, host depth bias
    pages: array<u32, 64>,
    palette: array<u32, 256>,
}
@group(0) @binding(0) var<storage, read> model: array<u32>;
@group(0) @binding(1) var<storage, read> jobs: array<Draw>;
@group(0) @binding(2) var<storage, read> groups: array<vec4u>;
@group(0) @binding(3) var<storage, read_write> planes: array<atomic<u32>>;

override choose_colour: bool = false;
override depth_steps: f32;
const tris = array<vec3u, 12>(
    vec3u(0, 1, 3), vec3u(0, 3, 2), vec3u(4, 6, 7), vec3u(4, 7, 5),
    vec3u(0, 4, 5), vec3u(0, 5, 1), vec3u(2, 3, 7), vec3u(2, 7, 6),
    vec3u(0, 2, 6), vec3u(0, 6, 4), vec3u(1, 5, 7), vec3u(1, 7, 3)
);

// Keep a product rounded to f32 before the next addition. A contracted
// multiply-add moves some cell centres across the pixel edge used by picks.
// The bounds are outside any admitted product (model coordinates <=4096,
// raster extent <=512, including the triangle weights times camera depth).
const limit = 1.e12;

fn mul(a: f32, b: f32) -> f32 {
    return clamp(a*b, -limit, limit);
}

fn products(a: vec3f, b: vec3f) -> vec3f {
    return clamp(a*b, vec3f(-limit), vec3f(limit));
}

fn transform(row: vec4f, point: vec4f) -> f32 {
    let term = clamp(row*point, vec4f(-limit), vec4f(limit));
    return term.x + term.y + term.z + term.w;
}

// Match the order of PreparedPose::model_point, including the distinct
// sampling origins for the body and the shadow.
fn project_cell(grid: vec3f, delta: vec3f, p: Pose) -> vec3f {
    let step = p.step.xyz;
    let local = select(p.base.xyz + products(grid + delta, step),
                       (p.base.xyz + products(grid, step)) + products(delta, step),
                       p.receiver.z > 0.);
    let point = vec4f(local, p.base.w);
    var u = transform(p.hx, point);
    var v = transform(p.hy, point);
    var z = transform(p.hz, point);
    let yaw = p.yaw;
    if p.pivot.w > 0. {
        let scaled = products(vec3f(u, v, z) - p.pivot.xyz, vec3f(p.pivot.w)) + p.pivot.xyz;
        let pivot = p.barrel.xyz;
        let arm = scaled - pivot;
        let t = p.tilt;
        let ry = mul(t.y, arm.y) - mul(t.x, arm.z) + pivot.y;
        let rz = mul(t.x, arm.y) + mul(t.y, arm.z) + pivot.z;
        let rx = mul(t.w, arm.x) - mul(t.z, rz - pivot.z) + pivot.x;
        z = mul(t.z, arm.x) + mul(t.w, rz - pivot.z) + pivot.z + p.mount.z;
        u = mul(yaw.y, rx) + mul(yaw.x, ry) + mul(yaw.w, p.mount.x) + mul(yaw.z, p.mount.y);
        v = -mul(yaw.x, rx) + mul(yaw.y, ry) - mul(yaw.z, p.mount.x) + mul(yaw.w, p.mount.y);
        let n = p.normal;
        if n.w > 0. {
            let a = mul(yaw.w, u) - mul(yaw.z, v);
            let b = mul(yaw.z, u) + mul(yaw.w, v);
            let sr = p.rock;
            let ly = mul(sr.y, b) - mul(sr.x, z);
            let lz = mul(sr.x, b) + mul(sr.y, z);
            let px = mul(sr.w, a) - mul(sr.z, lz);
            z = mul(sr.z, a) + mul(sr.w, lz);
            u = mul(yaw.w, px) + mul(yaw.z, ly);
            v = -mul(yaw.z, px) + mul(yaw.w, ly);
        }
        let tangent = (mul(n.x, u) + mul(n.y, v)) / (1. + n.z);
        let adjusted = vec3f(u - mul(n.x, tangent) + mul(n.x, z),
                             v - mul(n.y, tangent) + mul(n.y, z),
                             mul(z, n.z) - mul(n.x, u) - mul(n.y, v));
        u = adjusted.x;
        v = adjusted.y;
        z = adjusted.z;
    } else {
        let x = mul(yaw.y, u) + mul(yaw.x, v);
        v = -mul(yaw.x, u) + mul(yaw.y, v);
        u = x;
    }
    if p.receiver.z > 0. {
        u *= p.receiver.z;
        v *= p.receiver.z;
        z = mul(u, p.receiver.x) + mul(v, p.receiver.y);
    }
    return vec3f(
        mul(bitcast<f32>(0x3f354bfbu), u) + mul(bitcast<f32>(0x3f34bdcfu), v),
        -(mul(bitcast<f32>(0xbeb4d24bu), u) + mul(bitcast<f32>(0x3eb56087u), v) + mul(bitcast<f32>(0x3f5dab76u), z)),
        mul(bitcast<f32>(0x3f1c80e9u), u) + mul(bitcast<f32>(0xbf1cfc05u), v) + mul(bitcast<f32>(0x3f000e82u), z));
}

fn side(a: vec3f, b: vec3f, c: vec2f) -> f32 {
    return mul(b.x-a.x, c.y-a.y) - mul(b.y-a.y, c.x-a.x);
}

fn emit(pixel: u32, area: u32, z: f32, value: u32, mask: bool, compound: bool) {
    if mask {
        atomicStore(&planes[pixel+area], 1u);
        return;
    }
    // Ascending f32 keys for atomicMax. Collapse signed zero. Overlapping
    // sections use the same near-tie bins as Canvas::write.
    let bits = bitcast<u32>(select(z, 0., z==0.));
    var key = select(bits ^ 0x80000000u, ~bits, (bits & 0x80000000u)!=0u);
    if compound {
        key = bitcast<u32>(i32(round(z * depth_steps))) ^ 0x80000000u;
    }
    if !choose_colour {
        atomicMax(&planes[pixel], key);
    } else if atomicLoad(&planes[pixel])==key {
        atomicMax(&planes[pixel+area], value);
    }
}

fn lookup(job: u32, start: u32, normal: u32, colour: u32) -> u32 {
    if start==0u {return colour;}
    let word = jobs[job].pages[normal >> 2u];
    let page = (word >> ((normal & 3u)*8u)) & 255u;
    let remap = model[start - 1u + page*64u + (colour >> 2u)];
    return (remap >> ((colour & 3u)*8u)) & 255u;
}

@compute @workgroup_size(64)
fn raster(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) lane: u32) {
    let work = groups[group.x].xy;
    let job = work.x;
    let src = jobs[job].source;
    let index = work.y + lane;
    let compound = (jobs[job].shape.w & 8u) != 0u;
    let mask = jobs[job].pose.receiver.z > 0.;
    if index >= src.y || (choose_colour && mask) {return;}
    let at = src.x + index*2u;
    let voxel = model[at];
    let colour = voxel & 255u;
    if colour==0u && src.z==0u {return;}
    let grid = vec3u(voxel>>24u, (voxel>>16u)&255u, (voxel>>8u)&255u);
    var value = 0u;
    if choose_colour {
        let size = jobs[job].shape;
        let signs = (vec3u(size.w) & vec3u(1u, 2u, 4u)) != vec3u(0u);
        let face = select(size.xyz - 1u - grid, grid, signs);
        let rank = src.w + (face.x*size.y + face.y)*size.z + face.z;
        value = (rank<<8u) | lookup(job, src.z, model[at+1u], colour);
    }
    let p = jobs[job].pose;
    let image = jobs[job].image;
    let origin = jobs[job].placement.xy;
    let area = image.y * image.w;
    let columns = p.receiver.w > 0.;
    let coord = vec3f(grid);
    let centre = project_cell(coord, vec3f(.5,.5, select(.5, 0., columns)), p);
    let cell = vec2i(floor(centre.xy)-origin);
    if all(cell>=vec2i(0)) && all(cell<vec2i(image.zw)) {
        emit(image.x+u32(cell.x)+u32(cell.y)*image.y, area, centre.z, value, mask, compound);
    }
    var pts: array<vec3f, 8>;
    var lo = vec2f(1e9);
    var hi = vec2f(-1e9);
    for(var i=0u; i<select(8u, 4u, columns); i++) {
        let delta = vec3f(f32(i&1u), f32(i>>1u&1u), f32(i>>2u&1u));
        pts[i] = project_cell(coord, delta, p);
        lo = min(lo, pts[i].xy);
        hi = max(hi, pts[i].xy);
    }
    let first = max(vec2i(0), vec2i(ceil(lo-.5)-origin));
    let end = min(vec2i(image.zw), vec2i(floor(hi+.5)-origin));
    for(var y=first.y; y<end.y; y++) {
        for(var x=first.x; x<end.x; x++) {
            let pixel = image.x + u32(x) + u32(y)*image.y;
            if mask && atomicLoad(&planes[pixel+area])!=0u {continue;}
            let pos = origin + vec2f(f32(x), f32(y)) + .5;
            var z = -1e10;
            for(var i=0u; i<select(12u, 2u, columns); i++) {
                let tri = tris[i];
                let a=pts[tri.x]; let b=pts[tri.y]; let c=pts[tri.z];
                let det = side(a, b, c.xy);
                let w = vec3f(side(b, c, pos), side(c, a, pos), side(a, b, pos));
                if (det>=1e-6 && all(w>=vec3f(0.))) || (det<=-1e-6 && all(w<=vec3f(0.))) {
                    z=max(z,(mul(w.x, a.z) + mul(w.y, b.z) + mul(w.z, c.z))/det);
                }
            }
            if z > -1e9 {emit(pixel, area, z, value, mask, compound);}
        }
    }
}

@compute @workgroup_size(64)
fn resolve(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) lane: u32) {
    let work = groups[group.x].zw;
    let job = work.x;
    let image = jobs[job].image;
    let placement = jobs[job].placement;
    let at = work.y + lane;
    let pixel = image.x + at;
    let colour = pixel + image.y*image.w;
    let index = atomicLoad(&planes[colour]) & 255u;
    var rgba=0u;
    var depth=0.;
    if index!=0u {
        let row = at/image.y;
        if jobs[job].pose.receiver.z>0. {
            rgba=0xff000000u;
            depth=placement.y + f32(row) + 1.5;
        } else {
            rgba=jobs[job].palette[index];
            depth=placement.w;
            let gradient = jobs[job].pose.step.w;
            if gradient != 0. {
                depth+=placement.z + gradient * f32((image.w-1u-row)/3u);
            }
            let surface = jobs[job].surface;
            if surface.y > 0 {
                let local = jobs[job].local;
                let p = local.xy + vec2i(i32(at % image.y), i32(row));
                var delta = 0i;
                if all(p >= vec2i(0)) && all(p < surface.yz) {
                    let idx = u32(p.y * surface.y + p.x);
                    let word = model[u32(surface.x) + idx/4u];
                    delta = extractBits(bitcast<i32>(word), (idx % 4u)*8u, 8u);
                }
                depth = max(depth, f32(max(surface.w+delta,local.z+i32(row)+1)+local.w));
            }
        }
    }
    atomicStore(&planes[pixel], bitcast<u32>(depth));
    atomicStore(&planes[colour], rgba);
}
