// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Refraction, VXL antialiasing and HUD blur share at most two colour surfaces.
//! A stage always reads an earlier, authorized scene. Depth stays on the original
//! attachment across the transitions. Without post-processing there is no capture.
use super::*;
use crate::geometry::wave::{MAX_VERTICES, Sample};

const WAVE: &str = r#"
struct Camera { center_zoom: vec4<f32>, size: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var source: texture_2d<f32>;
struct Parameters {
    clip: vec4<i32>,
    region: vec4<i32>,
    kernel: vec4<f32>
};
@group(1) @binding(1) var<uniform> params: Parameters;
struct Input {
    @location(0) p: vec4<f32>,
    @location(1) fog_phase: vec4<f32>,
    @location(2) displacement: vec4<f32>,
    @location(3) tint: vec4<f32>
};
struct Output {
    @builtin(position) p: vec4<f32>,
    @location(0) side: f32,
    @location(1) fog_phase: vec4<f32>,
    @location(2) displacement: vec4<f32>,
    @location(3) tint: vec4<f32>
};
struct ScreenVertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
};
@vertex fn fullscreen(@builtin(vertex_index) i: u32) -> ScreenVertex {
    let uv = vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0;
    return ScreenVertex(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}
@fragment fn copy_scene(@builtin(position) p:vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(source,vec2<i32>(p.xy),0);
}
@fragment fn copy_masked(@builtin(position) p:vec4<f32>) -> MaskedScene {
    let at=vec2<i32>(p.xy);
    return MaskedScene(textureLoad(source,at,0),textureLoad(material,at,0).r);
}
@fragment fn composite(@builtin(position) p:vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(p.xy);
    if (any(pixel < params.region.xy) || any(pixel >= params.region.zw)) {
        return textureLoad(source, pixel, 0);
    }
    let hi = vec2<i32>(textureDimensions(source))-vec2<i32>(1);
    var color = vec4<f32>(0.);
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let point = clamp(pixel+vec2<i32>(x,y),vec2<i32>(0),hi);
            color += textureLoad(source,point,0) * params.kernel[abs(y)] * params.kernel[abs(x)];
        }
    }
    return color;
}
@vertex fn polygon(v: Input) -> Output {
    let p=(v.p.xy-camera.center_zoom.xy)*camera.center_zoom.z;
    let z=clamp(1.0-(v.p.z-camera.size.z)*camera.size.w,0.,1.);
    var o: Output;
    o.p=vec4<f32>(p*vec2(2.,-2.)/camera.size.xy,z,1.);
    o.side=v.p.w;
    o.fog_phase=v.fog_phase;
    o.displacement=vec4<f32>(v.displacement.xy*camera.center_zoom.z,v.displacement.zw);
    o.tint=v.tint;
    return o;
}
fn permitted(pos: vec2<f32>)->f32 {
    if (fog_uniform.options.x==0u) { return 1.; }
    if (fog_state(vec2<i32>(floor(pos)))!=2u) { return 0.; }
    let coverage=fog_weight(pos);
    return clamp(1.-coverage.x-coverage.y,0.,1.);
}
struct Refraction {color: vec4<f32>, origin:vec2<i32>, coverage:f32};
fn refracted(v: Output) -> Refraction {
    let amount=sin(v.fog_phase.z)*(1.-v.side*v.side)*v.fog_phase.w;
    let sample_at=vec2<i32>(floor(v.p.xy+amount*v.displacement.xy));
    if(any(sample_at<params.clip.xy)||any(sample_at>=params.clip.zw)){ discard; }
    // Do not move a bright pixel across an opaque fog boundary, even if the
    // beam segment ends on a visible cell on the far side of that boundary.
    let src=v.fog_phase.xy+amount*v.displacement.zw;
    let alpha=min(permitted(v.fog_phase.xy),permitted(src));
    if(alpha<=0.){ discard; }
    let base=textureLoad(source,vec2<i32>(v.p.xy),0);
    let sample_color=textureLoad(source,sample_at,0);
    let tint=v.tint.w*v.fog_phase.w*(1.-abs(v.side));
    let shifted=mix(sample_color.rgb,v.tint.rgb,tint);
    return Refraction(vec4<f32>(mix(base.rgb,shifted,alpha),base.a),sample_at,alpha);
}
@fragment fn refract_scene(v: Output) -> @location(0) vec4<f32> {return refracted(v).color;}
@fragment fn refract_masked(v: Output) -> MaskedScene {
    let ray=refracted(v);
    let displaced=textureLoad(material,ray.origin,0).r;
    let behind=textureLoad(material,vec2<i32>(v.p.xy),0).r;
    // Mixed fog or a translucent silhouette with ambiguous ownership is excluded.
    let safe=ray.coverage>=1. || behind==displaced;
    return MaskedScene(ray.color,select(0.,displaced,safe));
}
"#;

pub(super) struct Layer {
    pub(super) view: wgpu::TextureView,
    pub(super) mask: Option<wgpu::TextureView>,
    group: wgpu::BindGroup,
}
impl Layer {
    fn new(
        t: &Target<'_>,
        size: [u32; 2],
        background: &wgpu::BindGroupLayout,
        clip: &wgpu::Buffer,
        masked: bool,
    ) -> Self {
        let d = t.device;
        let texture = |format| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some("post-process surface"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
        };
        let view = texture(t.format);
        let mask = masked.then(|| texture(fxaa::MASK_FORMAT));
        let linear = d.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("VXL FXAA resolve"),
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("refraction source"),
            layout: background,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: clip.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(mask.as_ref().unwrap_or(&view)),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&linear),
                },
            ],
        });

        Self { view, mask, group }
    }
}

pub(super) struct Cache {
    size: [u32; 2],
    backdrop: Layer,
    second: Option<Layer>,
    layout: wgpu::BindGroupLayout,
    composite: wgpu::RenderPipeline,
    copy: fxaa::Pipeline,
    wave: fxaa::Pipeline,
    resolve: wgpu::RenderPipeline,
    samples: wgpu::Buffer,
    clip: wgpu::Buffer,
}

pub(super) struct Target<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub format: wgpu::TextureFormat,
    pub view: &'a wgpu::TextureView,
    pub depth: &'a wgpu::TextureView,
    pub clear: wgpu::Color,
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub fog_layout: &'a wgpu::BindGroupLayout,
    pub cache: &'a mut Option<Cache>,
}

impl Target<'_> {
    pub fn prepare(
        &mut self,
        extent: [u32; 2],
        scissor: Option<[u32; 4]>,
        samples: &[Sample],
        blur: Option<([u32; 4], u16)>,
        masked: bool,
    ) -> bool {
        let wave = scissor.filter(|_| !samples.is_empty());
        let stages =
            usize::from(wave.is_some()) + usize::from(blur.is_some()) + usize::from(masked);
        if stages == 0 {
            return false;
        }
        if self.cache.as_ref().is_none_or(|c| c.size != extent) {
            *self.cache = Some(Cache::new(self, extent, masked));
        }
        // Additional textures are allocated only when a combination is first used.
        let cache = self.cache.as_ref().unwrap();
        if masked && cache.backdrop.mask.is_none() {
            let layer = Layer::new(self, extent, &cache.layout, &cache.clip, true);
            self.cache.as_mut().unwrap().backdrop = layer;
        }
        let cache = self.cache.as_ref().unwrap();
        if stages >= 2
            && cache
                .second
                .as_ref()
                .is_none_or(|l| masked && l.mask.is_none())
        {
            let layer = Layer::new(self, extent, &cache.layout, &cache.clip, masked);
            self.cache.as_mut().unwrap().second = Some(layer);
        }
        let cache = self.cache.as_ref().unwrap();
        let [x, y, w, h] = scissor.unwrap_or_default();
        self.queue
            .write_buffer(&cache.clip, 0, bytemuck::cast_slice(&[x, y, x + w, y + h]));
        if wave.is_some() {
            self.queue
                .write_buffer(&cache.samples, 0, bytemuck::cast_slice(samples));
        }
        if let Some((rect, sigma)) = blur {
            self.queue
                .write_buffer(&cache.clip, 16, bytemuck::cast_slice(&rect));
            let factor = -0.5 / (f32::from(sigma.max(1)) * 0.01).powi(2);
            let a = factor.exp();
            let b = (4. * factor).exp();
            let norm = (1. + 2. * (a + b)).recip();
            self.queue.write_buffer(
                &cache.clip,
                32,
                bytemuck::cast_slice(&[norm, a * norm, b * norm, 0.]),
            );
        }
        wave.is_some()
    }
}

impl Cache {
    fn new(t: &Target<'_>, size: [u32; 2], masked: bool) -> Self {
        let d = t.device;
        let transient = |size, usage| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("refraction data"),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let samples = transient(
            (size_of::<Sample>() * MAX_VERTICES) as u64,
            wgpu::BufferUsages::VERTEX,
        );
        let clip = transient(48, wgpu::BufferUsages::UNIFORM);
        let sampled = |binding, filterable| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let background = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("refraction source"),
            entries: &[
                sampled(0, true),
                sampled(2, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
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
        let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(t.camera_layout), Some(&background), Some(t.fog_layout)],
            immediate_size: 0,
        });
        let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("world refraction"),
            source: wgpu::ShaderSource::Wgsl(
                format!("{}{}{}{}", WAVE, fxaa::SHADER, fog::SHADER, light::SHADER).into(),
            ),
        });
        let attrs = wgpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4,3=>Float32x4];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Sample>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attrs,
        })];
        let pipeline = |copy: bool, fragment: &str, masked: bool| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("refraction"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(if copy { "fullscreen" } else { "polygon" }),
                    compilation_options: Default::default(),
                    buffers: if copy { &[] } else { &buffers },
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &fxaa::targets(
                        wgpu::ColorTargetState {
                            format: t.format,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        },
                        masked,
                    ),
                }),
                primitive: Default::default(),
                depth_stencil: Some(depth_state(
                    false,
                    if copy {
                        wgpu::CompareFunction::Always
                    } else {
                        wgpu::CompareFunction::LessEqual
                    },
                )),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            size,
            backdrop: Layer::new(t, size, &background, &clip, masked),
            second: None,
            layout: background,
            copy: fxaa::Pipeline::new(true, |m| {
                pipeline(true, if m { "copy_masked" } else { "copy_scene" }, m)
            }),
            wave: fxaa::Pipeline::new(true, |m| {
                pipeline(false, if m { "refract_masked" } else { "refract_scene" }, m)
            }),
            composite: pipeline(true, "composite", false),
            resolve: pipeline(true, "fxaa", false),
            samples,
            clip,
        }
    }
    /// Odd stages feed the backdrop. The final stage always targets the screen.
    pub fn layer(&self, remaining: usize) -> &Layer {
        debug_assert!(remaining > 0);
        if remaining % 2 == 1 {
            &self.backdrop
        } else {
            self.second.as_ref().expect("multiple post-process stages")
        }
    }
    pub fn resolve(&self, pass: &mut wgpu::RenderPass<'_>, remaining: usize) {
        pass.set_pipeline(&self.resolve);
        pass.set_bind_group(1, &self.layer(remaining).group, &[]);
        pass.draw(0..3, 0..1);
    }
    pub fn composite(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(1, &self.backdrop.group, &[]);
        pass.draw(0..3, 0..1);
    }
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        [x, y, w, h]: [u32; 4],
        vertices: usize,
        masked: bool,
        remaining: usize,
    ) {
        pass.set_pipeline(self.copy.get(masked));
        pass.set_bind_group(1, &self.layer(remaining).group, &[]);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(self.wave.get(masked));
        pass.set_scissor_rect(x, y, w, h);
        pass.set_vertex_buffer(0, self.samples.slice(..));
        pass.draw(0..vertices as u32, 0..1);
    }
}
