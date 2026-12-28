//! Taktlicht desktop reference app & Windows `.scr` screensaver runner.

mod audio;
mod audio_bridge;
mod config;

use audio::LiveAudioHandle;
use chrono::Timelike;
use clap::Parser;
use config::{AppConfig, default_config_path, load_config, save_config};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use taktlicht_dsp::{Analyzer, GrooveKind};
use taktlicht_render::{
    ClockTime, DisplayMode, DrawList, GpuRenderer, PaletteId, RenderContext, VisualizerId,
    render_visualizer,
};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

#[derive(Debug, Parser)]
#[command(
    name = "taktlicht",
    version,
    about = "Minimalist pitch-black OLED real-time audio visualizer & screensaver"
)]
struct Cli {
    /// Visualizer code (e.g. 00, 04, 31b, 38, 47). Run --list to see all 25.
    #[arg(short, long)]
    visualizer: Option<VisualizerId>,

    /// Color scheme (studio, mono, amber, synthwave, vfd, p31, crimson, ice, sunset).
    #[arg(short, long)]
    palette: Option<PaletteId>,

    /// Display emulation (oled, crt, crt-phosphor, vfd).
    #[arg(short, long)]
    display: Option<DisplayMode>,

    /// Use synthetic musical demo audio instead of live system audio loopback.
    #[arg(long)]
    demo: bool,

    /// Synthetic demo groove (house, jazz, synth, ambient).
    #[arg(short, long)]
    groove: Option<GrooveKind>,

    /// Start in borderless fullscreen mode.
    #[arg(short, long)]
    fullscreen: bool,

    /// Screensaver mode: borderless fullscreen, hide cursor, exit on key/click/mouse move (>6px after 500ms).
    #[arg(long)]
    screensaver: bool,

    /// Automatically cycle to the next visualizer every N seconds (0 = disabled).
    #[arg(long)]
    auto_cycle: Option<u64>,

    /// Frequency band count for #00 Vertical Squircle Spectrum VU (8..48).
    #[arg(long)]
    bands: Option<usize>,

    /// List all 25 visualizers, 9 palettes, and 4 display modes and exit.
    #[arg(long)]
    list: bool,

    /// Print config file path and exit (also triggered by Windows /c).
    #[arg(long)]
    show_config: bool,

    /// Run headless local UDP audio bridge for sandboxed macOS screensaver extensions.
    #[arg(long)]
    audio_bridge: bool,

    /// Loopback UDP port used by --audio-bridge (default: 47620).
    #[arg(long, default_value_t = audio_bridge::DEFAULT_BRIDGE_PORT)]
    audio_bridge_port: u16,
}

/// Translates Windows `.scr` screensaver CLI flags (`/s`, `/c`, `/p <HWND>`) into standard flags.
fn normalize_scr_args<I: IntoIterator<Item = String>>(args: I) -> Vec<String> {
    let mut out = Vec::new();
    let mut iter = args.into_iter();
    if let Some(bin) = iter.next() {
        out.push(bin);
    }
    while let Some(arg) = iter.next() {
        let lower = arg.to_ascii_lowercase();
        if lower == "/s" || lower == "-s" {
            out.push("--screensaver".to_string());
        } else if lower == "/c" || lower.starts_with("/c:") || lower == "-c" {
            out.push("--show-config".to_string());
        } else if lower == "/p" || lower.starts_with("/p:") {
            // Preview HWND parameter (Phase 2 native Win32 child embedding)
            if lower == "/p" {
                let _ = iter.next();
            }
        } else {
            out.push(arg);
        }
    }
    out
}

fn print_catalog() {
    println!(
        "=== Taktlicht Visualizers ({}) ===",
        VisualizerId::ALL.len()
    );
    for v in VisualizerId::ALL {
        println!(
            "  #{:<3}  {:<42} [{}]",
            v.code(),
            v.display_name(),
            v.category()
        );
    }
    println!("\n=== Color Schemes ({}) ===", PaletteId::ALL.len());
    for p in PaletteId::ALL {
        println!("  {:<10}  {}", p.as_str(), p.display_name());
    }
    println!("\n=== Display Emulations ({}) ===", DisplayMode::ALL.len());
    for d in DisplayMode::ALL {
        println!("  {:<13}  {}", d.as_str(), d.display_name());
    }
}

struct GpuState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_config: wgpu::SurfaceConfiguration,
    renderer: GpuRenderer,
}

struct TaktlichtApp {
    cfg: AppConfig,
    cfg_path: Option<PathBuf>,
    demo_mode: bool,
    start_fullscreen: bool,
    screensaver_mode: bool,
    paused: bool,
    modifiers: ModifiersState,

    analyzer: Analyzer,
    live_audio: Option<LiveAudioHandle>,
    pcm_scratch: Vec<f32>,
    draw_list: DrawList,

    gpu: Option<GpuState>,
    started_at: Instant,
    last_frame: Instant,
    last_cycle: Instant,
    initial_cursor: Option<PhysicalPosition<f64>>,
}

impl TaktlichtApp {
    fn new(cli: Cli) -> Self {
        let cfg_path = default_config_path();
        let mut cfg = cfg_path.as_deref().map(load_config).unwrap_or_default();

        if let Some(v) = cli.visualizer {
            cfg.visualizer = v;
        }
        if let Some(p) = cli.palette {
            cfg.palette = p;
        }
        if let Some(d) = cli.display {
            cfg.display = d;
        }
        if let Some(g) = cli.groove {
            cfg.groove = g;
        }
        if let Some(secs) = cli.auto_cycle {
            cfg.auto_cycle_secs = secs;
        }
        if let Some(bands) = cli.bands {
            cfg.vu_bands = bands.clamp(8, 48);
        }

        let mut demo_mode = cli.demo;
        let live_audio = if !demo_mode {
            match LiveAudioHandle::try_start() {
                Ok(handle) => {
                    eprintln!("Taktlicht live audio: {}", handle.label());
                    Some(handle)
                }
                Err(reason) => {
                    eprintln!(
                        "Live audio unavailable ({reason}) — falling back to synthetic demo mode."
                    );
                    demo_mode = true;
                    None
                }
            }
        } else {
            None
        };

        let now = Instant::now();
        Self {
            cfg,
            cfg_path,
            demo_mode,
            start_fullscreen: cli.fullscreen || cli.screensaver,
            screensaver_mode: cli.screensaver,
            paused: false,
            modifiers: ModifiersState::empty(),
            analyzer: Analyzer::new(48_000, now_epoch_sec()),
            live_audio,
            pcm_scratch: Vec::with_capacity(8192),
            draw_list: DrawList::with_capacity(2048),
            gpu: None,
            started_at: now,
            last_frame: now,
            last_cycle: now,
            initial_cursor: None,
        }
    }

    fn update_title(&self) {
        let Some(gpu) = &self.gpu else { return };
        let src = if self.demo_mode {
            format!("Demo: {}", self.cfg.groove.display_name())
        } else {
            "Live Audio".to_string()
        };
        let title = format!(
            "Taktlicht — #{} {} · {} · {} [{}]",
            self.cfg.visualizer.code(),
            self.cfg.visualizer.display_name(),
            self.cfg.palette.display_name(),
            self.cfg.display.display_name(),
            src
        );
        gpu.window.set_title(&title);
    }

    fn toggle_audio_source(&mut self) {
        if self.demo_mode {
            if self.live_audio.is_none() {
                match LiveAudioHandle::try_start() {
                    Ok(handle) => {
                        eprintln!("Switched to live audio: {}", handle.label());
                        self.live_audio = Some(handle);
                        self.demo_mode = false;
                    }
                    Err(err) => {
                        eprintln!("Could not start live audio: {err}");
                    }
                }
            } else {
                self.demo_mode = false;
            }
        } else {
            self.demo_mode = true;
        }
        self.update_title();
    }

    fn persist_config(&self) {
        if let Some(path) = &self.cfg_path {
            let _ = save_config(path, &self.cfg);
        }
    }
}

impl ApplicationHandler for TaktlichtApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }

        let attrs = Window::default_attributes()
            .with_title("Taktlicht")
            .with_inner_size(winit::dpi::LogicalSize::new(1120.0_f64, 680.0_f64))
            .with_fullscreen(if self.start_fullscreen {
                Some(Fullscreen::Borderless(None))
            } else {
                None
            });

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create Taktlicht window"),
        );

        if self.screensaver_mode {
            window.set_cursor_visible(false);
        }

        let size = window.inner_size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(Arc::clone(&window))
            .expect("failed creating wgpu surface");

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("no compatible GPU adapter found");

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("taktlicht.device"),
                required_features: wgpu::Features::empty(),
                required_limits:
                    wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .expect("failed requesting GPU device");

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        surface.configure(&device, &surface_config);

        let renderer =
            GpuRenderer::new(&device, format, surface_config.width, surface_config.height);

        self.gpu = Some(GpuState {
            window,
            surface,
            device,
            queue,
            surface_config,
            renderer,
        });
        self.update_title();
        event_loop.set_control_flow(ControlFlow::Poll);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.persist_config();
                event_loop.exit();
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
            }
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = &mut self.gpu
                    && new_size.width > 0
                    && new_size.height > 0
                {
                    gpu.surface_config.width = new_size.width;
                    gpu.surface_config.height = new_size.height;
                    gpu.surface.configure(&gpu.device, &gpu.surface_config);
                    gpu.renderer
                        .resize(&gpu.device, new_size.width, new_size.height);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.screensaver_mode && self.started_at.elapsed() > Duration::from_millis(500) {
                    if let Some(orig) = self.initial_cursor {
                        let dist = (position.x - orig.x).hypot(position.y - orig.y);
                        if dist > 6.0 {
                            self.persist_config();
                            event_loop.exit();
                        }
                    } else {
                        self.initial_cursor = Some(position);
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left | MouseButton::Right,
                ..
            } => {
                if self.screensaver_mode && self.started_at.elapsed() > Duration::from_millis(500) {
                    self.persist_config();
                    event_loop.exit();
                }
            }
            WindowEvent::KeyboardInput { event: key_ev, .. }
                if key_ev.state == ElementState::Pressed =>
            {
                if self.screensaver_mode {
                    self.persist_config();
                    event_loop.exit();
                    return;
                }
                match key_ev.logical_key {
                    Key::Named(NamedKey::Escape) => {
                        self.persist_config();
                        event_loop.exit();
                    }
                    Key::Named(NamedKey::ArrowRight) => {
                        self.cfg.visualizer = self.cfg.visualizer.next();
                        if let Some(gpu) = &mut self.gpu {
                            gpu.renderer.reset_trails();
                        }
                        self.last_cycle = Instant::now();
                        self.update_title();
                    }
                    Key::Named(NamedKey::ArrowLeft) => {
                        self.cfg.visualizer = self.cfg.visualizer.prev();
                        if let Some(gpu) = &mut self.gpu {
                            gpu.renderer.reset_trails();
                        }
                        self.last_cycle = Instant::now();
                        self.update_title();
                    }
                    Key::Named(NamedKey::Space) => {
                        self.paused = !self.paused;
                    }
                    Key::Character(ref ch) => match ch.to_ascii_lowercase().as_str() {
                        "q" => {
                            self.persist_config();
                            event_loop.exit();
                        }
                        "c" => {
                            self.cfg.palette = if self.modifiers.shift_key() {
                                self.cfg.palette.prev()
                            } else {
                                self.cfg.palette.next()
                            };
                            if let Some(gpu) = &mut self.gpu {
                                gpu.renderer.reset_trails();
                            }
                            self.update_title();
                        }
                        "d" => {
                            self.cfg.display = self.cfg.display.next();
                            self.update_title();
                        }
                        "f" => {
                            if let Some(gpu) = &self.gpu {
                                if gpu.window.fullscreen().is_some() {
                                    gpu.window.set_fullscreen(None);
                                } else {
                                    gpu.window
                                        .set_fullscreen(Some(Fullscreen::Borderless(None)));
                                }
                            }
                        }
                        "g" => {
                            self.cfg.groove = self.cfg.groove.next();
                            self.update_title();
                        }
                        "m" => {
                            self.toggle_audio_source();
                        }
                        "a" => {
                            self.cfg.auto_cycle_secs =
                                if self.cfg.auto_cycle_secs == 0 { 45 } else { 0 };
                            self.last_cycle = Instant::now();
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.0, 0.05);
                self.last_frame = now;

                if self.cfg.auto_cycle_secs > 0
                    && now.duration_since(self.last_cycle)
                        >= Duration::from_secs(self.cfg.auto_cycle_secs)
                {
                    self.cfg.visualizer = self.cfg.visualizer.next();
                    self.last_cycle = now;
                    if let Some(gpu) = &mut self.gpu {
                        gpu.renderer.reset_trails();
                    }
                    self.update_title();
                }

                let epoch_sec = now_epoch_sec();
                let step_dt = if self.paused { 0.0 } else { dt };

                let frame = if self.demo_mode {
                    self.analyzer.step_demo(step_dt, epoch_sec, self.cfg.groove)
                } else {
                    if let Some(live) = &self.live_audio {
                        let (ch, sr) = live.drain_into(&mut self.pcm_scratch);
                        if !self.pcm_scratch.is_empty() {
                            self.analyzer.push_interleaved(&self.pcm_scratch, ch, sr);
                        }
                    }
                    self.analyzer.step_live(step_dt, epoch_sec)
                };

                let Some(gpu) = &mut self.gpu else { return };
                let scale = gpu.window.scale_factor() as f32;
                let logical_w = (gpu.surface_config.width as f32 / scale).max(1.0);
                let logical_h = (gpu.surface_config.height as f32 / scale).max(1.0);
                let ctx = RenderContext {
                    width: logical_w,
                    height: logical_h,
                    clock: local_clock_time(),
                    palette: self.cfg.palette.palette(),
                    vu_bands: self.cfg.vu_bands,
                };
                render_visualizer(self.cfg.visualizer, &mut self.draw_list, &frame, &ctx);

                match gpu.surface.get_current_texture() {
                    Ok(output) => {
                        let view = output
                            .texture
                            .create_view(&wgpu::TextureViewDescriptor::default());
                        gpu.renderer.render(
                            &gpu.device,
                            &gpu.queue,
                            &view,
                            gpu.surface_config.width,
                            gpu.surface_config.height,
                            logical_w,
                            logical_h,
                            self.cfg.display,
                            step_dt,
                            &self.draw_list,
                        );
                        output.present();
                    }
                    Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                        gpu.surface.configure(&gpu.device, &gpu.surface_config);
                    }
                    Err(wgpu::SurfaceError::OutOfMemory) => {
                        self.persist_config();
                        event_loop.exit();
                    }
                    Err(wgpu::SurfaceError::Timeout | wgpu::SurfaceError::Other) => {}
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}

fn now_epoch_sec() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn local_clock_time() -> ClockTime {
    let now = chrono::Local::now();
    ClockTime {
        hour: now.hour() as u8,
        minute: now.minute() as u8,
    }
}

fn main() {
    let args = normalize_scr_args(std::env::args());
    let cli = Cli::parse_from(args);

    if cli.list {
        print_catalog();
        return;
    }
    if cli.show_config {
        if let Some(path) = default_config_path() {
            println!("Config file: {}", path.display());
            if !path.exists() {
                let _ = save_config(&path, &AppConfig::default());
            }
        }
        return;
    }
    if cli.audio_bridge {
        if let Err(err) = audio_bridge::run_audio_bridge(cli.audio_bridge_port) {
            eprintln!("Taktlicht audio bridge error: {err}");
            std::process::exit(1);
        }
        return;
    }

    let event_loop = EventLoop::new().expect("failed creating event loop");
    let mut app = TaktlichtApp::new(cli);
    event_loop.run_app(&mut app).expect("event loop error");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_windows_scr_flags() {
        let s = normalize_scr_args(["taktlicht.scr".into(), "/S".into()]);
        assert_eq!(s, vec!["taktlicht.scr", "--screensaver"]);

        let c = normalize_scr_args(["taktlicht.scr".into(), "/c:12345".into()]);
        assert_eq!(c, vec!["taktlicht.scr", "--show-config"]);

        let p = normalize_scr_args(["taktlicht.scr".into(), "/p".into(), "98765".into()]);
        assert_eq!(p, vec!["taktlicht.scr"]);
    }
}
