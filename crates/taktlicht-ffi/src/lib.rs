//! C-ABI & Android JNI native screensaver engine wrapping `taktlicht-dsp` + `taktlicht-render`.
//!
//! All `unsafe` surface-handle interop (`CAMetalLayer*`, `ANativeWindow*`, raw C pointers) is
//! intentionally isolated to this crate so the core crates stay 100% `unsafe_code = "deny"`.

use std::ffi::{CStr, c_char, c_void};
use std::ptr;
use std::sync::OnceLock;
use taktlicht_dsp::{Analyzer, GrooveKind};
use taktlicht_render::{
    ARTWORK_LUMA_LEN, ClockTime, DisplayMode, DrawList, GpuRenderer, NowPlayingInfo, PaletteId,
    RenderContext, VisualizerId, now_playing, render_visualizer,
};

/// Opaque GPU-backed Taktlicht engine owned by native Swift/Kotlin/C screensaver shells.
pub struct TaktlichtEngine {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_config: wgpu::SurfaceConfiguration,
    renderer: GpuRenderer,
    analyzer: Analyzer,
    draw_list: DrawList,

    scale: f32,
    visualizer: VisualizerId,
    palette: PaletteId,
    display: DisplayMode,
    groove: GrooveKind,
    demo_mode: bool,
    auto_cycle_secs: u64,
    auto_cycle_track_change: bool,
    cycle_mask: u32,
    cycle_palettes: bool,
    palette_cycle_mask: u32,
    cycle_elapsed: f32,
    vu_bands: usize,
    show_now_playing: bool,
    now_playing_info: Option<NowPlayingInfo>,
    now_playing_scroll_time: f32,
    last_track_identity: Option<(String, String)>,
    pending_os_track_change: bool,
}

impl TaktlichtEngine {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    fn from_surface_target(
        target: wgpu::SurfaceTargetUnsafe,
        phys_w: u32,
        phys_h: u32,
        scale: f32,
        initial_epoch_secs: f64,
    ) -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        // SAFETY: Caller supplies a valid live native layer/window handle matching `target`.
        let surface = unsafe { instance.create_surface_unsafe(target) }.ok()?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .ok()?;

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("taktlicht.ffi.device"),
            required_features: wgpu::Features::empty(),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .ok()?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| caps.formats.first().copied())?;
        let alpha_mode = caps.alpha_modes.first().copied()?;

        let w = phys_w.max(1);
        let h = phys_h.max(1);
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: w,
            height: h,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        surface.configure(&device, &surface_config);

        let renderer = GpuRenderer::new(&device, format, w, h);
        Some(Self {
            surface,
            device,
            queue,
            surface_config,
            renderer,
            analyzer: Analyzer::new(48_000, initial_epoch_secs),
            draw_list: DrawList::with_capacity(2048),
            scale: scale.clamp(0.5, 6.0),
            visualizer: VisualizerId::default(),
            palette: PaletteId::default(),
            display: DisplayMode::default(),
            groove: GrooveKind::default(),
            demo_mode: false,
            auto_cycle_secs: 0,
            auto_cycle_track_change: false,
            cycle_mask: VisualizerId::ALL_MASK,
            cycle_palettes: false,
            palette_cycle_mask: PaletteId::ALL_MASK,
            cycle_elapsed: 0.0,
            vu_bands: 24,
            show_now_playing: true,
            now_playing_info: None,
            now_playing_scroll_time: 0.0,
            last_track_identity: None,
            pending_os_track_change: false,
        })
    }

    fn resize(&mut self, phys_w: u32, phys_h: u32, scale: f32) {
        let w = phys_w.max(1);
        let h = phys_h.max(1);
        self.scale = scale.clamp(0.5, 6.0);
        if self.surface_config.width == w && self.surface_config.height == h {
            return;
        }
        self.surface_config.width = w;
        self.surface_config.height = h;
        self.surface.configure(&self.device, &self.surface_config);
        self.renderer.resize(&self.device, w, h);
    }

    fn advance_auto_cycle(&mut self) {
        self.cycle_elapsed = 0.0;
        let next_vis = self.visualizer.next_in_mask(self.cycle_mask);
        if next_vis != self.visualizer {
            self.visualizer = next_vis;
            self.renderer.reset_trails();
        }
        if self.cycle_palettes {
            self.palette = self.palette.next_in_mask(self.palette_cycle_mask);
        }
    }

    fn render_frame(&mut self, dt: f32, now_epoch_secs: f64, hour: u8, minute: u8) -> bool {
        let step_dt = dt.clamp(0.0, 0.05);
        if !self.auto_cycle_track_change && self.auto_cycle_secs > 0 {
            self.cycle_elapsed += step_dt;
            if self.cycle_elapsed >= self.auto_cycle_secs as f32 {
                self.advance_auto_cycle();
            }
        }

        let frame = if self.demo_mode {
            self.analyzer
                .step_demo(step_dt, now_epoch_secs, self.groove)
        } else {
            self.analyzer.step_live(step_dt, now_epoch_secs)
        };

        if self.auto_cycle_track_change {
            let has_os_metadata = self
                .now_playing_info
                .as_ref()
                .is_some_and(NowPlayingInfo::has_text);
            let triggered = if self.pending_os_track_change {
                self.pending_os_track_change = false;
                true
            } else {
                !has_os_metadata && frame.track_changed
            };
            if triggered {
                self.advance_auto_cycle();
            }
        } else {
            self.pending_os_track_change = false;
        }

        if let Some(info) = &mut self.now_playing_info
            && info.is_playing
        {
            info.elapsed_secs += step_dt;
            if info.duration_secs > 0.0 {
                info.elapsed_secs = info.elapsed_secs.min(info.duration_secs);
            }
        }
        self.now_playing_scroll_time += step_dt;

        let logical_w = (self.surface_config.width as f32 / self.scale).max(1.0);
        let logical_h = (self.surface_config.height as f32 / self.scale).max(1.0);
        let active_now_playing = self
            .show_now_playing
            .then_some(self.now_playing_info.as_ref())
            .flatten()
            .filter(|info| info.has_text());
        let strip_h = if active_now_playing.is_some() {
            now_playing::strip_height(logical_h)
        } else {
            0.0
        };
        let palette = self.palette.palette();
        let ctx = RenderContext {
            width: logical_w,
            height: (logical_h - strip_h).max(1.0),
            clock: ClockTime {
                hour: hour % 24,
                minute: minute % 60,
            },
            palette,
            vu_bands: self.vu_bands,
        };
        render_visualizer(self.visualizer, &mut self.draw_list, &frame, &ctx);
        if let Some(info) = active_now_playing {
            now_playing::draw_horizon_strip(
                &mut self.draw_list,
                info,
                frame.beat,
                &palette,
                logical_w,
                logical_h,
                strip_h,
                self.now_playing_scroll_time,
            );
        }

        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(output)
            | wgpu::CurrentSurfaceTexture::Suboptimal(output) => {
                let view = output
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                self.renderer.render(
                    &self.device,
                    &self.queue,
                    &view,
                    self.surface_config.width,
                    self.surface_config.height,
                    logical_w,
                    logical_h,
                    self.display,
                    step_dt,
                    &self.draw_list,
                );
                self.queue.present(output);
                true
            }
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.surface_config);
                false
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => false,
        }
    }
}

/* ---- Static C-string catalog caches ---- */

fn cstring_cache<T: Copy>(items: &[T], fmt: fn(T) -> String) -> Vec<std::ffi::CString> {
    items
        .iter()
        .map(|&item| std::ffi::CString::new(fmt(item)).expect("catalog strings contain no NUL"))
        .collect()
}

fn cstr_ptr(cache: &[std::ffi::CString], index: u32) -> *const c_char {
    cache
        .get(index as usize)
        .map(|s| s.as_ptr())
        .unwrap_or(ptr::null())
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_visualizer_count() -> u32 {
    VisualizerId::ALL.len() as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_visualizer_code(index: u32) -> *const c_char {
    static CACHE: OnceLock<Vec<std::ffi::CString>> = OnceLock::new();
    let list = CACHE.get_or_init(|| cstring_cache(&VisualizerId::ALL, |v| v.code().to_string()));
    cstr_ptr(list, index)
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_visualizer_name(index: u32) -> *const c_char {
    static CACHE: OnceLock<Vec<std::ffi::CString>> = OnceLock::new();
    let list = CACHE.get_or_init(|| {
        cstring_cache(&VisualizerId::ALL, |v| {
            format!("#{} {}", v.code(), v.display_name())
        })
    });
    cstr_ptr(list, index)
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_visualizer_is_clock(index: u32) -> bool {
    VisualizerId::ALL
        .get(index as usize)
        .is_some_and(|v| v.is_clock())
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_visualizer_all_mask() -> u32 {
    VisualizerId::ALL_MASK
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_visualizer_clocks_mask() -> u32 {
    VisualizerId::CLOCKS_MASK
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_visualizer_audio_only_mask() -> u32 {
    VisualizerId::AUDIO_ONLY_MASK
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_palette_count() -> u32 {
    PaletteId::ALL.len() as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_palette_name(index: u32) -> *const c_char {
    static CACHE: OnceLock<Vec<std::ffi::CString>> = OnceLock::new();
    let list =
        CACHE.get_or_init(|| cstring_cache(&PaletteId::ALL, |p| p.display_name().to_string()));
    cstr_ptr(list, index)
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_palette_all_mask() -> u32 {
    PaletteId::ALL_MASK
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_display_count() -> u32 {
    DisplayMode::ALL.len() as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_display_name(index: u32) -> *const c_char {
    static CACHE: OnceLock<Vec<std::ffi::CString>> = OnceLock::new();
    let list =
        CACHE.get_or_init(|| cstring_cache(&DisplayMode::ALL, |d| d.display_name().to_string()));
    cstr_ptr(list, index)
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_groove_count() -> u32 {
    GrooveKind::ALL.len() as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_groove_name(index: u32) -> *const c_char {
    static CACHE: OnceLock<Vec<std::ffi::CString>> = OnceLock::new();
    let list =
        CACHE.get_or_init(|| cstring_cache(&GrooveKind::ALL, |g| g.display_name().to_string()));
    cstr_ptr(list, index)
}

/* ---- Platform surface constructors ---- */

/// Creates a Taktlicht engine backed by a macOS/iOS `CAMetalLayer*`.
///
/// # Safety
/// `ca_metal_layer` must be a valid non-null `CAMetalLayer*` that outlives the returned engine.
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_create_metal(
    ca_metal_layer: *mut c_void,
    phys_w: u32,
    phys_h: u32,
    scale: f32,
    initial_epoch_secs: f64,
) -> *mut TaktlichtEngine {
    if ca_metal_layer.is_null() {
        return ptr::null_mut();
    }
    let target = wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(ca_metal_layer);
    match TaktlichtEngine::from_surface_target(target, phys_w, phys_h, scale, initial_epoch_secs) {
        Some(engine) => Box::into_raw(Box::new(engine)),
        None => ptr::null_mut(),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_engine_create_metal(
    _ca_metal_layer: *mut c_void,
    _phys_w: u32,
    _phys_h: u32,
    _scale: f32,
    _initial_epoch_secs: f64,
) -> *mut TaktlichtEngine {
    ptr::null_mut()
}

/// Creates a Taktlicht engine backed by an Android `ANativeWindow*`.
///
/// # Safety
/// `a_native_window` must be a valid non-null `ANativeWindow*` that outlives the returned engine.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_create_android_window(
    a_native_window: *mut c_void,
    phys_w: u32,
    phys_h: u32,
    scale: f32,
    initial_epoch_secs: f64,
) -> *mut TaktlichtEngine {
    use raw_window_handle::{
        AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
    };
    let Some(non_null) = std::ptr::NonNull::new(a_native_window) else {
        return ptr::null_mut();
    };
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(RawDisplayHandle::Android(AndroidDisplayHandle::new())),
        raw_window_handle: RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(non_null)),
    };
    match TaktlichtEngine::from_surface_target(target, phys_w, phys_h, scale, initial_epoch_secs) {
        Some(engine) => Box::into_raw(Box::new(engine)),
        None => ptr::null_mut(),
    }
}

#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn taktlicht_engine_create_android_window(
    _a_native_window: *mut c_void,
    _phys_w: u32,
    _phys_h: u32,
    _scale: f32,
    _initial_epoch_secs: f64,
) -> *mut TaktlichtEngine {
    ptr::null_mut()
}

/// Destroys a previously created `TaktlichtEngine`, freeing all GPU resources immediately.
///
/// # Safety
/// `engine` must either be null or a pointer returned by `taktlicht_engine_create_*` not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_destroy(engine: *mut TaktlichtEngine) {
    if !engine.is_null() {
        // SAFETY: Caller transfers ownership of Box-allocated engine back to Rust.
        let _ = unsafe { Box::from_raw(engine) };
    }
}

/// Resizes the engine swapchain and updates display backing scale.
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_resize(
    engine: *mut TaktlichtEngine,
    phys_w: u32,
    phys_h: u32,
    scale: f32,
) {
    // SAFETY: Null-checked exclusive pointer access on caller's render thread.
    if let Some(eng) = unsafe { engine.as_mut() } {
        eng.resize(phys_w, phys_h, scale);
    }
}

/// Selects the active visualizer by catalog index (`0..taktlicht_visualizer_count()`).
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_visualizer(engine: *mut TaktlichtEngine, index: u32) {
    if let Some(eng) = unsafe { engine.as_mut() }
        && let Some(&vis) = VisualizerId::ALL.get(index as usize)
        && eng.visualizer != vis
    {
        eng.visualizer = vis;
        eng.cycle_elapsed = 0.0;
        eng.renderer.reset_trails();
    }
}

/// Selects the active OLED palette by catalog index (`0..taktlicht_palette_count()`).
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_palette(engine: *mut TaktlichtEngine, index: u32) {
    if let Some(eng) = unsafe { engine.as_mut() }
        && let Some(&pal) = PaletteId::ALL.get(index as usize)
        && eng.palette != pal
    {
        eng.palette = pal;
        eng.renderer.reset_trails();
    }
}

/// Selects the active display emulation by catalog index (`0..taktlicht_display_count()`).
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_display(engine: *mut TaktlichtEngine, index: u32) {
    if let Some(eng) = unsafe { engine.as_mut() }
        && let Some(&disp) = DisplayMode::ALL.get(index as usize)
    {
        eng.display = disp;
    }
}

/// Selects the synthetic demo groove by catalog index (`0..taktlicht_groove_count()`).
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_groove(engine: *mut TaktlichtEngine, index: u32) {
    if let Some(eng) = unsafe { engine.as_mut() }
        && let Some(&g) = GrooveKind::ALL.get(index as usize)
    {
        eng.groove = g;
    }
}

/// Toggles synthetic demo mode (`true`) vs. live pushed PCM audio (`false`).
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_demo_mode(
    engine: *mut TaktlichtEngine,
    enabled: bool,
) {
    if let Some(eng) = unsafe { engine.as_mut() } {
        eng.demo_mode = enabled;
    }
}

/// Sets auto-cycle interval in seconds (`0` disables auto-cycling).
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_auto_cycle_secs(
    engine: *mut TaktlichtEngine,
    secs: u64,
) {
    if let Some(eng) = unsafe { engine.as_mut() }
        && eng.auto_cycle_secs != secs
    {
        eng.auto_cycle_secs = secs;
        eng.cycle_elapsed = 0.0;
    }
}

/// Sets auto-cycle interval in minutes (`0` disables auto-cycling).
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_auto_cycle_minutes(
    engine: *mut TaktlichtEngine,
    minutes: u32,
) {
    unsafe { taktlicht_engine_set_auto_cycle_secs(engine, u64::from(minutes) * 60) };
}

/// Enables or disables auto-cycling on probable track change (inter-track silence gap).
/// When enabled, track-change cycling takes precedence over the minute timer.
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_auto_cycle_track_change(
    engine: *mut TaktlichtEngine,
    enabled: bool,
) {
    if let Some(eng) = unsafe { engine.as_mut() } {
        eng.auto_cycle_track_change = enabled;
        eng.cycle_elapsed = 0.0;
    }
}

/// Sets the bitmask of visualizers included when auto-cycling (bit `i` = catalog index `i`).
/// Passing `0` falls back to all 25 visualizers.
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_cycle_mask(engine: *mut TaktlichtEngine, mask: u32) {
    if let Some(eng) = unsafe { engine.as_mut() } {
        eng.cycle_mask = VisualizerId::normalize_mask(mask);
    }
}

/// Enables or disables advancing the color scheme whenever auto-cycling visualizers.
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_cycle_palettes(
    engine: *mut TaktlichtEngine,
    enabled: bool,
) {
    if let Some(eng) = unsafe { engine.as_mut() } {
        eng.cycle_palettes = enabled;
    }
}

/// Sets the bitmask of color schemes included when palette cycling is enabled (bit `i` = palette index `i`).
/// Passing `0` falls back to all 9 color schemes.
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_palette_cycle_mask(
    engine: *mut TaktlichtEngine,
    mask: u32,
) {
    if let Some(eng) = unsafe { engine.as_mut() } {
        eng.palette_cycle_mask = PaletteId::normalize_mask(mask);
    }
}

/// Sets frequency band count for `#00` Vertical Squircle Spectrum VU (`8..=48`).
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_vu_bands(engine: *mut TaktlichtEngine, bands: u32) {
    if let Some(eng) = unsafe { engine.as_mut() } {
        eng.vu_bands = (bands as usize).clamp(8, 48);
    }
}

/// Shows or hides the Horizon Baseline Strip when OS Now Playing metadata is supplied.
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_show_now_playing(
    engine: *mut TaktlichtEngine,
    enabled: bool,
) {
    if let Some(eng) = unsafe { engine.as_mut() } {
        eng.show_now_playing = enabled;
    }
}

/// Updates live OS Now Playing metadata for the Horizon Baseline Strip and exact track-change
/// auto-cycling.
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`. Non-null `title` / `artist` must be
/// NUL-terminated UTF-8 C strings; when `artwork_luma` is non-null and `artwork_luma_len >= 256`,
/// it must point to at least `artwork_luma_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_set_now_playing(
    engine: *mut TaktlichtEngine,
    title: *const c_char,
    artist: *const c_char,
    elapsed_secs: f32,
    duration_secs: f32,
    is_playing: bool,
    artwork_luma: *const u8,
    artwork_luma_len: usize,
) {
    let Some(eng) = (unsafe { engine.as_mut() }) else {
        return;
    };
    let title_str = if title.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(title) }
            .to_string_lossy()
            .into_owned()
    };
    let artist_str = if artist.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(artist) }
            .to_string_lossy()
            .into_owned()
    };
    let luma = if !artwork_luma.is_null() && artwork_luma_len >= ARTWORK_LUMA_LEN {
        let slice = unsafe { std::slice::from_raw_parts(artwork_luma, ARTWORK_LUMA_LEN) };
        let mut arr = [0u8; ARTWORK_LUMA_LEN];
        arr.copy_from_slice(slice);
        Some(arr)
    } else {
        None
    };

    let info = NowPlayingInfo {
        title: title_str,
        artist: artist_str,
        elapsed_secs: elapsed_secs.max(0.0),
        duration_secs: duration_secs.max(0.0),
        is_playing,
        artwork_luma: luma,
    };
    if !info.has_text() {
        eng.now_playing_info = None;
        return;
    }

    let id = (
        info.title.trim().to_string(),
        info.artist.trim().to_string(),
    );
    if let Some(prev) = &eng.last_track_identity
        && *prev != id
    {
        eng.pending_os_track_change = true;
        eng.now_playing_scroll_time = 0.0;
    }
    eng.last_track_identity = Some(id);
    eng.now_playing_info = Some(info);
}

/// Clears any active Now Playing metadata.
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_clear_now_playing(engine: *mut TaktlichtEngine) {
    if let Some(eng) = unsafe { engine.as_mut() } {
        eng.now_playing_info = None;
    }
}

/// Pushes interleaved `f32` PCM samples into the engine's live audio analyzer.
///
/// # Safety
/// `engine` must be null or a valid `TaktlichtEngine*`; when `sample_count > 0`, `samples` must
/// point to at least `sample_count` readable `f32` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_push_pcm(
    engine: *mut TaktlichtEngine,
    samples: *const f32,
    sample_count: usize,
    channels: u32,
    sample_rate: u32,
) {
    if samples.is_null() || sample_count == 0 || channels == 0 {
        return;
    }
    if let Some(eng) = unsafe { engine.as_mut() } {
        // SAFETY: Caller guarantees `samples` points to `sample_count` readable `f32` elements.
        let slice = unsafe { std::slice::from_raw_parts(samples, sample_count) };
        eng.analyzer
            .push_interleaved(slice, channels as usize, sample_rate.max(8_000));
    }
}

/// Steps audio analysis and renders one frame to the attached native GPU surface.
///
/// # Safety
/// `engine` must be null or a valid live `TaktlichtEngine*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn taktlicht_engine_render_frame(
    engine: *mut TaktlichtEngine,
    dt: f32,
    now_epoch_secs: f64,
    hour: u8,
    minute: u8,
) -> bool {
    match unsafe { engine.as_mut() } {
        Some(eng) => eng.render_frame(dt, now_epoch_secs, hour, minute),
        None => false,
    }
}

/// Helper used by tests to verify a C string pointer matches expected UTF-8.
#[cfg(test)]
fn read_cstr(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: Points to static NUL-terminated UTF-8 strings from catalog caches.
    unsafe { std::ffi::CStr::from_ptr(ptr) }
        .to_str()
        .ok()
        .map(ToOwned::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_counts_and_strings_match_core_enums() {
        assert_eq!(taktlicht_visualizer_count(), 25);
        assert_eq!(taktlicht_palette_count(), 9);
        assert_eq!(taktlicht_display_count(), 4);
        assert_eq!(taktlicht_groove_count(), 4);

        assert_eq!(taktlicht_visualizer_all_mask(), VisualizerId::ALL_MASK);
        assert_eq!(taktlicht_visualizer_clocks_mask().count_ones(), 10);
        assert_eq!(taktlicht_visualizer_audio_only_mask().count_ones(), 15);
        assert!(!taktlicht_visualizer_is_clock(0));
        assert!(!taktlicht_visualizer_is_clock(999));

        for i in 0..taktlicht_visualizer_count() {
            let code = read_cstr(taktlicht_visualizer_code(i)).expect("code");
            let name = read_cstr(taktlicht_visualizer_name(i)).expect("name");
            assert!(name.starts_with(&format!("#{code} ")));
        }
        assert!(read_cstr(taktlicht_visualizer_name(999)).is_none());
        assert!(read_cstr(taktlicht_palette_name(0)).is_some());
        assert!(read_cstr(taktlicht_display_name(0)).is_some());
        assert!(read_cstr(taktlicht_groove_name(0)).is_some());
    }

    #[test]
    fn null_engine_pointers_are_handled_safely() {
        unsafe {
            assert!(taktlicht_engine_create_metal(ptr::null_mut(), 100, 100, 2.0, 0.0).is_null());
            taktlicht_engine_resize(ptr::null_mut(), 100, 100, 2.0);
            taktlicht_engine_set_visualizer(ptr::null_mut(), 0);
            taktlicht_engine_set_palette(ptr::null_mut(), 0);
            taktlicht_engine_set_display(ptr::null_mut(), 0);
            taktlicht_engine_set_groove(ptr::null_mut(), 0);
            taktlicht_engine_set_demo_mode(ptr::null_mut(), true);
            taktlicht_engine_set_auto_cycle_secs(ptr::null_mut(), 30);
            taktlicht_engine_set_auto_cycle_minutes(ptr::null_mut(), 5);
            taktlicht_engine_set_auto_cycle_track_change(ptr::null_mut(), true);
            taktlicht_engine_set_cycle_mask(ptr::null_mut(), VisualizerId::CLOCKS_MASK);
            taktlicht_engine_set_cycle_palettes(ptr::null_mut(), true);
            taktlicht_engine_set_palette_cycle_mask(ptr::null_mut(), taktlicht_palette_all_mask());
            taktlicht_engine_set_vu_bands(ptr::null_mut(), 24);
            taktlicht_engine_set_show_now_playing(ptr::null_mut(), true);
            taktlicht_engine_set_now_playing(
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                0.0,
                0.0,
                false,
                ptr::null(),
                0,
            );
            taktlicht_engine_clear_now_playing(ptr::null_mut());
            taktlicht_engine_push_pcm(ptr::null_mut(), ptr::null(), 0, 2, 48_000);
            assert!(!taktlicht_engine_render_frame(
                ptr::null_mut(),
                0.016,
                0.0,
                12,
                0
            ));
            taktlicht_engine_destroy(ptr::null_mut());
        }
    }
}
