/* Taktlicht C-ABI Engine Header (Phase 2 native screensaver bridge)
 *
 * Wraps taktlicht-dsp (FFT, tempo-locked beat detection, physics) and taktlicht-render
 * (all 25 visualizers, 9 OLED palettes, 4 display emulations, embedded Inter Display clocks,
 * wgpu Metal/Vulkan/DX12/GLES3 renderer) for Swift (macOS .appex), Kotlin/JNI (Android
 * DreamService), and C/C++ shells.
 */

#ifndef TAKTLICHT_H
#define TAKTLICHT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct TaktlichtEngine TaktlichtEngine;

/* ---- Catalog Introspection (static UTF-8 NUL-terminated strings; never free) ---- */

uint32_t taktlicht_visualizer_count(void);
const char *taktlicht_visualizer_code(uint32_t index);
const char *taktlicht_visualizer_name(uint32_t index);
bool taktlicht_visualizer_is_clock(uint32_t index);
uint32_t taktlicht_visualizer_all_mask(void);
uint32_t taktlicht_visualizer_clocks_mask(void);
uint32_t taktlicht_visualizer_audio_only_mask(void);

uint32_t taktlicht_palette_count(void);
const char *taktlicht_palette_name(uint32_t index);
uint32_t taktlicht_palette_all_mask(void);

uint32_t taktlicht_display_count(void);
const char *taktlicht_display_name(uint32_t index);

uint32_t taktlicht_groove_count(void);
const char *taktlicht_groove_name(uint32_t index);

/* ---- Engine Lifecycle ---- */

/**
 * Creates a GPU-backed Taktlicht engine attached to a macOS/iOS `CAMetalLayer*`.
 * Returns NULL if Metal/wgpu initialization fails.
 */
TaktlichtEngine *taktlicht_engine_create_metal(
    void *ca_metal_layer,
    uint32_t phys_w,
    uint32_t phys_h,
    float scale,
    double initial_epoch_secs
);

/**
 * Creates a GPU-backed Taktlicht engine attached to an Android `ANativeWindow*`.
 * Available on Android targets (`aarch64-linux-android`, etc.).
 */
TaktlichtEngine *taktlicht_engine_create_android_window(
    void *a_native_window,
    uint32_t phys_w,
    uint32_t phys_h,
    float scale,
    double initial_epoch_secs
);

/** Destroys the engine and immediately releases all GPU textures and swapchain resources. */
void taktlicht_engine_destroy(TaktlichtEngine *engine);

/** Updates the GPU swapchain and logical viewport after window/screen resize or backing-scale change. */
void taktlicht_engine_resize(
    TaktlichtEngine *engine,
    uint32_t phys_w,
    uint32_t phys_h,
    float scale
);

/* ---- Configuration ---- */

void taktlicht_engine_set_visualizer(TaktlichtEngine *engine, uint32_t index);
void taktlicht_engine_set_palette(TaktlichtEngine *engine, uint32_t index);
void taktlicht_engine_set_display(TaktlichtEngine *engine, uint32_t index);
void taktlicht_engine_set_groove(TaktlichtEngine *engine, uint32_t index);
void taktlicht_engine_set_demo_mode(TaktlichtEngine *engine, bool enabled);
void taktlicht_engine_set_auto_cycle_secs(TaktlichtEngine *engine, uint64_t secs);
void taktlicht_engine_set_auto_cycle_minutes(TaktlichtEngine *engine, uint32_t minutes);
void taktlicht_engine_set_auto_cycle_track_change(TaktlichtEngine *engine, bool enabled);
void taktlicht_engine_set_cycle_mask(TaktlichtEngine *engine, uint32_t mask);
void taktlicht_engine_set_cycle_palettes(TaktlichtEngine *engine, bool enabled);
void taktlicht_engine_set_palette_cycle_mask(TaktlichtEngine *engine, uint32_t mask);
void taktlicht_engine_set_vu_bands(TaktlichtEngine *engine, uint32_t bands);
void taktlicht_engine_set_show_now_playing(TaktlichtEngine *engine, bool enabled);

/**
 * Updates live OS Now Playing metadata for the Horizon Baseline Strip and exact track-change
 * auto-cycling. `artwork_luma` may be NULL or point to 256 row-major 16x16 luminance bytes.
 */
void taktlicht_engine_set_now_playing(
    TaktlichtEngine *engine,
    const char *title,
    const char *artist,
    float elapsed_secs,
    float duration_secs,
    bool is_playing,
    const uint8_t *artwork_luma,
    size_t artwork_luma_len
);

/** Clears any active Now Playing metadata (hides the Horizon Baseline Strip). */
void taktlicht_engine_clear_now_playing(TaktlichtEngine *engine);

/* ---- Audio Ingestion & Frame Rendering ---- */

/**
 * Pushes interleaved `f32` PCM samples (`-1.0..=1.0`) into the live audio analyzer.
 * `sample_count` is the total number of floats (`frames * channels`).
 */
void taktlicht_engine_push_pcm(
    TaktlichtEngine *engine,
    const float *samples,
    size_t sample_count,
    uint32_t channels,
    uint32_t sample_rate
);

/**
 * Advances audio analysis / demo groove by `dt` seconds and renders one frame to the attached surface.
 * Returns `true` on success, `false` if the frame was skipped (e.g. minimized/transient surface loss).
 */
bool taktlicht_engine_render_frame(
    TaktlichtEngine *engine,
    float dt,
    double now_epoch_secs,
    uint8_t hour,
    uint8_t minute
);

#ifdef __cplusplus
}
#endif

#endif /* TAKTLICHT_H */
