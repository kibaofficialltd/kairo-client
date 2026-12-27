//! Single-draw-call 2D HUD / UI shader (solid quads, bitmap text, and textured hotbar icons).

@group(0) @binding(0)
var atlas_tex: texture_2d<f32>;

@group(0) @binding(1)
var atlas_sampler: sampler;

struct VsIn {
    @location(0) ndc: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) mode: f32, // 0.0 = solid color, 1.0 = sample atlas
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) mode: f32,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip_pos = vec4<f32>(in.ndc, 0.0, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    out.mode = in.mode;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if in.mode > 0.5 {
        let t = textureSample(atlas_tex, atlas_sampler, in.uv);
        return vec4<f32>(t.rgb * in.color.rgb, t.a * in.color.a);
    }
    return in.color;
}
