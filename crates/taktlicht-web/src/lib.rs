//! WebAssembly (`wasm32-unknown-unknown`) GPU + DSP bridge for the Taktlicht Web app.
//!
//! Runs the exact `taktlicht-dsp` audio analyzer and `taktlicht-render` `wgpu` engine
//! (WebGPU with automatic WebGL2 fallback) directly on an HTML `<canvas>`, fed by
//! Web Audio API `AudioWorklet` stereo PCM from either the device microphone, browser
//! system/tab audio capture (`getDisplayMedia`), or the built-in 4-groove demo synth.
//!
//! 100% safe Rust (`unsafe_code = "deny"`).

use std::fmt::Write as _;
use taktlicht_dsp::{AnalysisFrame, Analyzer, GrooveKind};
use taktlicht_render::{
    ClockTime, DisplayMode, DrawList, PaletteId, RenderContext, Rgba, VisualizerId,
    render_visualizer,
};

#[cfg(target_arch = "wasm32")]
use taktlicht_render::GpuRenderer;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// Pure-Rust state machine for the web engine (target-independent for headless unit tests).
pub struct WebState {
    analyzer: Analyzer,
    draw_list: DrawList,
    last_frame: AnalysisFrame,

    visualizer: VisualizerId,
    palette: PaletteId,
    display: DisplayMode,
    groove: GrooveKind,
    demo_mode: bool,
    paused: bool,
    vu_bands: usize,

    auto_cycle_secs: u64,
    auto_cycle_track_change: bool,
    cycle_mask: u32,
    cycle_palettes: bool,
    palette_cycle_mask: u32,
    cycle_elapsed: f32,
}

impl WebState {
    pub fn new(sample_rate: u32, initial_epoch_secs: f64) -> Self {
        Self {
            analyzer: Analyzer::new(sample_rate.max(8_000), initial_epoch_secs),
            draw_list: DrawList::with_capacity(2048),
            last_frame: AnalysisFrame::silent(),
            visualizer: VisualizerId::default(),
            palette: PaletteId::default(),
            display: DisplayMode::default(),
            groove: GrooveKind::default(),
            demo_mode: true,
            paused: false,
            vu_bands: 24,
            auto_cycle_secs: 0,
            auto_cycle_track_change: false,
            cycle_mask: VisualizerId::ALL_MASK,
            cycle_palettes: false,
            palette_cycle_mask: PaletteId::ALL_MASK,
            cycle_elapsed: 0.0,
        }
    }

    pub fn push_pcm(&mut self, samples: &[f32], channels: usize, sample_rate: u32) {
        if samples.is_empty() || channels == 0 || sample_rate == 0 {
            return;
        }
        self.analyzer
            .push_interleaved(samples, channels, sample_rate);
    }

    pub fn visualizer(&self) -> VisualizerId {
        self.visualizer
    }

    pub fn palette(&self) -> PaletteId {
        self.palette
    }

    pub fn display(&self) -> DisplayMode {
        self.display
    }

    pub fn groove(&self) -> GrooveKind {
        self.groove
    }

    pub fn demo_mode(&self) -> bool {
        self.demo_mode
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn vu_bands(&self) -> usize {
        self.vu_bands
    }

    pub fn set_visualizer(&mut self, code: &str) -> bool {
        let Ok(id) = code.parse::<VisualizerId>() else {
            return false;
        };
        let changed = id != self.visualizer;
        self.visualizer = id;
        self.cycle_elapsed = 0.0;
        changed
    }

    pub fn next_visualizer(&mut self) -> bool {
        let next = self.visualizer.next_in_mask(self.cycle_mask);
        let changed = next != self.visualizer;
        self.visualizer = next;
        self.cycle_elapsed = 0.0;
        changed
    }

    pub fn prev_visualizer(&mut self) -> bool {
        let prev = self.visualizer.prev_in_mask(self.cycle_mask);
        let changed = prev != self.visualizer;
        self.visualizer = prev;
        self.cycle_elapsed = 0.0;
        changed
    }

    pub fn set_palette(&mut self, id: &str) -> bool {
        let Ok(pal) = id.parse::<PaletteId>() else {
            return false;
        };
        self.palette = pal;
        true
    }

    pub fn next_palette(&mut self) {
        self.palette = self.palette.next_in_mask(self.palette_cycle_mask);
    }

    pub fn prev_palette(&mut self) {
        self.palette = self.palette.prev_in_mask(self.palette_cycle_mask);
    }

    pub fn set_display(&mut self, id: &str) -> bool {
        let Ok(mode) = id.parse::<DisplayMode>() else {
            return false;
        };
        self.display = mode;
        true
    }

    pub fn next_display(&mut self) {
        self.display = self.display.next();
    }

    pub fn set_groove(&mut self, id: &str) -> bool {
        let Ok(g) = id.parse::<GrooveKind>() else {
            return false;
        };
        self.groove = g;
        true
    }

    pub fn next_groove(&mut self) {
        self.groove = self.groove.next();
    }

    pub fn set_demo_mode(&mut self, enabled: bool) {
        self.demo_mode = enabled;
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn set_vu_bands(&mut self, bands: usize) {
        self.vu_bands = bands.clamp(8, 48);
    }

    pub fn set_auto_cycle_secs(&mut self, secs: u64) {
        self.auto_cycle_secs = secs;
        self.cycle_elapsed = 0.0;
    }

    pub fn set_auto_cycle_track_change(&mut self, enabled: bool) {
        self.auto_cycle_track_change = enabled;
        self.cycle_elapsed = 0.0;
    }

    pub fn set_cycle_mask(&mut self, mask: u32) {
        self.cycle_mask = VisualizerId::normalize_mask(mask);
    }

    pub fn set_cycle_palettes(&mut self, enabled: bool) {
        self.cycle_palettes = enabled;
    }

    pub fn set_palette_cycle_mask(&mut self, mask: u32) {
        self.palette_cycle_mask = PaletteId::normalize_mask(mask);
    }

    fn advance_auto_cycle(&mut self) -> bool {
        self.cycle_elapsed = 0.0;
        let next_vis = self.visualizer.next_in_mask(self.cycle_mask);
        let vis_changed = next_vis != self.visualizer;
        if vis_changed {
            self.visualizer = next_vis;
        }
        if self.cycle_palettes {
            self.palette = self.palette.next_in_mask(self.palette_cycle_mask);
        }
        vis_changed
    }

    /// Advances DSP analysis & auto-cycle state and builds the current frame's `DrawList`.
    /// Returns `true` if the active visualizer changed on this frame (so trails should reset).
    pub fn step_and_build(
        &mut self,
        dt: f32,
        now_epoch_secs: f64,
        hour: u8,
        minute: u8,
        logical_w: f32,
        logical_h: f32,
    ) -> bool {
        let step_dt = dt.clamp(0.0, 0.05);
        let mut vis_changed = false;

        if !self.paused {
            if !self.auto_cycle_track_change && self.auto_cycle_secs > 0 {
                self.cycle_elapsed += step_dt;
                if self.cycle_elapsed >= self.auto_cycle_secs as f32 {
                    vis_changed = self.advance_auto_cycle();
                }
            }

            let frame = if self.demo_mode {
                self.analyzer
                    .step_demo(step_dt, now_epoch_secs, self.groove)
            } else {
                self.analyzer.step_live(step_dt, now_epoch_secs)
            };

            if self.auto_cycle_track_change && !self.demo_mode && frame.track_changed {
                vis_changed |= self.advance_auto_cycle();
            }

            self.last_frame = frame;
        }

        let ctx = RenderContext {
            width: logical_w.max(1.0),
            height: logical_h.max(1.0),
            clock: ClockTime {
                hour: hour % 24,
                minute: minute % 60,
            },
            palette: self.palette.palette(),
            vu_bands: self.vu_bands,
        };

        render_visualizer(self.visualizer, &mut self.draw_list, &self.last_frame, &ctx);

        vis_changed
    }

    pub fn draw_list(&self) -> &DrawList {
        &self.draw_list
    }

    /// Serializes the active engine state as a compact JSON object for UI synchronization.
    pub fn state_json(&self) -> String {
        format!(
            concat!(
                "{{\"visualizer\":\"{}\",\"visualizerName\":\"{}\",\"visualizerCategory\":\"{}\",",
                "\"palette\":\"{}\",\"paletteName\":\"{}\",",
                "\"display\":\"{}\",\"displayName\":\"{}\",",
                "\"groove\":\"{}\",\"grooveName\":\"{}\",",
                "\"demoMode\":{},\"paused\":{},\"vuBands\":{},",
                "\"autoCycleSecs\":{},\"autoCycleTrackChange\":{},",
                "\"cycleMask\":{},\"cyclePalettes\":{},\"paletteCycleMask\":{},",
                "\"rms\":{:.4},\"beat\":{:.4}}}"
            ),
            self.visualizer.code(),
            escape_json(self.visualizer.display_name()),
            escape_json(self.visualizer.category()),
            self.palette.as_str(),
            escape_json(self.palette.display_name()),
            self.display.as_str(),
            escape_json(self.display.display_name()),
            self.groove.as_str(),
            escape_json(self.groove.display_name()),
            self.demo_mode,
            self.paused,
            self.vu_bands,
            self.auto_cycle_secs,
            self.auto_cycle_track_change,
            self.cycle_mask,
            self.cycle_palettes,
            self.palette_cycle_mask,
            self.last_frame.rms,
            self.last_frame.beat,
        )
    }
}

fn rgba_to_hex(c: Rgba) -> String {
    let r = (c[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Returns a JSON catalog of all 25 visualizers, 9 color schemes (with hex swatches),
/// 4 display modes, and 4 built-in demo grooves.
pub fn catalog_json() -> String {
    let mut out = String::with_capacity(4096);
    out.push_str("{\"visualizers\":[");
    for (i, &vis) in VisualizerId::ALL.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"code\":\"{}\",\"name\":\"{}\",\"category\":\"{}\",\"isClock\":{},\"bit\":{}}}",
            vis.code(),
            escape_json(vis.display_name()),
            escape_json(vis.category()),
            vis.is_clock(),
            vis.bit()
        );
    }

    out.push_str("],\"palettes\":[");
    for (i, &pal) in PaletteId::ALL.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let p = pal.palette();
        let _ = write!(
            out,
            "{{\"id\":\"{}\",\"name\":\"{}\",\"bit\":{},\"low\":\"{}\",\"mid\":\"{}\",\"high\":\"{}\",\"secondary\":\"{}\",\"ink\":\"{}\"}}",
            pal.as_str(),
            escape_json(pal.display_name()),
            pal.bit(),
            rgba_to_hex(p.low),
            rgba_to_hex(p.mid),
            rgba_to_hex(p.high),
            rgba_to_hex(p.secondary),
            rgba_to_hex(p.ink),
        );
    }

    out.push_str("],\"displays\":[");
    for (i, &mode) in DisplayMode::ALL.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"id\":\"{}\",\"name\":\"{}\"}}",
            mode.as_str(),
            escape_json(mode.display_name()),
        );
    }

    out.push_str("],\"grooves\":[");
    for (i, &groove) in GrooveKind::ALL.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"id\":\"{}\",\"name\":\"{}\"}}",
            groove.as_str(),
            escape_json(groove.display_name()),
        );
    }

    let _ = write!(
        out,
        "],\"masks\":{{\"all\":{},\"clocks\":{},\"audioOnly\":{},\"allPalettes\":{}}}}}",
        VisualizerId::ALL_MASK,
        VisualizerId::CLOCKS_MASK,
        VisualizerId::AUDIO_ONLY_MASK,
        PaletteId::ALL_MASK,
    );
    out
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn taktlicht_catalog_json() -> String {
    catalog_json()
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub struct WebTaktlichtEngine {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_config: wgpu::SurfaceConfiguration,
    renderer: GpuRenderer,
    state: WebState,
    scale: f32,
    backend_name: String,
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl WebTaktlichtEngine {
    /// Initializes `wgpu` (WebGPU with automatic WebGL2 fallback) on the given `<canvas>`.
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        phys_w: u32,
        phys_h: u32,
        scale: f32,
        initial_epoch_secs: f64,
    ) -> Result<WebTaktlichtEngine, JsValue> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL;
        let instance = wgpu::Instance::new(desc);

        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| JsValue::from_str(&format!("create_surface failed: {e}")))?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| JsValue::from_str(&format!("request_adapter failed: {e}")))?;

        let backend_name = match adapter.get_info().backend {
            wgpu::Backend::BrowserWebGpu => "WebGPU".to_string(),
            wgpu::Backend::Gl => "WebGL2".to_string(),
            other => format!("{other:?}"),
        };

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("taktlicht.web.device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await
            .map_err(|e| JsValue::from_str(&format!("request_device failed: {e}")))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| JsValue::from_str("surface reported no supported texture formats"))?;
        let alpha_mode = caps
            .alpha_modes
            .first()
            .copied()
            .ok_or_else(|| JsValue::from_str("surface reported no supported alpha modes"))?;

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

        Ok(Self {
            surface,
            device,
            queue,
            surface_config,
            renderer,
            state: WebState::new(48_000, initial_epoch_secs),
            scale: scale.clamp(0.5, 6.0),
            backend_name,
        })
    }

    pub fn backend_name(&self) -> String {
        self.backend_name.clone()
    }

    pub fn resize(&mut self, phys_w: u32, phys_h: u32, scale: f32) {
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

    pub fn push_pcm(&mut self, samples: &[f32], channels: u32, sample_rate: u32) {
        self.state.push_pcm(samples, channels as usize, sample_rate);
    }

    pub fn set_visualizer(&mut self, code: &str) {
        if self.state.set_visualizer(code) {
            self.renderer.reset_trails();
        }
    }

    pub fn next_visualizer(&mut self) {
        if self.state.next_visualizer() {
            self.renderer.reset_trails();
        }
    }

    pub fn prev_visualizer(&mut self) {
        if self.state.prev_visualizer() {
            self.renderer.reset_trails();
        }
    }

    pub fn set_palette(&mut self, id: &str) {
        let _ = self.state.set_palette(id);
    }

    pub fn next_palette(&mut self) {
        self.state.next_palette();
    }

    pub fn prev_palette(&mut self) {
        self.state.prev_palette();
    }

    pub fn set_display(&mut self, id: &str) {
        let _ = self.state.set_display(id);
    }

    pub fn next_display(&mut self) {
        self.state.next_display();
    }

    pub fn set_groove(&mut self, id: &str) {
        let _ = self.state.set_groove(id);
    }

    pub fn next_groove(&mut self) {
        self.state.next_groove();
    }

    pub fn set_demo_mode(&mut self, enabled: bool) {
        self.state.set_demo_mode(enabled);
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.state.set_paused(paused);
    }

    pub fn set_vu_bands(&mut self, bands: u32) {
        self.state.set_vu_bands(bands as usize);
    }

    pub fn set_auto_cycle_secs(&mut self, secs: u32) {
        self.state.set_auto_cycle_secs(u64::from(secs));
    }

    pub fn set_auto_cycle_track_change(&mut self, enabled: bool) {
        self.state.set_auto_cycle_track_change(enabled);
    }

    pub fn set_cycle_mask(&mut self, mask: u32) {
        self.state.set_cycle_mask(mask);
    }

    pub fn set_cycle_palettes(&mut self, enabled: bool) {
        self.state.set_cycle_palettes(enabled);
    }

    pub fn set_palette_cycle_mask(&mut self, mask: u32) {
        self.state.set_palette_cycle_mask(mask);
    }

    pub fn state_json(&self) -> String {
        self.state.state_json()
    }

    /// Renders one frame onto the canvas. Returns `true` if the active visualizer auto-cycled.
    pub fn render_frame(&mut self, dt: f32, now_epoch_secs: f64, hour: u8, minute: u8) -> bool {
        let phys_w = self.surface_config.width;
        let phys_h = self.surface_config.height;
        let logical_w = (phys_w as f32 / self.scale).max(1.0);
        let logical_h = (phys_h as f32 / self.scale).max(1.0);

        let vis_changed =
            self.state
                .step_and_build(dt, now_epoch_secs, hour, minute, logical_w, logical_h);
        if vis_changed {
            self.renderer.reset_trails();
        }

        let output = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex)
            | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => tex,
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.surface_config);
                return vis_changed;
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => return vis_changed,
        };

        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.renderer.render(
            &self.device,
            &self.queue,
            &view,
            phys_w,
            phys_h,
            logical_w,
            logical_h,
            self.state.display(),
            dt,
            self.state.draw_list(),
        );
        self.queue.present(output);
        vis_changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_json_contains_all_visualizers_palettes_displays_and_grooves() {
        let json = catalog_json();
        assert!(json.starts_with("{\"visualizers\":["));
        assert!(json.ends_with('}'));
        for vis in VisualizerId::ALL {
            assert!(
                json.contains(&format!("\"code\":\"{}\"", vis.code())),
                "missing visualizer {}",
                vis.code()
            );
        }
        for pal in PaletteId::ALL {
            assert!(
                json.contains(&format!("\"id\":\"{}\"", pal.as_str())),
                "missing palette {}",
                pal.as_str()
            );
        }
        for mode in DisplayMode::ALL {
            assert!(
                json.contains(&format!("\"id\":\"{}\"", mode.as_str())),
                "missing display {}",
                mode.as_str()
            );
        }
        for groove in GrooveKind::ALL {
            assert!(
                json.contains(&format!("\"id\":\"{}\"", groove.as_str())),
                "missing groove {}",
                groove.as_str()
            );
        }
    }

    #[test]
    fn web_state_steps_demo_and_live_pcm_and_auto_cycles() {
        let mut state = WebState::new(48_000, 1_700_000_000.0);
        state.set_cycle_mask(
            VisualizerId::V00VerticalSquircleVu.bit() | VisualizerId::V47AnalogBraunBeatClock.bit(),
        );
        state.set_auto_cycle_secs(1);

        // Step 1.05s in demo mode -> should auto-cycle from #00 to #47
        let mut cycled = false;
        for _ in 0..25 {
            cycled |= state.step_and_build(0.05, 1_700_000_001.0, 14, 30, 1280.0, 720.0);
        }
        assert!(cycled);
        assert_eq!(state.visualizer(), VisualizerId::V47AnalogBraunBeatClock);
        assert!(!state.draw_list().is_empty());

        // Switch to live mode and push stereo sine PCM
        state.set_demo_mode(false);
        let pcm: Vec<f32> = (0..4096).map(|i| ((i as f32) * 0.05).sin() * 0.5).collect();
        state.push_pcm(&pcm, 2, 48_000);
        state.step_and_build(1.0 / 60.0, 1_700_000_002.0, 14, 30, 1280.0, 720.0);
        assert!(state.state_json().contains("\"demoMode\":false"));
    }
}
