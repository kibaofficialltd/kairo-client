//! Lightweight WGSL voxel shader tuned for mobile tile-based GPUs (Mali / Adreno).

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

@group(0) @binding(1)
var atlas_tex: texture_2d<f32>;

@group(0) @binding(2)
var atlas_sampler: sampler;

struct Uniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>, // x = start, y = end, z = enabled
};

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) shade: f32,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) shade: f32,
    @location(2) dist: f32,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip_pos = uniforms.view_proj * vec4<f32>(in.pos, 1.0);
    out.uv = in.uv;
    out.shade = in.shade;
    out.dist = distance(in.pos, uniforms.camera_pos.xyz);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let texel = textureSample(atlas_tex, atlas_sampler, in.uv);
    if texel.a < 0.15 {
        discard;
    }
    var rgb = texel.rgb * in.shade;
    if uniforms.fog_params.z > 0.5 {
        let fog_t = clamp((in.dist - uniforms.fog_params.x) / max(uniforms.fog_params.y - uniforms.fog_params.x, 1.0), 0.0, 1.0);
        rgb = mix(rgb, uniforms.fog_color.rgb, fog_t);
    }
    return vec4<f32>(rgb, texel.a);
}
