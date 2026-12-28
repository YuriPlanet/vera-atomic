// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local visibility texture and shared world shading.
use crate::geometry::FogRender;
mod edge;
pub(super) mod projection;
mod stamps;

pub(super) const GROUND_SHADER: &str = r#"
struct Camera { center_zoom: vec4<f32>, size: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
struct Input { @location(0) position: vec2<f32>, @location(1) color: vec4<f32>, @location(2) depth: f32, @location(3) fog_pos: vec2<f32> };
struct Output { @builtin(position) position: vec4<f32>, @location(0) color: vec4<f32>, @location(1) fog_pos: vec2<f32> };
@vertex fn vs_main(v: Input) -> Output {
    var o: Output;
    let p = (v.position - camera.center_zoom.xy) * camera.center_zoom.z;
    let z = clamp(1.0 - (v.depth - camera.size.z) * camera.size.w, 0.0, 1.0);
    o.position = vec4<f32>(p.x * 2.0 / camera.size.x, -p.y * 2.0 / camera.size.y, z, 1.0);
    o.color = v.color; o.fog_pos = v.fog_pos; return o;
}
fn shade(v:Output)->vec4<f32>{return fog_ground(v.color,v.fog_pos,v.position.xy);}
fn world_tag(v:Output)->f32{return select(0.,0.5,light_sample_allowed(v.fog_pos));}
"#;

pub(super) const MARKER_SHADER: &str = r#"
struct Camera { center_zoom: vec4<f32>, size: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
struct Input { @location(0) position: vec2<f32>, @location(1) color: vec4<f32>, @location(2) depth: f32, @location(3) fog_pos: vec3<f32> };
struct Output { @builtin(position) position: vec4<f32>, @location(0) color: vec4<f32>, @location(1) fog_pos: vec3<f32> };
@vertex fn vs_main(v: Input) -> Output {
    var o: Output;
    let p = (v.position - camera.center_zoom.xy) * camera.center_zoom.z;
    let z = clamp(1.0 - (v.depth - camera.size.z) * camera.size.w, 0.0, 1.0);
    o.position = vec4<f32>(p.x * 2.0 / camera.size.x, -p.y * 2.0 / camera.size.y, z, 1.0);
    o.color = v.color; o.fog_pos = v.fog_pos; return o;
}
fn premul(c:vec4<f32>)->vec4<f32>{return vec4<f32>(c.rgb*c.a,c.a);}
fn world_tag(v:Output)->f32{return select(0.,0.5,light_sample_allowed(v.fog_pos.xy));}
fn shade(v:Output)->vec4<f32> {
    if (v.fog_pos.z == 0.0) { return premul(v.color); }
    if (v.fog_pos.z > 1.5) {
        var coverage=vec2<f32>(0.);
        if (fog_uniform.options.x!=0u){
            if (fog_state(vec2<i32>(floor(v.fog_pos.xy))) == 0u) { discard; }
            coverage=fog_masks(v.fog_pos.xy, projected_weight(v.position.xy));
        }
        let color=brightness(v.color,v.position.xy,v.fog_pos.xy);
        let lit=world_light(color.rgb,vec3<f32>(1.0 - fog_uniform.color_opacity.a * coverage.y));
        let alpha=v.color.a * (1.0-coverage.x);
        // Emitted light fades without attenuating the destination.
        return vec4<f32>(lit*alpha,select(alpha,0.0,v.fog_pos.z>2.5));
    }
    if(fog_uniform.options.x==0u){return premul(v.color);}
    var color = fog_sprite(brightness(v.color, v.position.xy, v.fog_pos.xy), v.fog_pos.xy);
    if (fog_state(vec2<i32>(floor(v.fog_pos.xy))) == 2u) {
        let coverage = fog_masks(v.fog_pos.xy, projected_weight(v.position.xy));
        color.a *= clamp(1.0 - 0.5 * (coverage.x + coverage.y), 0.5, 1.0);
    }
    return premul(color);
}
"#;

pub(super) const SHADER: &str = r#"
struct FogUniform {
    bounds: vec4<i32>,
    color_opacity: vec4<f32>,
    options: vec4<u32>,
    stamp_bounds: vec4<i32>,
    stamp_mode: vec4<u32>,
    projection: vec4<f32>,
};
@group(2) @binding(0) var<uniform> fog_uniform: FogUniform;
@group(2) @binding(1) var fog_texture: texture_2d<u32>;
@group(2) @binding(2) var shroud_frames: texture_2d_array<u32>;
@group(2) @binding(3) var fog_frames: texture_2d_array<u32>;
@group(2) @binding(4) var stamp_pixels: texture_2d<u32>;
@group(2) @binding(5) var terrain_fog: texture_2d<f32>;
@group(2) @binding(6) var terrain_sampler: sampler;

// At a cliff the adjacent screen pixel can belong to a cell several rows
// away. Fade only towards greater darkness. The owner and gameplay visibility
// remain decisive, including at the exact boundary and through transparent art.
fn projected_weight(screen: vec2<f32>) -> vec2<f32> {
    if (fog_uniform.stamp_mode.z == 0u) { return vec2<f32>(0.); }
    let world = (screen - camera.size.xy * 0.5) / camera.center_zoom.z + camera.center_zoom.xy;
    let at = (world - fog_uniform.projection.xy) * fog_uniform.projection.zw;
    let uv = at / vec2<f32>(fog_uniform.stamp_mode.zw);
    let density = textureSampleLevel(terrain_fog, terrain_sampler, uv, 0.).rg;
    // A convex corner covers a quarter of a symmetric filter. Finish
    // feathering there so an elevated corner cannot cut a step in the water.
    return smoothstep(vec2<f32>(0.005), vec2<f32>(0.24), density);
}
fn brightness(color: vec4<f32>, screen: vec2<f32>, pos: vec2<f32>) -> vec4<f32> {
    let bounds = fog_uniform.stamp_bounds;
    if (bounds.z == 0) { return color; }
    let world = (screen - camera.size.xy * 0.5) / camera.center_zoom.z + camera.center_zoom.xy;
    let uv = vec2<i32>(floor(world)) - bounds.xy;
    if (any(uv < vec2<i32>(0)) || any(uv >= bounds.zw)) { return color; }
    if (fog_uniform.options.x != 0u && fog_state(vec2<i32>(floor(pos))) != 2u) { return color; }
    let light = textureLoad(stamp_pixels, uv, 0);
    let channels = select(light.rrr,light.rgb, fog_uniform.stamp_mode.x != 0u);
    return vec4<f32>(world_light(color.rgb,vec3<f32>(channels) / 127.0),color.a);
}
fn fog_state(cell: vec2<i32>) -> u32 {
    let at = cell - fog_uniform.bounds.xy;
    if (any(at < vec2<i32>(0)) || any(at >= fog_uniform.bounds.zw)) { return 0u; }
    return min(textureLoad(fog_texture, at, 0).r, 2u);
}
// A cleared material sample cannot be used as an antialiasing neighbour.
fn light_sample_allowed(pos:vec2<f32>)->bool {
    return fog_uniform.options.x==0u || fog_state(vec2<i32>(floor(pos)))==2u;
}
fn fog_level(cell: vec2<i32>) -> vec2<f32> {
    let state = fog_state(cell);
    if (state == 0u) { return vec2<f32>(1.0, 0.0); }
    if (state == 1u && fog_uniform.options.y != 1u) { return vec2<f32>(0.0, 1.0); }
    return vec2<f32>(0.0, 0.0);
}
fn edge_frame(cell: vec2<i32>, threshold: u32) -> u32 {
    var frame = 0u;
    if (fog_state(cell + vec2<i32>(0, -1)) < threshold) { frame |= 1u; }
    if (fog_state(cell + vec2<i32>(1, 0)) < threshold) { frame |= 2u; }
    if (fog_state(cell + vec2<i32>(0, 1)) < threshold) { frame |= 4u; }
    if (fog_state(cell + vec2<i32>(-1, 0)) < threshold) { frame |= 8u; }
    // A cardinal edge subsumes the two corners touching it. Remaining
    // corners select compound frames on the 47-frame diamond sheet.
    let covered = frame | ((frame << 1u) & 15u) | (frame >> 3u);
    if (covered == 15u) { return frame; }
    var corners = 0u;
    if ((covered & 1u)==0u && fog_state(cell+vec2<i32>(-1,-1)) < threshold) { corners |= 1u; }
    if ((covered & 2u)==0u && fog_state(cell+vec2<i32>(1,-1)) < threshold) { corners |= 2u; }
    if ((covered & 4u)==0u && fog_state(cell+vec2<i32>(1,1)) < threshold) { corners |= 4u; }
    if ((covered & 8u)==0u && fog_state(cell+vec2<i32>(-1,1)) < threshold) { corners |= 8u; }
    if (corners == 0u) { return select(frame,255u,frame==0u); }
    if (frame == 0u) {
        let corner_frames = array<u32,16>(255u,32u,33u,36u,34u,44u,37u,40u,35u,39u,45u,43u,38u,42u,41u,46u);
        return corner_frames[corners];
    }
    let side = firstTrailingBit(frame);
    if (countOneBits(corners)==2u) { return 28u+side; }
    if (countOneBits(frame)==2u) {
        // NE, ES, SW and WN with the far corner also hidden.
        let bent_frames = array<u32,4>(18u,20u,23u,22u);
        let first = frame & ((frame >> 1u) | ((frame & 1u) << 3u));
        return bent_frames[firstTrailingBit(first)];
    }
    let opposite = 1u << ((side+2u)&3u);
    let reverse_frames = array<u32,4>(16u,17u,19u,21u);
    return select(24u+side,reverse_frames[side],corners==opposite);
}
fn edge_value(frames: texture_2d_array<u32>, cell: vec2<i32>, local: vec2<f32>, threshold: u32) -> vec2<f32> {
    let frame = edge_frame(cell, threshold);
    if (frame == 255u || frame >= textureNumLayers(frames)) { return vec2<f32>(0.0, 0.0); }
    let dims = vec2<f32>(textureDimensions(frames));
    let uv = vec2<f32>((local.x - local.y) * 0.5 + 0.5, (local.x + local.y) * 0.5);
    let pos = uv * dims - 0.5;
    let base = vec2<i32>(floor(pos));
    let fraction = fract(pos);
    // FE is a missing sample. Interpolate coverage, never byte indices or
    // the transparent marker. Stay in the selected diamond and array layer.
    var total = 0.0;
    var coverage = 0.0;
    for (var i=0; i<4; i++) {
        let delta = vec2<i32>(i&1, i>>1);
        let at = clamp(base + delta, vec2<i32>(0), vec2<i32>(dims)-1);
        let byte = textureLoad(frames, at, i32(frame), 0).r;
        if (byte == 254u || (threshold == 2u && byte > 127u)) { continue; }
        let taps = select(1.0-fraction, fraction, delta == vec2<i32>(1));
        let weight = taps.x*taps.y;
        total += weight;
        coverage += weight * (1.0 - f32(min(byte,127u)) / 127.0);
    }
    if (total <= 0.0) {return vec2<f32>(0.0);}
    return vec2<f32>(clamp(coverage/total,0.0,1.0),1.0);
}
// A compact radial kernel is evaluated in continuous map coordinates. At each
// diamond boundary the entering/leaving row has zero weight. The two masks
// share the same nine state reads; no terrain colour is sampled here.
// Three centered quadratic B-spline weights. The kernel and its first
// derivative agree at cell boundaries. Moving the camera never changes the
// world-space footprint and neither side samples the other side's terrain.
fn fog_basis(t:f32) -> vec3<f32> {
    let d=t-0.5;
    return vec3<f32>(0.5*(1.-t)*(1.-t),0.75-d*d,0.5*t*t);
}
fn smooth_fog_weight(cell: vec2<i32>, local: vec2<f32>, state: u32, projected: vec2<f32>) -> vec2<f32> {
    let wx=fog_basis(local.x);
    let wy=fog_basis(local.y);
    var density=vec2<f32>(0.);
    var enclosed=vec2<f32>(0.);
    for(var y=0;y<3;y++){
        for(var x=0;x<3;x++){
            if(x==1 && y==1){continue;}
            let neighbor=fog_state(cell+vec2<i32>(x-1,y-1));
            let dark=select(vec2<f32>(0.),vec2<f32>(1.),vec2<bool>(neighbor==0u,neighbor!=2u));
            density+=dark*wx[x]*wy[y];
            // At the cell centre the neighbouring weights are 6/64 and 1/64.
            enclosed+=dark*select(1.,6.,x==1 || y==1);
        }
    }
    // A touching dark neighbour contributes at least 1/4 at a shared edge,
    // even at a shared corner. The dark side itself is always fully covered.
    let feather=smoothstep(vec2<f32>(0.),vec2<f32>(0.25),density);
    // Reserve the centre lift for genuinely isolated clearings. A fully
    // isolated cell weighs 4*6+4. At the tip of a sight radius the previous
    // broad ramp reopened a separate bright dot beyond the dark contour.
    // The aperture and its derivative both vanish along a cell boundary.
    let inner=4.*local*(vec2<f32>(1.)-local);
    let aperture=inner.x*inner.y;
    // A diagonal half-plane weighs 6+6+1, a saturated centre 16. Do
    // not lift the shoulder of a straight edge. With even one open side
    // enclosure cannot exceed 3*6+4. Only a fully enclosed centre needs
    // strong relief from both filters.
    let narrow = smoothstep(vec2<f32>(13.), vec2<f32>(16.), enclosed) / 32.;
    let island = max(narrow, smoothstep(vec2<f32>(22.), vec2<f32>(28.), enclosed));
    let coverage=max(feather,projected)*(vec2<f32>(1.)-0.8*aperture*aperture*island);
    let fog=select(coverage.y,1.,state==1u);
    return vec2<f32>(coverage.x,select(fog,0.,fog_uniform.options.y==1u));
}
fn fog_weight(pos: vec2<f32>) -> vec2<f32> {
    return fog_masks(pos, vec2<f32>(0.));
}
fn fog_masks(pos: vec2<f32>, projected: vec2<f32>) -> vec2<f32> {
    let cell = vec2<i32>(floor(pos));
    let local = fract(pos);
    let center = fog_level(cell);
    // Never reveal unexplored terrain, including the dark side of an edge.
    if (fog_state(cell) == 0u) { return center; }
    if (fog_uniform.stamp_mode.y != 0u) {
        return smooth_fog_weight(cell,local,fog_state(cell),projected);
    }
    let edge = 0.15;
    var result = center;
    let west = clamp((edge - local.x) / edge, 0.0, 1.0) * 0.5;
    let east = clamp((local.x - (1.0 - edge)) / edge, 0.0, 1.0) * 0.5;
    let north = clamp((edge - local.y) / edge, 0.0, 1.0) * 0.5;
    let south = clamp((local.y - (1.0 - edge)) / edge, 0.0, 1.0) * 0.5;
    result = mix(result, fog_level(cell + vec2<i32>(-1, 0)), west);
    result = mix(result, fog_level(cell + vec2<i32>(1, 0)), east);
    result = mix(result, fog_level(cell + vec2<i32>(0, -1)), north);
    result = mix(result, fog_level(cell + vec2<i32>(0, 1)), south);
    let state = fog_state(cell);
    if (fog_uniform.options.z != 0u && state != 0u) {
        let value = edge_value(shroud_frames, cell, local, 1u);
        if (value.y != 0.0) { result.x = value.x; }
    }
    if (fog_uniform.options.w != 0u && fog_uniform.options.y != 1u) {
        // The visible diamond carries the entire transition. Interpolating
        // back toward its visible neighbour from the already fogged side
        // would draw a second, bright fringe along each diamond edge.
        if (state == 1u) {
            result.y = 1.0;
        } else {
            let value = edge_value(fog_frames, cell, local, 2u);
            if (value.y != 0.0) { result.y = value.x; }
        }
    }
    return result;
}
fn fog_ground(color_in: vec4<f32>, pos: vec2<f32>, screen: vec2<f32>) -> vec4<f32> {
    let color = brightness(color_in, screen, pos);
    if (fog_uniform.options.x == 0u) { return color; }
    let coverage = fog_masks(pos, projected_weight(screen));
    if (all(coverage == vec2<f32>(0.0))) { return color; }
    if (coverage.x >= 1.0) { return vec4<f32>(fog_uniform.color_opacity.rgb, color.a); }
    // The masks describe screen brightness. A small nonzero mask in
    // linear RGB used to reveal a much brighter, serrated strip at black.
    let level = (1.0 - fog_uniform.color_opacity.a * coverage.y) * (1.0 - coverage.x);
    let base = world_light(color.rgb, vec3<f32>(level));
    if (coverage.x == 0.0 || all(fog_uniform.color_opacity.rgb == vec3<f32>(0.0))) {
        return vec4<f32>(base,color.a);
    }
    let shade = world_light(fog_uniform.color_opacity.rgb, vec3<f32>(coverage.x));
    return vec4<f32>(base + shade, color.a);
}
fn fog_sprite(color: vec4<f32>, pos: vec2<f32>) -> vec4<f32> {
    if (fog_uniform.options.x == 0u) { return color; }
    let state = fog_state(vec2<i32>(floor(pos)));
    // Snapshots already filter enemies. Authorized own/allied sprites stay visible.
    let strength = select(1.0, 1.0 - fog_uniform.color_opacity.a, state == 1u && fog_uniform.options.y != 1u);
    return vec4<f32>(world_light(color.rgb, vec3<f32>(strength)), color.a);
}
"#;

pub(super) struct FogGpu {
    pub layout: wgpu::BindGroupLayout,
    pub bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    texture: wgpu::Texture,
    size: [u32; 2],
    cells: Vec<u8>,
    shroud: edge::EdgeTexture,
    fog: edge::EdgeTexture,
    stamps: stamps::Stamps,
    pub projection: projection::Projection,
    srgb: bool,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FogUniform {
    bounds: [i32; 4],
    color_opacity: [f32; 4],
    options: [u32; 4],
    stamp_bounds: [i32; 4],
    stamp_mode: [u32; 4],
    projection: [f32; 4],
}

impl FogGpu {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fog layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fog uniform"),
            size: std::mem::size_of::<FogUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let texture = Self::texture(device, [1, 1]);
        let shroud = edge::EdgeTexture::empty(device, queue);
        let fog = edge::EdgeTexture::empty(device, queue);
        let stamps = stamps::Stamps::new(device);
        let projection = projection::Projection::new(device);
        let bind = Self::bind(
            device,
            &layout,
            &uniform,
            &texture,
            [&shroud, &fog],
            &stamps,
            &projection,
        );
        let mut fog = Self {
            layout,
            bind,
            uniform,
            texture,
            size: [1, 1],
            cells: Vec::new(),
            shroud,
            fog,
            stamps,
            projection,
            srgb: format.is_srgb(),
        };
        fog.update(device, queue, None, &[], None)
            .expect("default fog texture");
        fog
    }
    fn texture(device: &wgpu::Device, size: [u32; 2]) -> wgpu::Texture {
        Self::world_texture(device, size, wgpu::TextureFormat::R8Uint)
    }
    fn world_texture(
        device: &wgpu::Device,
        size: [u32; 2],
        format: wgpu::TextureFormat,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("observer world mask"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }
    fn bind(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniform: &wgpu::Buffer,
        texture: &wgpu::Texture,
        [shroud, fog]: [&edge::EdgeTexture; 2],
        stamps: &stamps::Stamps,
        projection: &projection::Projection,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("observer world mask"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&shroud.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&fog.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(
                        &stamps.texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&projection.output),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::Sampler(&projection.sampler),
                },
            ],
        })
    }
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        fog: Option<&FogRender>,
        stamps: &[crate::geometry::LightStamp],
        terrain_camera: Option<&crate::Camera>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (size, min, cells, color, opacity, mode, enabled) = if let Some(fog) = fog {
            let view = &fog.view;
            let size = [view.width, view.height];
            let len = u64::from(size[0]) * u64::from(size[1]);
            if size.contains(&0)
                || size
                    .iter()
                    .any(|&v| v > device.limits().max_texture_dimension_2d || v > i32::MAX as u32)
                || len != view.cells.len() as u64
                || !fog.fog_opacity.is_finite()
                || !(0.0..=1.0).contains(&fog.fog_opacity)
            {
                return Err("invalid observer fog texture or style".into());
            }
            (
                size,
                view.min,
                &view.cells[..],
                fog.shroud_color,
                fog.fog_opacity,
                u32::from(matches!(
                    view.mode,
                    engine_render_proto::fog::FogMode::ShroudOnly
                )),
                1u32,
            )
        } else {
            ([1, 1], [0, 0], &[2u8][..], [0; 3], 0.0, 0, 0)
        };
        #[cfg(feature = "app")]
        let edge_changed =
            self.shroud
                .update(device, queue, fog.and_then(|v| v.shroud_mask.as_ref()))?
                | self
                    .fog
                    .update(device, queue, fog.and_then(|v| v.fog_mask.as_ref()))?;
        #[cfg(not(feature = "app"))]
        let edge_changed = false;
        let size_changed = size != self.size;
        if size_changed {
            self.texture = Self::texture(device, size);
            self.size = size;
            self.cells.clear();
        }
        let stamp_changed = self.stamps.update(device, queue, stamps);
        let smooth = fog.is_some_and(|f| f.smooth_edges);
        let changed = self.cells != cells;
        let (grid, resized) = self.projection.prepare(
            device,
            terrain_camera.filter(|_| smooth),
            min,
            mode,
            changed,
        );
        if size_changed || edge_changed || stamp_changed || resized {
            self.bind = Self::bind(
                device,
                &self.layout,
                &self.uniform,
                &self.texture,
                [&self.shroud, &self.fog],
                &self.stamps,
                &self.projection,
            );
        }
        if changed {
            // Unknown byte values fail closed rather than becoming visible.
            self.cells.clear();
            self.cells.extend_from_slice(cells);
            let normalized: Vec<_> = cells.iter().map(|&v| if v <= 2 { v } else { 0 }).collect();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &normalized,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size[0]),
                    rows_per_image: Some(size[1]),
                },
                wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
            );
        }
        let to_linear = |byte: u8| {
            let value = f32::from(byte) / 255.0;
            if !self.srgb {
                value
            } else if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        let uniform = FogUniform {
            stamp_bounds: self.stamps.bounds,
            stamp_mode: [
                u32::from(self.stamps.rgb()),
                u32::from(smooth),
                grid.size[0],
                grid.size[1],
            ],
            projection: grid.world,
            bounds: [min[0], min[1], size[0] as i32, size[1] as i32],
            color_opacity: [
                to_linear(color[0]),
                to_linear(color[1]),
                to_linear(color[2]),
                opacity,
            ],
            options: [
                enabled,
                mode,
                {
                    #[cfg(feature = "app")]
                    {
                        u32::from(fog.is_some_and(|v| v.shroud_mask.is_some()))
                    }
                    #[cfg(not(feature = "app"))]
                    {
                        0
                    }
                },
                {
                    #[cfg(feature = "app")]
                    {
                        u32::from(fog.is_some_and(|v| v.fog_mask.is_some()))
                    }
                    #[cfg(not(feature = "app"))]
                    {
                        0
                    }
                },
            ],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        Ok(())
    }
}
