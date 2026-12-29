// Single instanced analytical SDF + glyph-atlas shader for all 25 Taktlicht visualizers.
// Supports: Rounded Rect / Squircle (0), Capsule / Line (1), Ring / Arc (2), Circle (3), Glyph (4).

struct SceneUniforms {
    viewport: vec2<f32>,
    target_is_srgb: f32,
    _pad: f32,
};

@group(0) @binding(0)
var<uniform> u: SceneUniforms;

@group(0) @binding(1)
var glyph_sampler: sampler;

@group(0) @binding(2)
var glyph_atlas: texture_2d<f32>;

struct InstanceInput {
    @location(0) p0: vec2<f32>,
    @location(1) p1: vec2<f32>,
    @location(2) params: vec4<f32>,
    @location(3) color0: vec4<f32>,
    @location(4) color1: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) frag_px: vec2<f32>,
    @location(1) p0: vec2<f32>,
    @location(2) p1: vec2<f32>,
    @location(3) params: vec4<f32>,
    @location(4) color0: vec4<f32>,
    @location(5) color1: vec4<f32>,
    @location(6) glyph_uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceInput) -> VsOut {
    // 2-triangle quad corners in [0, 1]^2
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let uv = corners[vid];
    let kind = inst.params.x;
    let pad = 2.5;

    var min_pt = vec2<f32>(0.0, 0.0);
    var max_pt = vec2<f32>(0.0, 0.0);
    var glyph_uv = vec2<f32>(0.0, 0.0);

    if kind < 0.5 {
        // Rounded rect: p0 = center, p1 = half extents
        let ext = inst.p1 + vec2<f32>(pad, pad);
        min_pt = inst.p0 - ext;
        max_pt = inst.p0 + ext;
    } else if kind < 1.5 {
        // Capsule: p0 = start, p1 = end, params.y = half thickness
        let r = inst.params.y + pad;
        min_pt = min(inst.p0, inst.p1) - vec2<f32>(r, r);
        max_pt = max(inst.p0, inst.p1) + vec2<f32>(r, r);
    } else if kind < 2.5 {
        // Ring / Arc: p0 = center, p1 = (radius, half thickness)
        let ext = inst.p1.x + inst.p1.y + pad;
        min_pt = inst.p0 - vec2<f32>(ext, ext);
        max_pt = inst.p0 + vec2<f32>(ext, ext);
    } else if kind < 3.5 {
        // Circle: p0 = center, p1.x = radius
        let ext = inst.p1.x + pad;
        min_pt = inst.p0 - vec2<f32>(ext, ext);
        max_pt = inst.p0 + vec2<f32>(ext, ext);
    } else {
        // Glyph quad: p0 = center, p1 = half extents, color1 = [u0, v0, u1, v1]
        min_pt = inst.p0 - inst.p1;
        max_pt = inst.p0 + inst.p1;
        glyph_uv = mix(inst.color1.xy, inst.color1.zw, uv);
    }

    let pos_px = mix(min_pt, max_pt, uv);
    let ndc = vec2<f32>(
        (pos_px.x / u.viewport.x) * 2.0 - 1.0,
        1.0 - (pos_px.y / u.viewport.y) * 2.0,
    );

    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.frag_px = pos_px;
    out.p0 = inst.p0;
    out.p1 = inst.p1;
    out.params = inst.params;
    out.color0 = inst.color0;
    out.color1 = inst.color1;
    out.glyph_uv = glyph_uv;
    return out;
}

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

fn wrap_angle_positive(a: f32) -> f32 {
    return a - TAU * floor(a / TAU);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let kind = in.params.x;
    let grad_mode = in.params.w;
    // Sample outside non-uniform branches to satisfy WGSL uniformity rules.
    let glyph_cov = textureSample(glyph_atlas, glyph_sampler, in.glyph_uv).r;

    var col = in.color0;
    var d: f32 = 100.0;

    if kind < 3.5 {
        if kind < 0.5 {
            // Rounded rect / squircle
            let r = in.params.y;
            let local = in.frag_px - in.p0;
            let q = abs(local) - (in.p1 - vec2<f32>(r, r));
            d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
            if grad_mode > 0.5 && grad_mode < 1.5 {
                let t = clamp(0.5 - local.y / max(2.0 * in.p1.y, 1e-4), 0.0, 1.0);
                col = mix(in.color0, in.color1, t);
            }
        } else if kind < 1.5 {
            // Capsule / rounded line
            let pa = in.frag_px - in.p0;
            let ba = in.p1 - in.p0;
            let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
            d = length(pa - ba * h) - in.params.y;
            if grad_mode > 0.5 && grad_mode < 1.5 {
                col = mix(in.color0, in.color1, h);
            } else if grad_mode > 1.5 {
                // Smooth aurora curtain fade along strand
                let fade = sin(h * PI);
                col = vec4<f32>(in.color0.rgb, in.color0.a * fade * fade);
            }
        } else if kind < 2.5 {
            // Ring or rounded-cap arc
            let rel = in.frag_px - in.p0;
            let radius = in.p1.x;
            let half_t = in.p1.y;
            let a0 = in.params.y;
            let a1 = in.params.z;
            if a1 <= a0 {
                d = abs(length(rel) - radius) - half_t;
            } else {
                let span = min(a1 - a0, TAU);
                let ang = atan2(rel.y, rel.x);
                let delta = wrap_angle_positive(ang - a0);
                if delta <= span {
                    d = abs(length(rel) - radius) - half_t;
                } else {
                    let p_start = vec2<f32>(cos(a0), sin(a0)) * radius;
                    let p_end = vec2<f32>(cos(a1), sin(a1)) * radius;
                    d = min(length(rel - p_start), length(rel - p_end)) - half_t;
                }
            }
        } else {
            // Circle
            d = length(in.frag_px - in.p0) - in.p1.x;
        }
    }

    // Compute derivative outside non-uniform branches to satisfy strict WebGPU WGSL uniformity rules.
    let aa = max(fwidth(d), 0.75);
    let shape_cov = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d);
    let cov = select(shape_cov, glyph_cov, kind >= 3.5);

    let alpha = col.a * cov;
    if alpha <= 0.001 {
        discard;
    }

    var rgb = col.rgb;
    if u.target_is_srgb > 0.5 {
        rgb = srgb_to_linear(rgb);
    }
    return vec4<f32>(rgb, alpha);
}
