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
    scan_pitch: f32,    // physical px per CRT scanline
    mesh_pitch: f32,    // physical px per VFD anode diamond mesh cell
    _pad0: f32,
    _pad1: f32,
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
    let o = u.inv_src_size * 2.5;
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
            rgb = max(scene, trail * 0.68);
        }

        // Organic Gaussian-like scanlines with brightness-dependent beam bloom
        let scan_pitch = max(u.scan_pitch, 3.0);
        let scan_wave = 0.5 + 0.5 * cos(fract(in.pos.y / scan_pitch) * 6.2831853);
        let luma = clamp(dot(rgb, vec3<f32>(0.299, 0.587, 0.114)), 0.0, 1.0);
        let beam_shape = pow(max(scan_wave, 0.0001), mix(1.35, 0.55, luma));
        let scan_floor = mix(0.46, 0.72, luma);
        let scan_mult = mix(scan_floor, 1.06, beam_shape);

        // Subtle 3-phase RGB aperture-grille phosphor micro-tint (no harsh dark vertical stripes)
        let grille_pitch = scan_pitch * 0.85;
        let g_phase = fract(in.pos.x / grille_pitch) * 6.2831853;
        let triad = vec3<f32>(
            0.94 + 0.08 * cos(g_phase),
            0.94 + 0.08 * cos(g_phase - 2.0943951),
            0.94 + 0.08 * cos(g_phase - 4.1887902),
        );

        // Glass halation bloom sits softly over the scanline/phosphor mask without blowing out highlights
        let crt_base = rgb * (scan_mult * triad);
        rgb = crt_base + bloom * 0.40 * (vec3<f32>(1.0) - crt_base * 0.55);

        // Gentle CRT tube corner vignette (unlit regions remain pure 0.0)
        let d = length((in.uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.45, 1.45));
        let vig = 1.0 - 0.36 * smoothstep(0.42, 1.05, d);
        rgb = rgb * vig;
    } else if u.mode == 3u {
        // VFD: crisp 45-degree diamond anode control mesh + highlight-safe luminous phosphor bloom
        let mesh_pitch = max(u.mesh_pitch, 5.0);
        let u_m = (in.pos.x + in.pos.y) / mesh_pitch;
        let v_m = (in.pos.x - in.pos.y) / mesh_pitch;
        let wx = pow(0.5 + 0.5 * cos(u_m * 6.2831853), 2.5);
        let wy = pow(0.5 + 0.5 * cos(v_m * 6.2831853), 2.5);
        let wire = max(wx, wy);
        let mesh_mult = mix(1.0, 0.54, wire);

        // Energy-conserving screen-like VFD phosphor bloom: rich halo in dark gaps, never clips highlights
        let vfd_base = scene * mesh_mult;
        let vfd_bloom = bloom * vec3<f32>(0.36, 0.48, 0.46);
        rgb = vfd_base + vfd_bloom * (vec3<f32>(1.0) - vfd_base * 0.75);
    }

    rgb = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if u.target_is_srgb != 0u {
        rgb = srgb_to_linear(rgb);
    }
    return vec4<f32>(rgb, 1.0);
}
