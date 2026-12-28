//! Taktlicht desktop reference app & Windows `.scr` screensaver runner.

mod audio;
mod audio_bridge;
mod config;
mod keep_awake;
mod now_playing;
mod overlay;

use audio::LiveAudioHandle;
use chrono::Timelike;
use clap::Parser;
use config::{
    AppConfig, AutoCycleMode, MAX_AUTO_CYCLE_MINUTES, default_config_path, load_config, save_config,
};
use keep_awake::KeepAwakeGuard;
use now_playing::NowPlayingHandle;
use overlay::DesktopOverlay;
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
use winit::window::{Fullscreen, Icon, Window, WindowId};

const WINDOW_ICON_RGBA: &[u8] = include_bytes!("../assets/icon_64.rgba");
const WINDOW_ICON_SIZE: u32 = 64;

fn load_window_icon() -> Option<Icon> {
    Icon::from_rgba(
        WINDOW_ICON_RGBA.to_vec(),
        WINDOW_ICON_SIZE,
        WINDOW_ICON_SIZE,
    )
    .ok()
}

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

    /// Automatically cycle enabled visualizers every N minutes (0 = disabled / never).
    #[arg(long, alias = "auto-cycle-minutes")]
    auto_cycle: Option<u32>,

    /// Cycle enabled visualizers automatically when a probable track change (silence gap) is detected.
    #[arg(long, alias = "cycle-on-track-change")]
    auto_cycle_track_change: bool,

    /// Also advance the color scheme (through enabled palettes) whenever auto-cycling visualizers.
    #[arg(long)]
    cycle_palettes: bool,

    /// Hide the Horizon Baseline Strip (Now Playing track info & squircle cover art).
    #[arg(long)]
    no_now_playing: bool,

    /// Frequency band count for #00 Vertical Squircle Spectrum VU (8..48).
    #[arg(long)]
    bands: Option<usize>,

    /// List all 25 visualizers, 9 palettes, and 4 display modes and exit.
    #[arg(long)]
    list: bool,

    /// Open the graphical Configuration Dialog (also triggered by Windows /c).
    #[arg(long)]
    config: bool,

    /// Print config file path and exit.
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
            out.push("--config".to_string());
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
    overlay: DesktopOverlay,
}

struct TaktlichtApp {
    cfg: AppConfig,
    cfg_path: Option<PathBuf>,
    demo_mode: bool,
    demo_groove: GrooveKind,
    start_fullscreen: bool,
    screensaver_mode: bool,
    config_only_mode: bool,
    paused: bool,
    last_nonzero_cycle_minutes: u32,
    modifiers: ModifiersState,

    analyzer: Analyzer,
    live_audio: Option<LiveAudioHandle>,
    now_playing: Option<NowPlayingHandle>,
    last_track_change_seq: u64,
    now_playing_strip_visible: bool,
    _keep_awake: Option<KeepAwakeGuard>,
    pcm_scratch: Vec<f32>,
    draw_list: DrawList,

    gpu: Option<GpuState>,
    started_at: Instant,
    last_frame: Instant,
    last_cycle: Instant,
    initial_cursor: Option<PhysicalPosition<f64>>,
    last_cursor: Option<PhysicalPosition<f64>>,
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
        if let Some(mins) = cli.auto_cycle {
            cfg.auto_cycle_minutes = mins.min(MAX_AUTO_CYCLE_MINUTES);
            cfg.auto_cycle_mode = if cfg.auto_cycle_minutes > 0 {
                AutoCycleMode::Timer
            } else {
                AutoCycleMode::Off
            };
        }
        if cli.auto_cycle_track_change {
            cfg.auto_cycle_mode = AutoCycleMode::TrackChange;
        }
        if cli.cycle_palettes {
            cfg.cycle_palettes_with_visualizer = true;
        }
        if cli.no_now_playing {
            cfg.show_now_playing = false;
        }
        if let Some(bands) = cli.bands {
            cfg.vu_bands = bands.clamp(8, 48);
        }
        cfg.normalize();

        let config_only_mode = cli.config;
        let demo_mode = cli.demo;
        let demo_groove = cli.groove.unwrap_or(GrooveKind::House);
        let live_audio = if !config_only_mode && !demo_mode {
            match LiveAudioHandle::try_start() {
                Ok(handle) => {
                    eprintln!("Taktlicht live audio: {}", handle.label());
                    Some(handle)
                }
                Err(reason) => {
                    eprintln!(
                        "Taktlicht live audio unavailable ({reason}) — waiting for system audio."
                    );
                    None
                }
            }
        } else {
            None
        };

        let last_nonzero_cycle_minutes = if cfg.auto_cycle_minutes > 0 {
            cfg.auto_cycle_minutes
        } else {
            5
        };

        let keep_awake = if !config_only_mode {
            KeepAwakeGuard::start()
        } else {
            None
        };

        let now_playing = if !config_only_mode {
            NowPlayingHandle::try_start()
        } else {
            None
        };

        let now = Instant::now();
        Self {
            cfg,
            cfg_path,
            demo_mode,
            demo_groove,
            start_fullscreen: !config_only_mode && (cli.fullscreen || cli.screensaver),
            screensaver_mode: !config_only_mode && cli.screensaver,
            config_only_mode,
            paused: false,
            last_nonzero_cycle_minutes,
            modifiers: ModifiersState::empty(),
            analyzer: Analyzer::new(48_000, now_epoch_sec()),
            live_audio,
            now_playing,
            last_track_change_seq: 0,
            now_playing_strip_visible: false,
            _keep_awake: keep_awake,
            pcm_scratch: Vec::with_capacity(8192),
            draw_list: DrawList::with_capacity(2048),
            gpu: None,
            started_at: now,
            last_frame: now,
            last_cycle: now,
            initial_cursor: None,
            last_cursor: None,
        }
    }

    fn update_title(&self) {
        let Some(gpu) = &self.gpu else { return };
        if self.config_only_mode {
            gpu.window.set_title("Taktlicht Configuration");
            return;
        }
        let title = if self.demo_mode {
            format!(
                "Taktlicht — #{} {} · {} · {} [Demo: {}]",
                self.cfg.visualizer.code(),
                self.cfg.visualizer.display_name(),
                self.cfg.palette.display_name(),
                self.cfg.display.display_name(),
                self.demo_groove.display_name()
            )
        } else {
            format!(
                "Taktlicht — #{} {} · {} · {}",
                self.cfg.visualizer.code(),
                self.cfg.visualizer.display_name(),
                self.cfg.palette.display_name(),
                self.cfg.display.display_name()
            )
        };
        gpu.window.set_title(&title);
    }

    fn persist_config(&self) {
        if let Some(path) = &self.cfg_path {
            let _ = save_config(path, &self.cfg);
        }
    }

    fn step_visualizer(&mut self, forward: bool, now: Instant, persist: bool) {
        let next_vis = if forward {
            self.cfg.visualizer.next_in_mask(self.cfg.cycle_mask())
        } else {
            self.cfg.visualizer.prev_in_mask(self.cfg.cycle_mask())
        };
        let vis_changed = next_vis != self.cfg.visualizer;
        let pal_changed = if self.cfg.cycle_palettes_with_visualizer {
            let next_pal = if forward {
                self.cfg.palette.next_in_mask(self.cfg.palette_cycle_mask())
            } else {
                self.cfg.palette.prev_in_mask(self.cfg.palette_cycle_mask())
            };
            let changed = next_pal != self.cfg.palette;
            self.cfg.palette = next_pal;
            changed
        } else {
            false
        };
        self.last_cycle = now;
        if vis_changed {
            self.cfg.visualizer = next_vis;
        }
        if (vis_changed || pal_changed)
            && let Some(gpu) = &mut self.gpu
        {
            gpu.renderer.reset_trails();
        }
        if persist && (vis_changed || pal_changed) {
            self.persist_config();
        }
        if vis_changed || pal_changed {
            self.update_title();
        }
    }

    fn step_palette(&mut self, forward: bool) {
        let next_pal = if forward {
            self.cfg.palette.next_in_mask(self.cfg.palette_cycle_mask())
        } else {
            self.cfg.palette.prev_in_mask(self.cfg.palette_cycle_mask())
        };
        if next_pal != self.cfg.palette {
            self.cfg.palette = next_pal;
            if let Some(gpu) = &mut self.gpu {
                gpu.renderer.reset_trails();
            }
            self.persist_config();
            self.update_title();
        }
    }
}

impl ApplicationHandler for TaktlichtApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }

        let initial_size = if self.config_only_mode {
            winit::dpi::LogicalSize::new(560.0_f64, 620.0_f64)
        } else {
            winit::dpi::LogicalSize::new(1120.0_f64, 680.0_f64)
        };
        let attrs = Window::default_attributes()
            .with_title(if self.config_only_mode {
                "Taktlicht Configuration"
            } else {
                "Taktlicht"
            })
            .with_inner_size(initial_size)
            .with_resizable(!self.config_only_mode)
            .with_window_icon(load_window_icon())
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
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(Arc::clone(&window))
            .expect("failed creating wgpu surface");

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("no compatible GPU adapter found");

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("taktlicht.device"),
            required_features: wgpu::Features::empty(),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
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
            color_space: wgpu::SurfaceColorSpace::Auto,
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
        let overlay = DesktopOverlay::new(&window, &device, format, self.config_only_mode);

        self.gpu = Some(GpuState {
            window,
            surface,
            device,
            queue,
            surface_config,
            renderer,
            overlay,
        });
        self.update_title();
        event_loop.set_control_flow(ControlFlow::Poll);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let mut consumed_by_overlay = false;
        if let Some(gpu) = &mut self.gpu {
            consumed_by_overlay = gpu.overlay.on_window_event(&gpu.window, &event);
        }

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
                } else if !self.screensaver_mode && !self.config_only_mode {
                    if let Some(prev) = self.last_cursor {
                        let dist = (position.x - prev.x).hypot(position.y - prev.y);
                        if dist >= 2.0 {
                            self.last_cursor = Some(position);
                            if let Some(gpu) = &mut self.gpu
                                && !gpu.overlay.dialog_open
                            {
                                gpu.overlay.notify_mouse_moved(Instant::now());
                            }
                        }
                    } else {
                        self.last_cursor = Some(position);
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

                let dialog_open = self.gpu.as_ref().is_some_and(|g| g.overlay.dialog_open);

                // Escape always closes the config dialog (or exits in config-only/normal mode)
                if matches!(key_ev.logical_key, Key::Named(NamedKey::Escape)) {
                    self.persist_config();
                    if dialog_open && !self.config_only_mode {
                        if let Some(gpu) = &mut self.gpu {
                            gpu.overlay.dialog_open = false;
                        }
                    } else {
                        event_loop.exit();
                    }
                    return;
                }

                // Cmd+, / Ctrl+, always toggles the config dialog in standalone mode
                if !self.config_only_mode
                    && (self.modifiers.super_key() || self.modifiers.control_key())
                    && matches!(&key_ev.logical_key, Key::Character(ch) if ch == ",")
                {
                    if let Some(gpu) = &mut self.gpu {
                        gpu.overlay.toggle_dialog();
                    }
                    return;
                }

                if dialog_open {
                    if !consumed_by_overlay
                        && !self.config_only_mode
                        && matches!(&key_ev.logical_key, Key::Character(ch) if ch == "," || ch.eq_ignore_ascii_case("o"))
                    {
                        self.persist_config();
                        if let Some(gpu) = &mut self.gpu {
                            gpu.overlay.dialog_open = false;
                        }
                    }
                    return;
                }

                match key_ev.logical_key {
                    Key::Named(NamedKey::ArrowRight) => {
                        self.step_visualizer(true, Instant::now(), true);
                    }
                    Key::Named(NamedKey::ArrowLeft) => {
                        self.step_visualizer(false, Instant::now(), true);
                    }
                    Key::Named(NamedKey::Space) => {
                        self.paused = !self.paused;
                    }
                    Key::Character(ref ch) => match ch.to_ascii_lowercase().as_str() {
                        "," | "o" => {
                            if let Some(gpu) = &mut self.gpu {
                                gpu.overlay.toggle_dialog();
                            }
                        }
                        "q" => {
                            self.persist_config();
                            event_loop.exit();
                        }
                        "c" => {
                            self.step_palette(!self.modifiers.shift_key());
                        }
                        "d" => {
                            self.cfg.display = self.cfg.display.next();
                            self.persist_config();
                            self.update_title();
                        }
                        "n" => {
                            self.cfg.show_now_playing = !self.cfg.show_now_playing;
                            if let Some(gpu) = &mut self.gpu {
                                gpu.renderer.reset_trails();
                                if !self.now_playing_strip_visible {
                                    gpu.overlay.notify_mouse_moved(Instant::now());
                                }
                            }
                            self.persist_config();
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
                        "a" => {
                            match self.cfg.auto_cycle_mode {
                                AutoCycleMode::Off => {
                                    self.cfg.auto_cycle_mode = AutoCycleMode::Timer;
                                    self.cfg.auto_cycle_minutes =
                                        self.last_nonzero_cycle_minutes.max(1);
                                }
                                AutoCycleMode::Timer => {
                                    if self.cfg.auto_cycle_minutes > 0 {
                                        self.last_nonzero_cycle_minutes =
                                            self.cfg.auto_cycle_minutes;
                                    }
                                    self.cfg.auto_cycle_mode = AutoCycleMode::TrackChange;
                                }
                                AutoCycleMode::TrackChange => {
                                    self.cfg.auto_cycle_mode = AutoCycleMode::Off;
                                    self.cfg.auto_cycle_minutes = 0;
                                }
                            }
                            self.last_cycle = Instant::now();
                            self.persist_config();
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

                if !self.config_only_mode
                    && let Some(interval) = self.cfg.auto_cycle_duration()
                    && now.duration_since(self.last_cycle) >= interval
                {
                    self.step_visualizer(true, now, false);
                }

                let epoch_sec = now_epoch_sec();
                let step_dt = if self.paused { 0.0 } else { dt };

                let frame = if self.config_only_mode {
                    None
                } else if self.demo_mode {
                    Some(
                        self.analyzer
                            .step_demo(step_dt, epoch_sec, self.demo_groove),
                    )
                } else {
                    if let Some(live) = &self.live_audio {
                        let (ch, sr) = live.drain_into(&mut self.pcm_scratch);
                        if !self.pcm_scratch.is_empty() {
                            self.analyzer.push_interleaved(&self.pcm_scratch, ch, sr);
                        }
                    }
                    Some(self.analyzer.step_live(step_dt, epoch_sec))
                };

                let os_track = if !self.config_only_mode && self.cfg.show_now_playing {
                    self.now_playing.as_ref().and_then(|np| np.snapshot(now))
                } else {
                    None
                };
                let live_track = os_track.clone().or_else(|| {
                    if !self.config_only_mode && self.demo_mode && self.cfg.show_now_playing {
                        Some(demo_now_playing(
                            self.demo_groove,
                            self.started_at.elapsed().as_secs_f32(),
                            !self.paused,
                        ))
                    } else {
                        None
                    }
                });
                let real_track_changed = self
                    .now_playing
                    .as_ref()
                    .is_some_and(|np| np.take_track_changed(&mut self.last_track_change_seq));

                if !self.config_only_mode && !self.paused && self.cfg.auto_cycle_on_track_change() {
                    let should_cycle = if os_track.is_some() {
                        real_track_changed
                    } else {
                        frame.as_ref().is_some_and(|f| f.track_changed)
                    };
                    if should_cycle {
                        self.step_visualizer(true, now, false);
                    }
                }

                let strip_now_visible = live_track.is_some();
                if strip_now_visible != self.now_playing_strip_visible {
                    self.now_playing_strip_visible = strip_now_visible;
                    if let Some(gpu) = &mut self.gpu {
                        gpu.renderer.reset_trails();
                    }
                }

                let mut overlay_actions = overlay::OverlayActions::default();
                {
                    let Some(gpu) = &mut self.gpu else { return };
                    let scale = gpu.window.scale_factor() as f32;
                    let logical_w = (gpu.surface_config.width as f32 / scale).max(1.0);
                    let logical_h = (gpu.surface_config.height as f32 / scale).max(1.0);

                    if let Some(frame) = frame {
                        let palette = self.cfg.palette.palette();
                        let strip_h = if live_track.is_some() {
                            taktlicht_render::now_playing::strip_height(logical_h)
                        } else {
                            0.0
                        };
                        let ctx = RenderContext {
                            width: logical_w,
                            height: (logical_h - strip_h).max(4.0),
                            clock: local_clock_time(),
                            palette,
                            vu_bands: self.cfg.vu_bands,
                        };
                        render_visualizer(self.cfg.visualizer, &mut self.draw_list, &frame, &ctx);
                        if let Some(track) = &live_track
                            && strip_h > 0.0
                        {
                            taktlicht_render::now_playing::draw_horizon_strip(
                                &mut self.draw_list,
                                track,
                                frame.beat,
                                &palette,
                                logical_w,
                                logical_h,
                                strip_h,
                                self.started_at.elapsed().as_secs_f32(),
                            );
                        }
                    } else {
                        self.draw_list.clear();
                    }

                    match gpu.surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(output)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(output) => {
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
                                if self.config_only_mode {
                                    DisplayMode::OledPure
                                } else {
                                    self.cfg.display
                                },
                                step_dt,
                                &self.draw_list,
                            );
                            if gpu.overlay.is_visible(now) {
                                overlay_actions = gpu.overlay.render(
                                    &gpu.window,
                                    &gpu.device,
                                    &gpu.queue,
                                    &view,
                                    gpu.surface_config.width,
                                    gpu.surface_config.height,
                                    now,
                                    &mut self.cfg,
                                    self.demo_mode,
                                );
                            }
                            gpu.queue.present(output);
                        }
                        wgpu::CurrentSurfaceTexture::Lost
                        | wgpu::CurrentSurfaceTexture::Outdated => {
                            gpu.surface.configure(&gpu.device, &gpu.surface_config);
                        }
                        wgpu::CurrentSurfaceTexture::Timeout
                        | wgpu::CurrentSurfaceTexture::Occluded
                        | wgpu::CurrentSurfaceTexture::Validation => {}
                    }
                }

                if overlay_actions.reset_trails
                    && let Some(gpu) = &mut self.gpu
                {
                    gpu.renderer.reset_trails();
                }
                if overlay_actions.config_changed {
                    if self.cfg.auto_cycle_minutes > 0 {
                        self.last_nonzero_cycle_minutes = self.cfg.auto_cycle_minutes;
                    }
                    self.last_cycle = now;
                    self.persist_config();
                    self.update_title();
                }
                if overlay_actions.exit_app {
                    self.persist_config();
                    event_loop.exit();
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

fn demo_now_playing(
    groove: GrooveKind,
    elapsed: f32,
    is_playing: bool,
) -> taktlicht_render::NowPlayingInfo {
    const DEMO_DUR: f32 = 240.0;
    let mut art = [0u8; taktlicht_render::ARTWORK_LUMA_LEN];
    for y in 0..16usize {
        for x in 0..16usize {
            let dx = x as f32 - 7.5;
            let dy = y as f32 - 7.5;
            let r = dx.hypot(dy);
            let luma = if (r - 6.0).abs() < 1.15 || (r - 3.3).abs() < 0.95 {
                215u8
            } else if r < 1.4 {
                245u8
            } else if r < 6.0 {
                72u8
            } else {
                0u8
            };
            art[y * 16 + x] = luma;
        }
    }
    taktlicht_render::NowPlayingInfo {
        title: format!("{} Demo", groove.display_name()),
        artist: "Taktlicht".to_string(),
        elapsed_secs: elapsed.rem_euclid(DEMO_DUR),
        duration_secs: DEMO_DUR,
        is_playing,
        artwork_luma: Some(art),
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
    fn embedded_window_icon_loads_cleanly() {
        assert!(load_window_icon().is_some());
    }

    #[test]
    fn normalizes_windows_scr_flags() {
        let s = normalize_scr_args(["taktlicht.scr".into(), "/S".into()]);
        assert_eq!(s, vec!["taktlicht.scr", "--screensaver"]);

        let c = normalize_scr_args(["taktlicht.scr".into(), "/c:12345".into()]);
        assert_eq!(c, vec!["taktlicht.scr", "--config"]);

        let p = normalize_scr_args(["taktlicht.scr".into(), "/p".into(), "98765".into()]);
        assert_eq!(p, vec!["taktlicht.scr"]);
    }
}
