//! OLED-friendly `egui` overlay for the desktop runner:
//! 1. 3-second mouse-move keyboard shortcuts HUD in standalone mode (zero GPU cost when hidden).
//! 2. Full Configuration Dialog (standalone shortcut `,` / `O` / `Cmd+,` and Windows `/c` / `--config`).

use crate::config::{AppConfig, AutoCycleMode, MAX_AUTO_CYCLE_MINUTES};
use egui::{Color32, CornerRadius, Margin, RichText, Stroke};
use std::time::{Duration, Instant};
use taktlicht_render::{DisplayMode, PaletteId, VisualizerId};
use winit::event::WindowEvent;
use winit::window::Window;

/// Total duration the keyboard shortcuts HUD stays visible after mouse movement.
pub const SHORTCUT_HUD_DURATION: Duration = Duration::from_secs(3);
/// Smooth fade-out window at the end of `SHORTCUT_HUD_DURATION`.
const SHORTCUT_HUD_FADE_SECS: f32 = 0.45;

/// Actions returned from rendering the overlay back to `TaktlichtApp`.
#[derive(Debug, Default)]
pub struct OverlayActions {
    pub config_changed: bool,
    pub reset_trails: bool,
    pub close_dialog: bool,
    pub exit_app: bool,
}

/// Computes smooth opacity (`0.0..=1.0`) for the 3-second mouse-move shortcuts HUD.
pub fn hud_opacity(remaining: Duration) -> f32 {
    let rem = remaining.as_secs_f32();
    if rem <= 0.0 {
        0.0
    } else if rem >= SHORTCUT_HUD_FADE_SECS {
        1.0
    } else {
        (rem / SHORTCUT_HUD_FADE_SECS).clamp(0.0, 1.0)
    }
}

pub struct DesktopOverlay {
    ctx: egui::Context,
    winit_state: egui_winit::State,
    renderer: egui_wgpu::Renderer,
    hud_visible_until: Option<Instant>,
    pub dialog_open: bool,
    pub config_only_mode: bool,
}

impl DesktopOverlay {
    pub fn new(
        window: &Window,
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        config_only_mode: bool,
    ) -> Self {
        let ctx = egui::Context::default();
        configure_oled_style(&ctx);

        let viewport_id = ctx.viewport_id();
        let winit_state = egui_winit::State::new(
            ctx.clone(),
            viewport_id,
            window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let renderer = egui_wgpu::Renderer::new(
            device,
            surface_format,
            egui_wgpu::RendererOptions::default(),
        );

        Self {
            ctx,
            winit_state,
            renderer,
            hud_visible_until: None,
            dialog_open: config_only_mode,
            config_only_mode,
        }
    }

    pub fn notify_mouse_moved(&mut self, now: Instant) {
        if !self.config_only_mode {
            self.hud_visible_until = Some(now + SHORTCUT_HUD_DURATION);
        }
    }

    pub fn toggle_dialog(&mut self) {
        if self.config_only_mode {
            return;
        }
        self.dialog_open = !self.dialog_open;
        if self.dialog_open {
            self.hud_visible_until = None;
        }
    }

    pub fn hud_remaining(&self, now: Instant) -> Option<Duration> {
        let until = self.hud_visible_until?;
        until.checked_duration_since(now)
    }

    /// Returns `true` only when the shortcuts HUD or Configuration Dialog needs to be drawn.
    /// When `false`, the main render loop performs zero `egui` work and preserves exact `#000000`.
    pub fn is_visible(&self, now: Instant) -> bool {
        self.dialog_open || self.hud_remaining(now).is_some()
    }

    /// Feeds winit events into `egui` when the configuration dialog is open.
    /// Returns `true` if `egui` consumed the event.
    pub fn on_window_event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        if !self.dialog_open {
            return false;
        }
        let resp = self.winit_state.on_window_event(window, event);
        resp.consumed
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        window: &Window,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        phys_w: u32,
        phys_h: u32,
        now: Instant,
        cfg: &mut AppConfig,
        demo_mode: bool,
    ) -> OverlayActions {
        let hud_rem = self.hud_remaining(now);
        if hud_rem.is_none() {
            self.hud_visible_until = None;
        }
        if !self.dialog_open && hud_rem.is_none() {
            return OverlayActions::default();
        }

        let mut actions = OverlayActions::default();
        let raw_input = self.winit_state.take_egui_input(window);
        let mut full_output = self.ctx.run_ui(raw_input, |ui| {
            if self.dialog_open {
                draw_config_dialog(ui, self.config_only_mode, cfg, &mut actions);
            } else if let Some(rem) = hud_rem {
                let alpha = hud_opacity(rem);
                if alpha > 0.01 {
                    draw_shortcuts_hud(ui.ctx(), cfg, demo_mode, alpha);
                }
            }
        });

        self.winit_state
            .handle_platform_output(window, full_output.platform_output);

        let scale = window.scale_factor() as f32;
        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [phys_w.max(1), phys_h.max(1)],
            pixels_per_point: scale.max(0.5),
        };

        let tris = self.ctx.tessellate(full_output.shapes, scale);
        for (id, deltas) in full_output.textures_delta.set.drain() {
            for delta in deltas {
                self.renderer.update_texture(device, queue, id, &delta);
            }
        }

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("taktlicht.overlay"),
        });
        self.renderer
            .update_buffers(device, queue, &mut encoder, &tris, &screen_desc);

        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("taktlicht.overlay.pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut pass = pass.forget_lifetime();
            self.renderer.render(&mut pass, &tris, &screen_desc);
        }

        queue.submit(std::iter::once(encoder.finish()));

        for id in full_output.textures_delta.free.drain() {
            self.renderer.free_texture(&id);
        }

        if actions.close_dialog && !self.config_only_mode {
            self.dialog_open = false;
        }
        actions
    }
}

fn configure_oled_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_rgba_unmultiplied(12, 13, 16, 242);
    visuals.panel_fill = Color32::from_rgba_unmultiplied(10, 11, 14, 246);
    visuals.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(46, 50, 60));
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.selection.bg_fill = Color32::from_rgb(29, 185, 84);
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    ctx.set_visuals(visuals);
}

fn draw_shortcuts_hud(ctx: &egui::Context, cfg: &AppConfig, demo_mode: bool, alpha: f32) {
    let a = |base: u8| ((base as f32) * alpha).round().clamp(0.0, 255.0) as u8;

    let bg = Color32::from_rgba_unmultiplied(10, 11, 14, a(224));
    let border = Color32::from_rgba_unmultiplied(54, 58, 68, a(230));
    let key_bg = Color32::from_rgba_unmultiplied(28, 31, 38, a(240));
    let key_fg = Color32::from_rgba_unmultiplied(238, 242, 248, a(255));
    let label_fg = Color32::from_rgba_unmultiplied(165, 172, 184, a(255));
    let title_fg = Color32::from_rgba_unmultiplied(230, 236, 244, a(255));

    let pal_suffix = if cfg.cycle_palettes_with_visualizer {
        format!(" +Colors({}/9)", cfg.enabled_palette_count())
    } else {
        String::new()
    };
    let cycle_text = match cfg.auto_cycle_mode {
        AutoCycleMode::Off => "Cycle: Off".to_string(),
        AutoCycleMode::Timer => format!(
            "Cycle: {}m ({}/25){}",
            cfg.auto_cycle_minutes,
            cfg.enabled_count(),
            pal_suffix
        ),
        AutoCycleMode::TrackChange => {
            format!("Cycle: Track ({}/25){}", cfg.enabled_count(), pal_suffix)
        }
    };
    let track_text = if cfg.show_now_playing {
        "Track: On"
    } else {
        "Track: Off"
    };
    let status_line = if demo_mode {
        format!(
            "#{} {}  |  {}  |  {}  |  Demo  |  {}  |  {}",
            cfg.visualizer.code(),
            cfg.visualizer.display_name(),
            cfg.palette.display_name(),
            cfg.display.display_name(),
            cycle_text,
            track_text
        )
    } else {
        format!(
            "#{} {}  |  {}  |  {}  |  {}  |  {}",
            cfg.visualizer.code(),
            cfg.visualizer.display_name(),
            cfg.palette.display_name(),
            cfg.display.display_name(),
            cycle_text,
            track_text
        )
    };

    egui::Area::new(egui::Id::unique("taktlicht_shortcuts_hud"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -24.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(bg)
                .stroke(Stroke::new(1.0_f32, border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(&status_line).size(12.0).color(title_fg));
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(10.0, 4.0);
                            for (key, desc) in [
                                ("Left/Right", "Visualizer"),
                                ("C", "Palette"),
                                ("D", "Display"),
                                ("A", "Auto-Cycle"),
                                ("N", "Track Info"),
                                ("F", "Fullscreen"),
                                ("Space", "Pause"),
                                ("O / ,", "Config"),
                                ("Q / Esc", "Quit"),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    egui::Frame::new()
                                        .fill(key_bg)
                                        .stroke(Stroke::new(1.0_f32, border))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(5, 1))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(key)
                                                    .size(11.0)
                                                    .strong()
                                                    .color(key_fg),
                                            );
                                        });
                                    ui.label(RichText::new(desc).size(11.0).color(label_fg));
                                });
                            }
                        });
                    });
                });
        });
}

fn draw_config_dialog(
    ui: &mut egui::Ui,
    config_only_mode: bool,
    cfg: &mut AppConfig,
    actions: &mut OverlayActions,
) {
    let content = |ui: &mut egui::Ui, cfg: &mut AppConfig, actions: &mut OverlayActions| {
        ui.heading("Taktlicht Configuration");
        ui.label(
            RichText::new(
                "Configure visualizers, color scheme, display emulation, audio source, and cycle schedule.",
            )
            .size(12.0)
            .color(Color32::from_rgb(155, 162, 175)),
        );
        ui.add_space(8.0);

        egui::Grid::new("taktlicht_cfg_grid")
            .num_columns(2)
            .spacing([14.0, 8.0])
            .min_col_width(135.0)
            .show(ui, |ui| {
                // Visualizer
                ui.label("Visualizer");
                let cur_vis_label = format!(
                    "#{} {}",
                    cfg.visualizer.code(),
                    cfg.visualizer.display_name()
                );
                egui::ComboBox::from_id_salt("cfg_visualizer")
                    .width(310.0)
                    .selected_text(cur_vis_label)
                    .show_ui(ui, |ui| {
                        for v in VisualizerId::ALL {
                            let label = format!("#{} {}", v.code(), v.display_name());
                            if ui.selectable_value(&mut cfg.visualizer, v, label).changed() {
                                actions.config_changed = true;
                                actions.reset_trails = true;
                            }
                        }
                    });
                ui.end_row();

                // Color Scheme
                ui.label("Color Scheme");
                egui::ComboBox::from_id_salt("cfg_palette")
                    .width(310.0)
                    .selected_text(cfg.palette.display_name())
                    .show_ui(ui, |ui| {
                        for p in PaletteId::ALL {
                            if ui
                                .selectable_value(&mut cfg.palette, p, p.display_name())
                                .changed()
                            {
                                actions.config_changed = true;
                                actions.reset_trails = true;
                            }
                        }
                    });
                ui.end_row();

                // Display Emulation
                ui.label("Display Emulation");
                egui::ComboBox::from_id_salt("cfg_display")
                    .width(310.0)
                    .selected_text(cfg.display.display_name())
                    .show_ui(ui, |ui| {
                        for d in DisplayMode::ALL {
                            if ui
                                .selectable_value(&mut cfg.display, d, d.display_name())
                                .changed()
                            {
                                actions.config_changed = true;
                            }
                        }
                    });
                ui.end_row();

                // #00 VU Bands
                ui.label("#00 VU Bands");
                if ui
                    .add(egui::Slider::new(&mut cfg.vu_bands, 8..=48).suffix(" bands"))
                    .changed()
                {
                    actions.config_changed = true;
                }
                ui.end_row();

                // Auto-Cycle mode (Off / Timer / Track Change)
                ui.label("Auto-Cycle");
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                        for (mode, label) in [
                            (AutoCycleMode::Off, "Off"),
                            (AutoCycleMode::Timer, "Timer"),
                            (AutoCycleMode::TrackChange, "Track Change"),
                        ] {
                            let selected = cfg.auto_cycle_mode == mode;
                            if ui.selectable_label(selected, label).clicked() && !selected {
                                cfg.auto_cycle_mode = mode;
                                match mode {
                                    AutoCycleMode::Off => cfg.auto_cycle_minutes = 0,
                                    AutoCycleMode::Timer => {
                                        if cfg.auto_cycle_minutes == 0 {
                                            cfg.auto_cycle_minutes = 5;
                                        }
                                    }
                                    AutoCycleMode::TrackChange => {}
                                }
                                actions.config_changed = true;
                            }
                        }
                    });
                    match cfg.auto_cycle_mode {
                        AutoCycleMode::Off => {
                            ui.label(
                                RichText::new("Never auto-cycle")
                                    .size(12.0)
                                    .color(Color32::from_rgb(140, 148, 160)),
                            );
                        }
                        AutoCycleMode::Timer => {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                                let mut mins = cfg.auto_cycle_minutes.max(1);
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut mins)
                                            .range(1..=MAX_AUTO_CYCLE_MINUTES)
                                            .suffix(" min"),
                                    )
                                    .changed()
                                {
                                    cfg.auto_cycle_minutes = mins;
                                    actions.config_changed = true;
                                }
                                for (label, preset) in [
                                    ("1m", 1u32),
                                    ("2m", 2),
                                    ("5m", 5),
                                    ("10m", 10),
                                    ("15m", 15),
                                    ("30m", 30),
                                    ("60m", 60),
                                ] {
                                    let selected = cfg.auto_cycle_minutes == preset;
                                    if ui.selectable_label(selected, label).clicked() && !selected {
                                        cfg.auto_cycle_minutes = preset;
                                        actions.config_changed = true;
                                    }
                                }
                            });
                        }
                        AutoCycleMode::TrackChange => {
                            ui.label(
                                RichText::new(
                                    "Cycles on actual track changes when Now Playing is shown, or ~1.2 s silence gaps otherwise",
                                )
                                .size(12.0)
                                .color(Color32::from_rgb(140, 148, 160)),
                            );
                        }
                    }
                });
                ui.end_row();

                // Cycle Color Schemes with Visualizers
                ui.label("Cycle Colors");
                if ui
                    .checkbox(
                        &mut cfg.cycle_palettes_with_visualizer,
                        "Also cycle color schemes when cycling visualizations",
                    )
                    .changed()
                {
                    actions.config_changed = true;
                }
                ui.end_row();

                // Now Playing Horizon Strip
                ui.label("Now Playing");
                if ui
                    .checkbox(
                        &mut cfg.show_now_playing,
                        "Show Horizon Baseline Strip (track info & squircle cover art)",
                    )
                    .changed()
                {
                    actions.config_changed = true;
                    actions.reset_trails = true;
                }
                ui.end_row();
            });

        if cfg.cycle_palettes_with_visualizer {
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                ui.strong(format!(
                    "Color Schemes to Cycle Through ({} / {})",
                    cfg.enabled_palette_count(),
                    PaletteId::ALL.len()
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Current Only").clicked() {
                        cfg.set_palette_cycle_mask(cfg.palette.bit());
                        actions.config_changed = true;
                    }
                    if ui.small_button("All").clicked() {
                        cfg.set_palette_cycle_mask(PaletteId::ALL_MASK);
                        actions.config_changed = true;
                    }
                });
            });
            ui.add_space(3.0);

            egui::Grid::new("taktlicht_cfg_palette_grid")
                .num_columns(3)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    for (idx, p) in PaletteId::ALL.into_iter().enumerate() {
                        let mut checked = cfg.is_palette_enabled(p);
                        let swatch = p.palette().low;
                        let dot_color = Color32::from_rgb(
                            (swatch[0] * 255.0).round() as u8,
                            (swatch[1] * 255.0).round() as u8,
                            (swatch[2] * 255.0).round() as u8,
                        );
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if ui.checkbox(&mut checked, "").changed() {
                                cfg.set_palette_enabled(p, checked);
                                actions.config_changed = true;
                            }
                            let (swatch_rect, _) =
                                ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                            ui.painter()
                                .circle_filled(swatch_rect.center(), 4.0, dot_color);
                            if ui
                                .selectable_label(false, RichText::new(p.display_name()).size(12.0))
                                .clicked()
                            {
                                cfg.set_palette_enabled(p, !checked);
                                actions.config_changed = true;
                            }
                        });
                        if (idx + 1) % 3 == 0 {
                            ui.end_row();
                        }
                    }
                });
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        // Visualizer Cycle Selection
        ui.horizontal(|ui| {
            ui.strong(format!(
                "Visualizers to Cycle Through ({} / {})",
                cfg.enabled_count(),
                VisualizerId::ALL.len()
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Current Only").clicked() {
                    cfg.set_cycle_mask(cfg.visualizer.bit());
                    actions.config_changed = true;
                }
                if ui.small_button("Audio Only").clicked() {
                    cfg.set_cycle_mask(VisualizerId::AUDIO_ONLY_MASK);
                    actions.config_changed = true;
                }
                if ui.small_button("Clocks Only").clicked() {
                    cfg.set_cycle_mask(VisualizerId::CLOCKS_MASK);
                    actions.config_changed = true;
                }
                if ui.small_button("All").clicked() {
                    cfg.set_cycle_mask(VisualizerId::ALL_MASK);
                    actions.config_changed = true;
                }
            });
        });
        ui.add_space(4.0);

        let categories = [
            "Core & Spectrum",
            "Scrolling VU",
            "Beat & Motion",
            "Clock Visualizations",
        ];
        egui::ScrollArea::vertical()
            .max_height(if cfg.cycle_palettes_with_visualizer {
                148.0
            } else {
                215.0
            })
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for cat in categories {
                    ui.label(
                        RichText::new(cat)
                            .size(11.5)
                            .strong()
                            .color(Color32::from_rgb(138, 196, 156)),
                    );
                    for v in VisualizerId::ALL
                        .into_iter()
                        .filter(|v| v.category() == cat)
                    {
                        let mut checked = cfg.is_visualizer_enabled(v);
                        let label = format!("#{} {}", v.code(), v.display_name());
                        if ui.checkbox(&mut checked, label).changed() {
                            cfg.set_visualizer_enabled(v, checked);
                            actions.config_changed = true;
                        }
                    }
                    ui.add_space(4.0);
                }
            });

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            if !config_only_mode {
                ui.label(
                    RichText::new("Changes apply live and save automatically. Press O, comma, or Esc to close.")
                        .size(11.0)
                        .color(Color32::from_rgb(140, 148, 160)),
                );
            } else {
                ui.label(
                    RichText::new("Settings are saved to config.toml and used by Taktlicht & Screen Saver.")
                        .size(11.0)
                        .color(Color32::from_rgb(140, 148, 160)),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let btn_label = if config_only_mode {
                    "Save & Close"
                } else {
                    "Done"
                };
                if ui.button(btn_label).clicked() {
                    actions.config_changed = true;
                    if config_only_mode {
                        actions.exit_app = true;
                    } else {
                        actions.close_dialog = true;
                    }
                }
            });
        });
    };

    if config_only_mode {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(10, 11, 14))
                    .inner_margin(Margin::same(18)),
            )
            .show(ui, |ui| {
                content(ui, cfg, actions);
            });
    } else {
        let dialog_h = if cfg.cycle_palettes_with_visualizer {
            585.0
        } else {
            520.0
        };
        egui::Window::new("Taktlicht Settings")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size(egui::vec2(530.0, dialog_h))
            .show(ui.ctx(), |ui| {
                content(ui, cfg, actions);
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_hud_stays_visible_for_three_seconds_and_fades_smoothly() {
        assert_eq!(SHORTCUT_HUD_DURATION, Duration::from_secs(3));
        assert_eq!(hud_opacity(Duration::from_secs(3)), 1.0);
        assert_eq!(hud_opacity(Duration::from_millis(600)), 1.0);
        let mid = hud_opacity(Duration::from_millis(225));
        assert!(mid > 0.3 && mid < 0.7, "expected mid-fade alpha, got {mid}");
        assert_eq!(hud_opacity(Duration::ZERO), 0.0);
    }

    #[test]
    fn overlay_context_embeds_default_fonts_for_readable_keyboard_hints() {
        // Guard against missing `egui/default_fonts` (which renders all UI text as tofu rectangles).
        let defs = egui::FontDefinitions::default();
        assert!(
            !defs.font_data.is_empty(),
            "egui::FontDefinitions::default() has no embedded font data — UI text would render as rectangles"
        );
        assert!(
            !defs
                .families
                .get(&egui::FontFamily::Proportional)
                .map(Vec::is_empty)
                .unwrap_or(true),
            "Proportional font family must have at least one loaded font"
        );

        let ctx = egui::Context::default();
        configure_oled_style(&ctx);
        let cfg = AppConfig::default();

        let mut lit_font_pixels = 0usize;
        let mut unique_glyph_uvs = std::collections::HashSet::new();

        // Run 2 frames so egui::Area completes initial sizing and emits all HUD glyph triangles.
        for _ in 0..2 {
            let raw_input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 720.0),
                )),
                ..Default::default()
            };
            let mut full_output = ctx.run_ui(raw_input, |ui| {
                draw_shortcuts_hud(ui.ctx(), &cfg, false, 1.0);
            });
            let tris = ctx.tessellate(full_output.shapes, 2.0);

            for clipped in &tris {
                if let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive {
                    for &[i0, i1, i2] in mesh.indices.as_chunks::<3>().0 {
                        let v0 = mesh.vertices[i0 as usize];
                        let v1 = mesh.vertices[i1 as usize];
                        let v2 = mesh.vertices[i2 as usize];
                        let u_min = v0.uv.x.min(v1.uv.x).min(v2.uv.x);
                        let u_max = v0.uv.x.max(v1.uv.x).max(v2.uv.x);
                        let v_min = v0.uv.y.min(v1.uv.y).min(v2.uv.y);
                        let v_max = v0.uv.y.max(v1.uv.y).max(v2.uv.y);
                        // Skip untextured solid-color triangles (all UVs at white pixel)
                        if (u_max - u_min) > 1e-4 && (v_max - v_min) > 1e-4 {
                            unique_glyph_uvs.insert((
                                (u_min * 10_000.0).round() as i32,
                                (v_min * 10_000.0).round() as i32,
                                (u_max * 10_000.0).round() as i32,
                                (v_max * 10_000.0).round() as i32,
                            ));
                        }
                    }
                }
            }

            for (id, deltas) in full_output.textures_delta.set.drain() {
                if id == egui::TextureId::Managed(0) {
                    for delta in deltas {
                        let egui::ImageData::Color(img) = &delta.image;
                        lit_font_pixels += img.pixels().iter().filter(|p| p.a() > 64).count();
                    }
                }
            }
            full_output.textures_delta.free.clear();
        }

        assert!(
            unique_glyph_uvs.len() >= 20,
            "expected >= 20 distinct glyph UV rects in keyboard hints HUD, got {} (missing font / tofu rectangles?)",
            unique_glyph_uvs.len()
        );
        assert!(
            lit_font_pixels > 500,
            "expected rasterized glyph pixels in egui font atlas, got {lit_font_pixels}"
        );
    }
}
