// Single-pass lightweight display emulation shaders:
//   - fs_downsample: 4-tap bilinear downsample into 1/8-res optical bloom texture
//   - fs_trail_update: fixed-30Hz ProMotion-safe phosphor persistence update (snaps <0.008 to exact 0.0)
//   - fs_composite: OLED Pure / CRT / CRT + Phosphor / VFD

struct PostUniforms {
    viewport: vec2<f32>,
    inv_src_size: vec2<f32>,
    mode: u32,          // 0=OLED Pure, 1=CRT, 2=CRT+Phosphor, 3=VFD
    target_is_srgb: u32,
    trail_decay: f32,   // e.g. 0.72 per 30Hz step
    stamp_scene: f32,   // 1.0 on decay tick, 0.0 otherwise
};

@group(0) @binding(0)
var<uniform> u: PostUniforms;
@group(0) @binding(1)
var samp: sampler;
@group(0) @binding(2)
var scene_tex: texture_2d<f32>;
@group(0) @binding(3)
var bloom_tex: texture_2d<f32>;
@group(0) @binding(4)
var trail_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pts[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

@fragment
fn fs_downsample(in: VsOut) -> @location(0) vec4<f32> {
    let o = u.inv_src_size * 1.5;
    let c0 = textureSample(scene_tex, samp, in.uv + vec2<f32>(-o.x, -o.y)).rgb;
    let c1 = textureSample(scene_tex, samp, in.uv + vec2<f32>(o.x, -o.y)).rgb;
    let c2 = textureSample(scene_tex, samp, in.uv + vec2<f32>(-o.x, o.y)).rgb;
    let c3 = textureSample(scene_tex, samp, in.uv + vec2<f32>(o.x, o.y)).rgb;
    return vec4<f32>((c0 + c1 + c2 + c3) * 0.25, 1.0);
}

@fragment
fn fs_trail_update(in: VsOut) -> @location(0) vec4<f32> {
    var prev = textureSample(trail_tex, samp, in.uv).rgb * u.trail_decay;
    // Snap negligible values cleanly to 0.0 so OLED black never retains gray ghosting
    prev = select(vec3<f32>(0.0), prev, prev > vec3<f32>(0.008));
    let cur = textureSample(scene_tex, samp, in.uv).rgb * u.stamp_scene;
    let merged = max(prev, cur);
    return vec4<f32>(merged, 1.0);
}

@fragment
fn fs_composite(in: VsOut) -> @location(0) vec4<f32> {
    let scene = textureSample(scene_tex, samp, in.uv).rgb;
    let bloom = textureSample(bloom_tex, samp, in.uv).rgb;
    var rgb = scene;

    if u.mode == 1u || u.mode == 2u {
        // CRT (1) or CRT + Phosphor (2)
        if u.mode == 2u {
            let trail = textureSample(trail_tex, samp, in.uv).rgb;
            rgb = max(scene, trail * 0.56);
        }
        rgb = rgb + bloom * 0.48;

        // Crisp 3px horizontal scanline mask
        let row = floor(in.pos.y) % 3.0;
        if row >= 2.0 {
            rgb = rgb * 0.50;
        }

        // Subtle CRT tube corner vignette (unlit regions remain pure 0.0)
        let d = length((in.uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.45, 1.45));
        let vig = 1.0 - 0.52 * smoothstep(0.32, 0.96, d);
        rgb = rgb * vig;
    } else if u.mode == 3u {
        // VFD: luminous phosphor glow + 4x4 fine anode wire mesh + warm tungsten cathode wires
        rgb = scene + bloom * 0.68;

        let gx = floor(in.pos.x) % 4.0;
        let gy = floor(in.pos.y) % 4.0;
        if gx < 1.0 || gy < 1.0 {
            rgb = rgb * 0.62;
        }

        // Whisper-faint warm tungsten cathode filament wires spanning the tube
        let h_px = max(u.viewport.y, 1.0);
        let y_px = in.pos.y;
        let w0 = abs(y_px - round(h_px * 0.22));
        let w1 = abs(y_px - round(h_px * 0.41));
        let w2 = abs(y_px - round(h_px * 0.60));
        let w3 = abs(y_px - round(h_px * 0.79));
        let min_w = min(min(w0, w1), min(w2, w3));
        if min_w < 0.65 {
            rgb = rgb + vec3<f32>(0.11, 0.075, 0.045) * 0.55;
        }
    }

    rgb = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if u.target_is_srgb != 0u {
        rgb = srgb_to_linear(rgb);
    }
    return vec4<f32>(rgb, 1.0);
}
