//! Headless GPU demo renderer for Taktlicht.
//!
//! Renders deterministic, frame-exact RGBA frames directly from `taktlicht-dsp` +
//! `taktlicht-render` (`GpuRenderer`) and writes raw RGBA8 frames to `stdout` (or a file),
//! suitable for piping directly into `ffmpeg` to produce the 5x5 matrix GIF and 1080p60
//! YouTube showcase video.
//!
//! Usage:
//!   cargo run --release -p taktlicht-render --example render_demo -- matrix <pcm_f32le> [start_secs] [duration_secs] [fps]
//!   cargo run --release -p taktlicht-render --example render_demo -- video <pcm_f32le>

use std::env;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::sync::mpsc;

use taktlicht_dsp::Analyzer;
use taktlicht_render::now_playing::{self, ARTWORK_LUMA_LEN, NowPlayingInfo};
use taktlicht_render::{
    ClockTime, DisplayMode, DrawList, GpuRenderer, PaletteId, RenderContext, VisualizerId,
    render_visualizer,
};

const SAMPLE_RATE: usize = 48_000;
const CHANNELS: usize = 2;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!(
            "Usage:\n  {} matrix <pcm_f32le> [start_secs] [duration_secs] [fps]\n  {} video <pcm_f32le>",
            args[0], args[0]
        );
        std::process::exit(1);
    }

    let mode = args[1].as_str();
    let pcm_path = &args[2];
    let pcm = load_pcm_f32le(pcm_path);
    eprintln!(
        "Loaded {:.2}s of stereo 48kHz PCM from {}",
        pcm.len() as f64 / (SAMPLE_RATE * CHANNELS) as f64,
        pcm_path
    );

    let (device, queue) = init_headless_gpu();

    match mode {
        "matrix" => {
            let start_secs: f64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(18.0);
            let duration_secs: f64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(5.0);
            let fps: u32 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(20);
            render_matrix_stream(&device, &queue, &pcm, start_secs, duration_secs, fps);
        }
        "video" => {
            render_youtube_video(&device, &queue, &pcm);
        }
        other => {
            eprintln!("Unknown mode '{other}' (expected 'matrix' or 'video')");
            std::process::exit(1);
        }
    }
}

fn load_pcm_f32le(path: &str) -> Vec<f32> {
    let mut file = File::open(path).expect("failed to open PCM f32le file");
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .expect("failed to read PCM file");
    let count = bytes.len() / 4;
    let mut samples = Vec::with_capacity(count);
    for &chunk in bytes.as_chunks::<4>().0 {
        samples.push(f32::from_le_bytes(chunk));
    }
    samples
}

fn init_headless_gpu() -> (wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .expect("failed to find a GPU adapter");

    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("taktlicht.demo.device"),
        required_features: wgpu::Features::empty(),
        required_limits:
            wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
        memory_hints: wgpu::MemoryHints::Performance,
        ..Default::default()
    }))
    .expect("failed to create GPU device")
}

struct ReadbackTarget {
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    staging: wgpu::Buffer,
}

impl ReadbackTarget {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let unpadded = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded.div_ceil(align) * align;

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("taktlicht.demo.target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("taktlicht.demo.staging"),
            size: u64::from(padded_bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        Self {
            width,
            height,
            padded_bytes_per_row,
            texture,
            view,
            staging,
        }
    }

    fn readback(&self, device: &wgpu::Device, queue: &wgpu::Queue, dst: &mut [u8]) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("taktlicht.demo.copy"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(std::iter::once(encoder.finish()));

        let slice = self.staging.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv()
            .expect("readback channel closed")
            .expect("buffer map failed");

        {
            let data = slice
                .get_mapped_range()
                .expect("failed to get mapped buffer range");
            let row_bytes = (self.width * 4) as usize;
            let stride = self.padded_bytes_per_row as usize;
            for y in 0..self.height as usize {
                let src_row = &data[y * stride..y * stride + row_bytes];
                let dst_row = &mut dst[y * row_bytes..(y + 1) * row_bytes];
                dst_row.copy_from_slice(src_row);
            }
        }
        self.staging.unmap();
    }
}

/// Curated palette assignment for the 25 visualizers in the 5x5 matrix so every row
/// showcases Taktlicht's semantic OLED palettes with visual balance and contrast.
const MATRIX_PALETTES: [PaletteId; 25] = [
    // Row 1: Core Spectrum (#00, #01, #02, #04, #07)
    PaletteId::StudioGreen,
    PaletteId::WarmAmber,
    PaletteId::NordicIce,
    PaletteId::P31Phosphor,
    PaletteId::SunsetHeat,
    // Row 2: Spectrum + Scrolling (#08, #11, #22, #31b, #32)
    PaletteId::Synthwave,
    PaletteId::VfdCyanMint,
    PaletteId::Synthwave,
    PaletteId::WarmAmber,
    PaletteId::CrimsonNight,
    // Row 3: Scrolling + Beat & Motion (#33, #36, #37, #39, #42)
    PaletteId::VfdCyanMint,
    PaletteId::CrimsonNight,
    PaletteId::Synthwave,
    PaletteId::SunsetHeat,
    PaletteId::NordicIce,
    // Row 4: Clocks I (#30, #38, #44, #45, #46)
    PaletteId::NordicIce,
    PaletteId::SunsetHeat,
    PaletteId::StudioGreen,
    PaletteId::WarmAmber,
    PaletteId::StudioGreen,
    // Row 5: Clocks II (#47, #49, #50, #51, #52)
    PaletteId::Monochrome,
    PaletteId::VfdCyanMint,
    PaletteId::P31Phosphor,
    PaletteId::CrimsonNight,
    PaletteId::Synthwave,
];

fn feed_audio_step(
    analyzer: &mut Analyzer,
    pcm: &[f32],
    sample_cursor: &mut usize,
    dt: f32,
    epoch_secs: f64,
) -> taktlicht_dsp::AnalysisFrame {
    let frames = (dt as f64 * SAMPLE_RATE as f64).round() as usize;
    let needed = frames * CHANNELS;
    let start = *sample_cursor;
    let end = (start + needed).min(pcm.len());
    if start < end {
        analyzer.push_interleaved(&pcm[start..end], CHANNELS, SAMPLE_RATE as u32);
    }
    *sample_cursor = end;
    analyzer.step_live(dt, epoch_secs)
}

fn blit_matrix_tile(
    canvas: &mut [u8],
    canvas_w: usize,
    tile: &[u8],
    tile_w: usize,
    tile_h: usize,
    ox: usize,
    oy: usize,
) {
    let row_bytes = tile_w * 4;
    for y in 0..tile_h {
        let src = &tile[y * row_bytes..(y + 1) * row_bytes];
        let dst_off = ((oy + y) * canvas_w + ox) * 4;
        canvas[dst_off..dst_off + row_bytes].copy_from_slice(src);
    }
}

fn draw_matrix_grid_lines(
    canvas: &mut [u8],
    canvas_w: usize,
    canvas_h: usize,
    tile_w: usize,
    tile_h: usize,
    pad: usize,
) {
    // Razor-thin subtle #191919 1px frame around each cell so tiles separate cleanly on pure #000000
    let c: [u8; 4] = [0x19, 0x19, 0x19, 0xff];
    for row in 0..5 {
        for col in 0..5 {
            let x0 = pad + col * (tile_w + pad);
            let y0 = pad + row * (tile_h + pad);
            let x1 = x0 + tile_w;
            let y1 = y0 + tile_h;
            if y0 > 0 {
                for x in x0.saturating_sub(1)..=(x1).min(canvas_w - 1) {
                    let off = ((y0 - 1) * canvas_w + x) * 4;
                    canvas[off..off + 4].copy_from_slice(&c);
                }
            }
            if y1 < canvas_h {
                for x in x0.saturating_sub(1)..=(x1).min(canvas_w - 1) {
                    let off = (y1 * canvas_w + x) * 4;
                    canvas[off..off + 4].copy_from_slice(&c);
                }
            }
            if x0 > 0 {
                for y in y0.saturating_sub(1)..=(y1).min(canvas_h - 1) {
                    let off = (y * canvas_w + (x0 - 1)) * 4;
                    canvas[off..off + 4].copy_from_slice(&c);
                }
            }
            if x1 < canvas_w {
                for y in y0.saturating_sub(1)..=(y1).min(canvas_h - 1) {
                    let off = (y * canvas_w + x1) * 4;
                    canvas[off..off + 4].copy_from_slice(&c);
                }
            }
        }
    }
}

fn render_matrix_stream(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pcm: &[f32],
    start_secs: f64,
    duration_secs: f64,
    fps: u32,
) {
    let tile_w: u32 = 196;
    let tile_h: u32 = 110;
    let pad: u32 = 4;
    let canvas_w = tile_w * 5 + pad * 6; // 1004
    let canvas_h = tile_h * 5 + pad * 6; // 574
    eprintln!(
        "Rendering 5x5 matrix: {}x{} @ {}fps for {:.1}s (start={:.1}s)",
        canvas_w, canvas_h, fps, duration_secs, start_secs
    );

    let target = ReadbackTarget::new(device, tile_w, tile_h);
    let mut renderer = GpuRenderer::new(device, wgpu::TextureFormat::Rgba8Unorm, tile_w, tile_h);
    let mut draw_list = DrawList::with_capacity(2048);

    // Warm up 3.0s at 60Hz before start_secs so scrolling lanes, peaks & trails are alive on frame 0
    let warmup_secs = 3.0_f64;
    let warmup_start = (start_secs - warmup_secs).max(0.0);
    let mut sample_cursor = (warmup_start * SAMPLE_RATE as f64) as usize * CHANNELS;
    let base_epoch = 1_766_960_000.0_f64; // Deterministic wall-clock epoch
    let mut analyzer = Analyzer::new(SAMPLE_RATE as u32, base_epoch);

    let warmup_steps = ((start_secs - warmup_start) * 60.0).round() as usize;
    let mut sim_time = 0.0_f64;
    for _ in 0..warmup_steps {
        let _ = feed_audio_step(
            &mut analyzer,
            pcm,
            &mut sample_cursor,
            1.0 / 60.0,
            base_epoch + sim_time,
        );
        sim_time += 1.0 / 60.0;
    }

    let total_frames = (duration_secs * f64::from(fps)).round() as usize;
    let substeps = (60 / fps.min(60)).max(1);
    let sub_dt = 1.0 / f64::from(fps * substeps);

    let mut tile_buf = vec![0u8; (tile_w * tile_h * 4) as usize];
    let mut canvas = vec![0u8; (canvas_w * canvas_h * 4) as usize];
    let stdout = io::stdout();
    let mut out = BufWriter::with_capacity(canvas.len(), stdout.lock());

    let clock = ClockTime {
        hour: 21,
        minute: 42,
    };

    for frame_idx in 0..total_frames {
        let mut analysis = taktlicht_dsp::AnalysisFrame::silent();
        for _ in 0..substeps {
            analysis = feed_audio_step(
                &mut analyzer,
                pcm,
                &mut sample_cursor,
                sub_dt as f32,
                base_epoch + sim_time,
            );
            sim_time += sub_dt;
        }

        // Fill pure OLED black background (alpha = 255)
        for px in canvas.as_chunks_mut::<4>().0 {
            *px = [0, 0, 0, 255];
        }

        for (i, &vis) in VisualizerId::ALL.iter().enumerate() {
            let row = i / 5;
            let col = i % 5;
            let ctx = RenderContext {
                width: tile_w as f32 * 2.0,
                height: tile_h as f32 * 2.0,
                clock,
                palette: MATRIX_PALETTES[i].palette(),
                vu_bands: 20,
            };
            render_visualizer(vis, &mut draw_list, &analysis, &ctx);
            renderer.render(
                device,
                queue,
                &target.view,
                tile_w,
                tile_h,
                ctx.width,
                ctx.height,
                DisplayMode::OledPure,
                (1.0 / f64::from(fps)) as f32,
                &draw_list,
            );
            target.readback(device, queue, &mut tile_buf);
            let ox = (pad as usize) + col * (tile_w as usize + pad as usize);
            let oy = (pad as usize) + row * (tile_h as usize + pad as usize);
            blit_matrix_tile(
                &mut canvas,
                canvas_w as usize,
                &tile_buf,
                tile_w as usize,
                tile_h as usize,
                ox,
                oy,
            );
        }

        draw_matrix_grid_lines(
            &mut canvas,
            canvas_w as usize,
            canvas_h as usize,
            tile_w as usize,
            tile_h as usize,
            pad as usize,
        );

        out.write_all(&canvas).expect("failed to write frame");
        if (frame_idx + 1) % 20 == 0 || frame_idx + 1 == total_frames {
            eprintln!("  matrix frame {}/{}", frame_idx + 1, total_frames);
        }
    }
    out.flush().expect("failed to flush stdout");
}

struct Scene {
    vis: VisualizerId,
    palette: PaletteId,
    display: DisplayMode,
    show_now_playing: bool,
    duration_secs: f32,
}

/// Procedural 16x16 synthwave sunset-over-horizon cover art for the Now Playing Squircle Matrix.
fn make_synthwave_cover_art() -> [u8; ARTWORK_LUMA_LEN] {
    let mut grid = [0u8; ARTWORK_LUMA_LEN];
    for y in 0..16 {
        for x in 0..16 {
            let fx = (x as f32 - 7.5) / 7.5;
            let fy = (y as f32 - 6.0) / 7.5;
            let r = (fx * fx + fy * fy).sqrt();
            let luma = if y < 10 {
                // Glowing retro sun with horizontal scanline cutouts
                if r < 0.72 {
                    if y == 6 || y == 8 {
                        48.0
                    } else {
                        (255.0 - r * 70.0).clamp(140.0, 255.0)
                    }
                } else {
                    (40.0 * (1.0 - (r - 0.72).min(1.0))).max(8.0)
                }
            } else if y == 10 {
                // Bright horizon laser line
                220.0
            } else {
                // Perspective grid reflection below horizon
                let row_fade = (1.0 - (y as f32 - 10.0) / 6.0).clamp(0.2, 1.0);
                let grid_line = ((x + y) % 3 == 0) || (y % 2 == 0);
                if grid_line {
                    155.0 * row_fade
                } else {
                    32.0 * row_fade
                }
            };
            grid[y * 16 + x] = luma.round().clamp(0.0, 255.0) as u8;
        }
    }
    grid
}

fn render_youtube_video(device: &wgpu::Device, queue: &wgpu::Queue, pcm: &[f32]) {
    let width: u32 = 1920;
    let height: u32 = 1080;
    let fps: u32 = 60;
    let dt: f32 = 1.0 / fps as f32;

    // 25 solo scenes showcasing ALL 25 visualizers, ALL 9 palettes, ALL 4 display looks
    let scenes: [Scene; 25] = [
        Scene {
            vis: VisualizerId::V00VerticalSquircleVu,
            palette: PaletteId::StudioGreen,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.5,
        },
        Scene {
            vis: VisualizerId::V30AmbientClockHalo,
            palette: PaletteId::NordicIce,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.5,
        },
        Scene {
            vis: VisualizerId::V08ThickConcentricRings,
            palette: PaletteId::Synthwave,
            display: DisplayMode::CrtPhosphor,
            show_now_playing: true,
            duration_secs: 3.5,
        },
        Scene {
            vis: VisualizerId::V33Parallax3BandLines,
            palette: PaletteId::VfdCyanMint,
            display: DisplayMode::Vfd,
            show_now_playing: true,
            duration_secs: 3.5,
        },
        Scene {
            vis: VisualizerId::V46SquircleMatrixClock,
            palette: PaletteId::StudioGreen,
            display: DisplayMode::Crt,
            show_now_playing: true,
            duration_secs: 3.5,
        },
        Scene {
            vis: VisualizerId::V22AuroraCurtains,
            palette: PaletteId::Synthwave,
            display: DisplayMode::OledPure,
            show_now_playing: false,
            duration_secs: 3.5,
        },
        Scene {
            vis: VisualizerId::V39SpectralBeatWoofers,
            palette: PaletteId::WarmAmber,
            display: DisplayMode::CrtPhosphor,
            show_now_playing: true,
            duration_secs: 3.5,
        },
        Scene {
            vis: VisualizerId::V47AnalogBraunBeatClock,
            palette: PaletteId::Monochrome,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.5,
        },
        Scene {
            vis: VisualizerId::V04SquircleMatrixScope,
            palette: PaletteId::P31Phosphor,
            display: DisplayMode::CrtPhosphor,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V36BeatShockwaveGrid,
            palette: PaletteId::CrimsonNight,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V38PerimeterFrameClock,
            palette: PaletteId::SunsetHeat,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V02StereoMirrorSpectrum,
            palette: PaletteId::NordicIce,
            display: DisplayMode::Crt,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V31bScrollingThickVu,
            palette: PaletteId::WarmAmber,
            display: DisplayMode::Vfd,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V42BassCorePolarCrown,
            palette: PaletteId::Synthwave,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V44BeatClockHiresVu,
            palette: PaletteId::StudioGreen,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V07HairlineNeedleForest,
            palette: PaletteId::SunsetHeat,
            display: DisplayMode::CrtPhosphor,
            show_now_playing: false,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V11StereoMultibandPillars,
            palette: PaletteId::VfdCyanMint,
            display: DisplayMode::Vfd,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V45SquircleVuFloatingClock,
            palette: PaletteId::StudioGreen,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V32StereoScrollingLines,
            palette: PaletteId::CrimsonNight,
            display: DisplayMode::Crt,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V37BeatHorizonPulse,
            palette: PaletteId::Synthwave,
            display: DisplayMode::CrtPhosphor,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V49HorizonMirrorClock,
            palette: PaletteId::NordicIce,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V01FloatingPeakDots,
            palette: PaletteId::WarmAmber,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V50StereoPillarsClock,
            palette: PaletteId::P31Phosphor,
            display: DisplayMode::Vfd,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V51CornerClockParallax,
            palette: PaletteId::CrimsonNight,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.2,
        },
        Scene {
            vis: VisualizerId::V52AuroraCurtainClock,
            palette: PaletteId::SunsetHeat,
            display: DisplayMode::OledPure,
            show_now_playing: true,
            duration_secs: 3.2,
        },
    ];

    let solo_secs: f32 = scenes.iter().map(|s| s.duration_secs).sum();
    let finale_secs: f32 = 9.6;
    let total_secs = solo_secs + finale_secs;
    let total_frames = (total_secs * fps as f32).round() as usize;
    let solo_frames = (solo_secs * fps as f32).round() as usize;

    eprintln!(
        "Rendering 1080p60 YouTube demo: {}x{} @ 60fps, {:.1}s ({} frames: {:.1}s solo + {:.1}s 5x5 finale)",
        width, height, total_secs, total_frames, solo_secs, finale_secs
    );

    let target = ReadbackTarget::new(device, width, height);
    let mut renderer = GpuRenderer::new(device, wgpu::TextureFormat::Rgba8Unorm, width, height);

    // 5x5 matrix finale renderer: 5*380 + 6*3 = 1918 (pad 3, tile 380x212 -> 1918x1078, centered in 1920x1080)
    let tile_w: u32 = 380;
    let tile_h: u32 = 212;
    let pad: u32 = 3;
    let tile_target = ReadbackTarget::new(device, tile_w, tile_h);
    let mut tile_renderer =
        GpuRenderer::new(device, wgpu::TextureFormat::Rgba8Unorm, tile_w, tile_h);

    let mut draw_list = DrawList::with_capacity(4096);
    let base_epoch = 1_766_960_000.0_f64;
    let mut analyzer = Analyzer::new(SAMPLE_RATE as u32, base_epoch);
    let mut sample_cursor = 0usize;

    let artwork = make_synthwave_cover_art();
    let track_duration = pcm.len() as f32 / (SAMPLE_RATE * CHANNELS) as f32;

    let mut frame_buf = vec![0u8; (width * height * 4) as usize];
    let mut tile_buf = vec![0u8; (tile_w * tile_h * 4) as usize];
    let stdout = io::stdout();
    let mut out = BufWriter::with_capacity(frame_buf.len(), stdout.lock());

    let mut current_scene_idx = 0usize;
    let mut scene_elapsed = 0.0_f32;
    let mut last_vis = scenes[0].vis;

    for frame_idx in 0..total_frames {
        let elapsed = frame_idx as f32 * dt;
        let analysis = feed_audio_step(
            &mut analyzer,
            pcm,
            &mut sample_cursor,
            dt,
            base_epoch + f64::from(elapsed),
        );

        let clock_min = 42 + (elapsed / 60.0) as u8;
        let clock = ClockTime {
            hour: 21,
            minute: clock_min % 60,
        };

        if frame_idx < solo_frames {
            while current_scene_idx + 1 < scenes.len()
                && scene_elapsed >= scenes[current_scene_idx].duration_secs
            {
                scene_elapsed -= scenes[current_scene_idx].duration_secs;
                current_scene_idx += 1;
            }
            let scene = &scenes[current_scene_idx];
            if scene.vis != last_vis {
                renderer.reset_trails();
                last_vis = scene.vis;
            }

            let logical_w = 1280.0_f32;
            let logical_h = 720.0_f32;
            let strip_h = if scene.show_now_playing {
                now_playing::strip_height(logical_h)
            } else {
                0.0
            };
            let vis_h = (logical_h - strip_h).max(1.0);
            let palette = scene.palette.palette();

            let ctx = RenderContext {
                width: logical_w,
                height: vis_h,
                clock,
                palette,
                vu_bands: 24,
            };
            render_visualizer(scene.vis, &mut draw_list, &analysis, &ctx);

            if scene.show_now_playing {
                let np = NowPlayingInfo {
                    title: "Neon Laser Horizon".to_string(),
                    artist: "Kevin MacLeod".to_string(),
                    elapsed_secs: elapsed,
                    duration_secs: track_duration,
                    is_playing: true,
                    artwork_luma: Some(artwork),
                };
                now_playing::draw_horizon_strip(
                    &mut draw_list,
                    &np,
                    analysis.beat,
                    &palette,
                    logical_w,
                    logical_h,
                    strip_h,
                    elapsed,
                );
            }

            renderer.render(
                device,
                queue,
                &target.view,
                width,
                height,
                logical_w,
                logical_h,
                scene.display,
                dt,
                &draw_list,
            );
            target.readback(device, queue, &mut frame_buf);
            scene_elapsed += dt;
        } else {
            // Grand finale: full 1920x1080 5x5 matrix of all 25 visualizers!
            for px in frame_buf.as_chunks_mut::<4>().0 {
                *px = [0, 0, 0, 255];
            }

            let ox_base = 1usize; // (1920 - 1918) / 2
            let oy_base = 1usize; // (1080 - 1078) / 2

            for (i, &vis) in VisualizerId::ALL.iter().enumerate() {
                let row = i / 5;
                let col = i % 5;
                let ctx = RenderContext {
                    width: tile_w as f32 * 1.5,
                    height: tile_h as f32 * 1.5,
                    clock,
                    palette: MATRIX_PALETTES[i].palette(),
                    vu_bands: 20,
                };
                render_visualizer(vis, &mut draw_list, &analysis, &ctx);
                tile_renderer.render(
                    device,
                    queue,
                    &tile_target.view,
                    tile_w,
                    tile_h,
                    ctx.width,
                    ctx.height,
                    DisplayMode::OledPure,
                    dt,
                    &draw_list,
                );
                tile_target.readback(device, queue, &mut tile_buf);
                let ox = ox_base + (pad as usize) + col * (tile_w as usize + pad as usize);
                let oy = oy_base + (pad as usize) + row * (tile_h as usize + pad as usize);
                blit_matrix_tile(
                    &mut frame_buf,
                    width as usize,
                    &tile_buf,
                    tile_w as usize,
                    tile_h as usize,
                    ox,
                    oy,
                );
            }

            // Smooth 2.5s fade to pure OLED black at the end
            let remaining = total_secs - elapsed;
            if remaining < 2.5 {
                let gain = (remaining / 2.5).clamp(0.0, 1.0);
                for px in frame_buf.as_chunks_mut::<4>().0 {
                    px[0] = (f32::from(px[0]) * gain).round() as u8;
                    px[1] = (f32::from(px[1]) * gain).round() as u8;
                    px[2] = (f32::from(px[2]) * gain).round() as u8;
                }
            }
        }

        // Smooth 0.3s fade-in from pure OLED black at the start
        if elapsed < 0.3 {
            let gain = (elapsed / 0.3).clamp(0.0, 1.0);
            for px in frame_buf.as_chunks_mut::<4>().0 {
                px[0] = (f32::from(px[0]) * gain).round() as u8;
                px[1] = (f32::from(px[1]) * gain).round() as u8;
                px[2] = (f32::from(px[2]) * gain).round() as u8;
            }
        }

        out.write_all(&frame_buf).expect("failed to write frame");
        if (frame_idx + 1) % 300 == 0 || frame_idx + 1 == total_frames {
            eprintln!("  video frame {}/{}", frame_idx + 1, total_frames);
        }
    }
    out.flush().expect("failed to flush stdout");
}
