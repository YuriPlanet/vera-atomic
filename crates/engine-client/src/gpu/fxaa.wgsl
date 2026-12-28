// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only


// Screen-space FXAA, restricted to a visible VXL centre and authorized taps.
// A one-pixel search radius keeps thin barrels and pixel-art attachments sharp.
@group(1) @binding(2) var material: texture_2d<f32>;
struct MaskedScene {
    @location(0) color: vec4<f32>,
    @location(1) tag: f32,
};
fn neighbor(p:vec2<i32>,fallback:vec3<f32>)->vec3<f32>{
    if(any(p<params.clip.xy)||any(p>=params.clip.zw)){return fallback;}
    if(textureLoad(material,p,0).r<0.25){return fallback;}
    return textureLoad(source,p,0).rgb;
}
fn luminance(rgb:vec3<f32>)->f32{
    return sqrt(max(0.,dot(rgb,vec3<f32>(0.299,0.587,0.114))));
}
struct LocalSamples{
    c:vec3<f32>,n:vec3<f32>,s:vec3<f32>,w:vec3<f32>,e:vec3<f32>,
    nw:vec3<f32>,ne:vec3<f32>,sw:vec3<f32>,se:vec3<f32>,
};
fn along(v:LocalSamples,d:vec2<f32>)->vec3<f32>{
    let right=d.x>=0.;
    let down=d.y>=0.;
    let h=select(v.w,v.e,right);
    let vert=select(v.n,v.s,down);
    let corner=select(select(v.nw,v.ne,right),select(v.sw,v.se,right),down);
    return mix(mix(v.c,h,abs(d.x)),mix(vert,corner,abs(d.x)),abs(d.y));
}
@fragment fn fxaa(@builtin(position) p:vec4<f32>)->@location(0) vec4<f32>{
    let at=vec2<i32>(p.xy);
    let center=textureLoad(source,at,0);
    if(textureLoad(material,at,0).r<0.75){return center;}
    let c=center.rgb;
    let nx=vec2<i32>(1,0);
    let ny=vec2<i32>(0,1);
    let v=LocalSamples(c,
        neighbor(at-ny,c),neighbor(at+ny,c),neighbor(at-nx,c),neighbor(at+nx,c),
        neighbor(at-ny-nx,c),neighbor(at-ny+nx,c),neighbor(at+ny-nx,c),neighbor(at+ny+nx,c));
    let m=luminance(c);
    let cross=vec4<f32>(luminance(v.n),luminance(v.s),luminance(v.w),luminance(v.e));
    let axial_min=min(min(cross.x,cross.y),min(cross.z,cross.w));
    let axial_max=max(max(cross.x,cross.y),max(cross.z,cross.w));
    let lo=min(m,axial_min);
    let hi=max(m,axial_max);
    let contrast=hi-lo;
    if(contrast<max(0.04,hi*0.125)){return center;}
    let nw=luminance(v.nw);
    let sw=luminance(v.sw);
    let ne=luminance(v.ne);
    let se=luminance(v.se);
    let gradient=vec2<f32>((sw+se)-(nw+ne),(nw+sw)-(ne+se));
    let floor_dir=max(0.0078125,(nw+sw+ne+se)*0.03125);
    let direction=clamp(gradient/(min(abs(gradient.x),abs(gradient.y))+floor_dir),vec2<f32>(-1.),vec2<f32>(1.));
    let small=direction/3.;
    let inner=(along(v,small)+along(v,-small))*0.5;
    let wide=inner*0.5+(along(v,direction)+along(v,-direction))*0.25;
    let candidate=luminance(wide);
    let edge=select(wide,inner,candidate<lo||candidate>hi);
    let mean=(v.n+v.s+v.w+v.e)*0.25;
    let high_freq=smoothstep(0.18,0.9,abs(dot(cross,vec4<f32>(0.25))-m)/contrast);
    return vec4<f32>(mix(edge,mean,0.36*high_freq),center.a);
}
