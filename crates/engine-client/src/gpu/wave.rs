// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Lazily capture the world colour buffer for camera-relative refraction.
//! A tooltip can request a second composite after HUD submission. Both passes
//! see only already-authorized pixels. With neither request no capture is made.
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
@vertex fn fullscreen(@builtin(vertex_index) i:u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i&1u)*4.-1.,f32(i>>1u)*4.-1.,0.,1.);
}
@fragment fn copy_scene(@builtin(position) p:vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(source,vec2<i32>(p.xy),0);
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
@fragment fn refract_scene(v: Output) -> @location(0) vec4<f32> {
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
    return vec4<f32>(mix(base.rgb,shifted,alpha),base.a);
}
"#;

struct Layer {
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}
impl Layer {
    fn new(
        t: &Target<'_>,
        size: [u32; 2],
        background: &wgpu::BindGroupLayout,
        clip: &wgpu::Buffer,
    ) -> Self {
        let d = t.device;
        let view = d
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("refraction background"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: t.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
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
            ],
        });

        Self { view, group }
    }
}

pub(super) struct Cache {
    size: [u32; 2],
    backdrop: Layer,
    simultaneous_wave: Option<Layer>,
    layout: wgpu::BindGroupLayout,
    composite: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    wave: wgpu::RenderPipeline,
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
    ) -> bool {
        let wave = scissor.filter(|_| !samples.is_empty());
        if wave.is_none() && blur.is_none() {
            return false;
        }
        if self.cache.as_ref().is_none_or(|c| c.size != extent) {
            *self.cache = Some(Cache::new(self, extent));
        }
        let cache = self.cache.as_ref().unwrap();
        let [x, y, w, h] = wave.unwrap_or_default();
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
            if wave.is_some() && cache.simultaneous_wave.is_none() {
                let extra = Layer::new(self, extent, &cache.layout, &cache.clip);
                self.cache.as_mut().unwrap().simultaneous_wave = Some(extra);
            }
        }
        wave.is_some()
    }
}

impl Cache {
    fn new(t: &Target<'_>, size: [u32; 2]) -> Self {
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
        let background = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("refraction source"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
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
                format!("{}{}{}", WAVE, fog::SHADER, light::SHADER).into(),
            ),
        });
        let attrs = wgpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4,3=>Float32x4];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Sample>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attrs,
        })];
        let pipeline = |copy: bool, fragment: &str| {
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
                    targets: &[Some(wgpu::ColorTargetState {
                        format: t.format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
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
            backdrop: Layer::new(t, size, &background, &clip),
            simultaneous_wave: None,
            layout: background,
            copy: pipeline(true, "copy_scene"),
            wave: pipeline(false, "refract_scene"),
            composite: pipeline(true, "composite"),
            samples,
            clip,
        }
    }
    fn waves(&self) -> &Layer {
        self.simultaneous_wave.as_ref().unwrap_or(&self.backdrop)
    }
    pub fn wave_view(&self) -> &wgpu::TextureView {
        &self.waves().view
    }
    pub fn hud_view(&self) -> &wgpu::TextureView {
        &self.backdrop.view
    }
    pub fn composite(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(1, &self.backdrop.group, &[]);
        pass.draw(0..3, 0..1);
    }
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, [x, y, w, h]: [u32; 4], vertices: usize) {
        pass.set_pipeline(&self.copy);
        pass.set_bind_group(1, &self.waves().group, &[]);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&self.wave);
        pass.set_scissor_rect(x, y, w, h);
        pass.set_vertex_buffer(0, self.samples.slice(..));
        pass.draw(0..vertices as u32, 0..1);
    }
}
