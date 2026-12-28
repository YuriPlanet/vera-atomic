// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One immutable RGBA terrain atlas and its world-space triangle mesh.
use crate::geometry::{StaticGeometry, TextureVertex};
use std::error::Error;
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct TerrainPhase {
    pub palette: Option<(u8, u8, u32)>,
    pub shore: Option<ShorePhase>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ShorePhase {
    pub time_ms: u16,
    pub period_ms: u16,
    pub reach: u8,
    pub gain: u8,
}

impl TerrainPhase {
    #[cfg(test)]
    pub(crate) fn rotating(start: u8, end: u8, step: u32) -> Self {
        Self {
            palette: Some((start, end, step)),
            shore: None,
        }
    }
    fn uniform(self) -> [u32; 8] {
        let mut data = [0u32; 8];
        if let Some((start, end, step)) = self.palette {
            data[0..4].copy_from_slice(&[u32::from(start), u32::from(end), step, 1]);
        }
        if let Some(style) = self.shore {
            data[4..8].copy_from_slice(
                &[
                    style.time_ms,
                    style.period_ms,
                    u16::from(style.reach),
                    u16::from(style.gain),
                ]
                .map(u32::from),
            );
        }
        data
    }
}

const SHADER: &str = r#"
struct Camera { center_zoom: vec4<f32>, size: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var terrain: texture_2d<f32>;
@group(1) @binding(1) var terrain_depth: texture_2d<f32>;
@group(1) @binding(2) var terrain_indices: texture_2d<u32>;
@group(1) @binding(3) var terrain_palette: texture_2d<f32>;
struct SurfaceMotion { cycle:vec4<u32>, shore:vec4<u32> };
@group(1) @binding(4) var<uniform> motion: SurfaceMotion;
struct Input { @location(0) position: vec2<f32>, @location(1) uv: vec2<f32>, @location(2) depth: f32, @location(3) lighting: vec4<f32>, @location(4) fog_pos: vec2<f32>, @location(5) fog_owner: vec2<f32>, @location(6) corners:vec4<u32>, @location(7) slope:u32 };
struct Output {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) anchor_uv: vec2<f32>,
    @location(1) @interpolate(flat) anchor_world: vec2<f32>,
    @location(2) depth: f32,
    @location(3) @interpolate(flat) lighting: vec4<f32>,
    @location(4) fog_pos: vec2<f32>,
    @location(5) @interpolate(flat) fog_owner: vec2<f32>,
    @location(6) @interpolate(flat) corners:vec4<u32>,
    @location(7) @interpolate(flat) slope:u32,
};
struct Fragment { @location(0) color: vec4<f32>, @builtin(frag_depth) depth: f32 };
fn vertex(v: Input) -> Output {
    var o: Output;
    let p = (v.position - camera.center_zoom.xy) * camera.center_zoom.z;
    o.position = vec4<f32>(p.x * 2.0 / camera.size.x, -p.y * 2.0 / camera.size.y, 0.0, 1.0);
    o.anchor_uv = v.uv;
    o.anchor_world = v.position;
    o.depth = v.depth;
    o.lighting = v.lighting;
    o.fog_pos = v.fog_pos;
    o.fog_owner = v.fog_owner;
    o.corners=v.corners;
    o.slope=v.slope;
    return o;
}
@vertex fn vs_main(v: Input) -> Output { return vertex(v); }

@vertex fn vs_visibility(v: Input) -> Output {
    var o = vertex(v);
    let p = (v.position - fog_uniform.projection.xy) * fog_uniform.projection.zw;
    let unit = p / vec2<f32>(fog_uniform.stamp_mode.zw);
    o.position = vec4<f32>(unit * vec2<f32>(2., -2.) + vec2<f32>(-1., 1.), 0., 1.);
    return o;
}
fn map_coordinate(v:Output)->vec2<f32> {
    let origin=floor(v.fog_owner);
    let pos=v.fog_pos-origin;
    let dx=clamp(pos.x-pos.y,-1.,1.);
    let span=abs(dx);
    // Terrain is a projected diamond. Match the front/back heights of the
    // actual shared edges, including a projected face with zero screen height.
    let height=vec4<f32>((vec4<u32>(v.slope) >> vec4<u32>(0u,8u,16u,24u))&vec4<u32>(255u)) * 0.5;
    let side=select(height.w,height.y,dx>0.);
    let rear=span-mix(height.x,side,span);
    let front=2.-span-mix(height.z,side,span);
    let width=front-rear;
    let d=select(0.5,clamp((pos.x+pos.y-rear)/max(width,0.00001),0.,1.),width>0.00001);
    let at=vec2<f32>(max(dx,0.),max(-dx,0.))+vec2<f32>((1.-span)*d);
    // Overhangs and cliff side images still belong to their original tile.
    return origin + clamp(at,vec2<f32>(0.0002),vec2<f32>(0.9998));
}
fn tile_rgb(bits:u32)->vec3<f32>{
    return vec3<f32>((vec3<u32>(bits)>>vec3<u32>(0u,10u,20u))&vec3<u32>(1023u))/255.;
}
fn terrain_light(v:Output,position:vec2<f32>)->vec3<f32>{
    let middle=v.lighting.rgb*v.lighting.a;
    if(v.corners.x==0u){return middle;}
    let uv=fract(position);
    let a=tile_rgb(v.corners.x);
    let b=tile_rgb(v.corners.y);
    let c=tile_rgb(v.corners.z);
    let d=tile_rgb(v.corners.w);
    let gradient=mix(mix(a,b,uv.x),mix(d,c,uv.x),uv.y);
    // Preserve a cell-local point light at the centre without introducing an
    // edge step. A linear lighting field needs no correction.
    let factor=16.*uv.x*(1.-uv.x)*uv.y*(1.-uv.y);
    return clamp(gradient+(middle-(a+b+c+d)*0.25)*factor,vec3<f32>(0.),vec3<f32>(4.));
}
// The visibility and colour passes use identical alpha and depth tests.
// Atlas-to-world offsets are integral even at fractional camera positions.
fn tile_texel(v: Output, world: vec2<f32>) -> vec2<i32> {
    let atlas_size = vec2<f32>(textureDimensions(terrain));
    let offset = vec2<i32>(round(v.anchor_uv * atlas_size - v.anchor_world));
    return vec2<i32>(floor(world)) + offset;
}
fn tile_depth(depth: f32, texel: vec2<i32>) -> f32 {
    // TMP Z grows away from the viewer; the flat 30-row diamond centre is 15.
    let local = round(textureLoad(terrain_depth, texel, 0).r * 255.0);
    return clamp(1.0 - (depth + 15.0 - local - camera.size.z) * camera.size.w, 0.0, 1.0);
}
struct Visibility { @location(0) levels: vec2<f32>, @builtin(frag_depth) depth: f32 };
@fragment fn fs_visibility(v: Output) -> Visibility {
    let world = fog_uniform.projection.xy + v.position.xy / fog_uniform.projection.zw;
    let texel = tile_texel(v, world);
    if (textureLoad(terrain, texel, 0).a == 0.) { discard; }
    let state = fog_state(vec2<i32>(floor(v.fog_owner)));
    let levels = select(vec2<f32>(0.), vec2<f32>(1.),
        vec2<bool>(state == 0u, state != 2u && fog_uniform.options.y != 1u));
    return Visibility(levels, tile_depth(v.depth, texel));
}
fn shade(v: Output) -> Fragment {
    var out: Fragment;
    let world = (v.position.xy - camera.size.xy * 0.5) / camera.center_zoom.z + camera.center_zoom.xy;
    let texel = tile_texel(v, world);
    out.color = textureLoad(terrain, texel, 0);
    let water_cycle=motion.cycle;
    let wave=motion.shore;
    if (water_cycle.w != 0u || wave.y != 0u) {
      let packed = textureLoad(terrain_indices, texel, 0).r;
      let encoded=packed & 2047u;
        if (encoded>256u) {
            let distance=encoded-256u;
            if(distance<=wave.z && wave.y!=0u) {
                // Only the wet side of a mixed bank has a distance. Move a
                // narrow crest towards land and let it break at the edge.
                let path = f32(distance) / f32(wave.z);
                let drift = sin(dot(world,vec2<f32>(0.054,0.081))) * 0.075;
                let t = fract(f32(wave.x)/f32(wave.y) + drift);
                let v = 1.0 - smoothstep(0.0,0.35,abs(path+t*1.35-1.2));
                let gain = (f32(wave.w)*0.01)*v*sin(3.14159265*t);
                out.color=vec4<f32>(world_light(out.color.rgb,vec3<f32>(1.0+gain)),out.color.a);
            }
        } else if (water_cycle.w!=0u && encoded != 0u) {
        let index = encoded - 1u;
        if (index >= water_cycle.x && index <= water_cycle.y) {
            let span = water_cycle.y - water_cycle.x + 1u;
            let rotated = water_cycle.x + (index - water_cycle.x + water_cycle.z) % span;
            out.color = vec4<f32>(textureLoad(terrain_palette, vec2<i32>(i32(rotated), i32(packed>>11u)), 0).rgb, out.color.a);
        }
      }
    }
    var position=v.fog_pos;
    if (v.corners.x!=0u || fog_uniform.stamp_mode.y!=0u){position=map_coordinate(v);}
    out.color = vec4<f32>(world_light(out.color.rgb,terrain_light(v,position)), out.color.a);
    if (fog_uniform.options.x != 0u && fog_state(vec2<i32>(floor(v.fog_owner))) == 0u) {
        out.color = vec4<f32>(fog_uniform.color_opacity.rgb, out.color.a);
    } else {
        out.color = fog_ground(out.color,select(v.fog_pos,position,fog_uniform.stamp_mode.y!=0u), v.position.xy);
    }
    if (out.color.a == 0.0) { discard; }
    out.depth = tile_depth(v.depth, texel);
    return out;
}
struct TaggedTile { @location(0) color: vec4<f32>, @location(1) tag:f32, @builtin(frag_depth) depth:f32 };
@fragment fn fs_main(v:Output)->Fragment{return shade(v);}
@fragment fn fs_masked(v:Output)->TaggedTile{
    let tile=shade(v);
    let allowed=light_sample_allowed(v.fog_owner) && light_sample_allowed(select(v.fog_pos,map_coordinate(v),fog_uniform.stamp_mode.y!=0u));
    return TaggedTile(tile.color,select(0.,0.5,allowed),tile.depth);
}
"#;

pub(super) struct TexturedTerrain {
    pub pipeline: super::fxaa::Pipeline,
    pub visibility: wgpu::RenderPipeline,
    pub bind_group: wgpu::BindGroup,
    pub buffer: wgpu::Buffer,
    cycle_buffer: wgpu::Buffer,
    last_cycle: std::cell::Cell<Option<TerrainPhase>>,
    has_indices: bool,
}

impl TexturedTerrain {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        camera_layout: &wgpu::BindGroupLayout,
        fog_layout: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
        terrain: &StaticGeometry,
    ) -> Result<Option<Self>, Box<dyn Error>> {
        let Some(atlas) = terrain.texture() else {
            return Ok(None);
        };
        let dimensions = wgpu::Extent3d {
            width: atlas.width,
            height: atlas.height,
            depth_or_array_layers: 1,
        };
        let limit = device.limits().max_texture_dimension_2d;
        let expected = u64::from(atlas.width) * u64::from(atlas.height) * 4;
        if atlas.width == 0
            || atlas.height == 0
            || atlas.width > limit
            || atlas.height > limit
            || expected != atlas.rgba.len() as u64
            || u64::from(atlas.width) * u64::from(atlas.height) != atlas.depth.len() as u64
            || (!atlas.indices.is_empty() && atlas.indices.len() != atlas.depth.len())
            || atlas.palette.is_empty()
            || !atlas.palette.len().is_multiple_of(1024)
            || atlas.palette.len() > 32 * 1024
            || terrain.texture_vertices().len() != terrain.terrain_vertex_count()
        {
            return Err("terrain atlas dimensions or geometry do not match the GPU limits".into());
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain atlas"),
            size: dimensions,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.width * 4),
                rows_per_image: Some(atlas.height),
            },
            dimensions,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain depth atlas"),
            size: dimensions,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &depth_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.depth,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.width),
                rows_per_image: Some(atlas.height),
            },
            dimensions,
        );
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let has_indices = !atlas.indices.is_empty();
        let index_dimensions = if has_indices {
            dimensions
        } else {
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            }
        };
        let indices = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain palette indices"),
            size: index_dimensions,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let zero_index = [0_u16];
        let index_data = if has_indices {
            &atlas.indices[..]
        } else {
            &zero_index[..]
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &indices,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(index_data),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(index_dimensions.width * 2),
                rows_per_image: Some(index_dimensions.height),
            },
            index_dimensions,
        );
        let index_view = indices.create_view(&Default::default());
        let palette_size = wgpu::Extent3d {
            width: 256,
            height: (atlas.palette.len() / 1024) as u32,
            depth_or_array_layers: 1,
        };
        let palette = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain palette"),
            size: palette_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &palette,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.palette,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(1024),
                rows_per_image: Some(palette_size.height),
            },
            palette_size,
        );
        let palette_view = palette.create_view(&Default::default());
        let cycle_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("terrain water cycle"),
            contents: bytemuck::cast_slice(&[0_u32; 8]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let atlas_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain atlas layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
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
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("terrain atlas"),
            layout: &atlas_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&index_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&palette_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: cycle_buffer.as_entire_binding(),
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("textured terrain layout"),
            bind_group_layouts: &[Some(camera_layout), Some(&atlas_layout), Some(fog_layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("textured terrain"),
            source: wgpu::ShaderSource::Wgsl(
                format!("{SHADER}{}{}", super::fog::SHADER, super::light::SHADER).into(),
            ),
        });
        let create = |vertex, fragment, targets: &[Option<wgpu::ColorTargetState>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("textured terrain"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TextureVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32, 3 => Float32x4,6=>Uint32x4,7=>Uint32],
                }), Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![4 => Float32x2, 5 => Float32x2],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets,
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(super::depth_state(true, wgpu::CompareFunction::LessEqual)),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
        };
        let pipeline = super::fxaa::Pipeline::new(true, |masked| {
            create(
                "vs_main",
                if masked { "fs_masked" } else { "fs_main" },
                &super::fxaa::targets(
                    wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    },
                    masked,
                ),
            )
        });
        let visibility = create(
            "vs_visibility",
            "fs_visibility",
            &[Some(super::fog::projection::FORMAT.into())],
        );
        let contents = bytemuck::cast_slice(terrain.texture_vertices());
        super::buffer_limit::capacity(contents.len() as u64, 0, device.limits().max_buffer_size)?;
        let buffer = if contents.is_empty() {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("textured terrain"),
                size: 4,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        } else {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("textured terrain"),
                contents,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            })
        };
        Ok(Some(Self {
            pipeline,
            visibility,
            bind_group,
            buffer,
            cycle_buffer,
            last_cycle: std::cell::Cell::new(None),
            has_indices,
        }))
    }

    pub(super) fn set_cycle(&self, queue: &wgpu::Queue, cycle: Option<TerrainPhase>) {
        let cycle = if self.has_indices { cycle } else { None };
        if self.last_cycle.get() == cycle {
            return;
        }
        let values = cycle.unwrap_or_default().uniform();
        queue.write_buffer(&self.cycle_buffer, 0, bytemuck::cast_slice(&values));
        self.last_cycle.set(cycle);
    }

    #[cfg(feature = "app")]
    pub(super) fn cycle(&self) -> Option<TerrainPhase> {
        self.last_cycle.get()
    }
}
