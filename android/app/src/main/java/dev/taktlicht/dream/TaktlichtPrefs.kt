package dev.taktlicht.dream

import android.content.Context

/**
 * Persistent preferences shared between the standalone `TaktlichtActivity` app,
 * `TaktlichtSettingsActivity`, and `TaktlichtDreamService` screensaver.
 */
data class TaktlichtConfig(
    val visualizer: Int = 0,
    val palette: Int = 0,
    val display: Int = 0,
    val groove: Int = 0,
    val vuBands: Int = 24,
    /** 0 = Device Audio (System Playback), 1 = Microphone (Room Audio), 2 = Demo Groove Only. */
    val audioSource: Int = TaktlichtPrefs.AUDIO_DEVICE,
    /** When true, falls back to Demo Groove after 1.5s of silence; when false, stays OLED black / clock-only. */
    val demoFallbackOnSilence: Boolean = true,
    /** Auto-cycle mode: 0 = Off, 1 = Every N minutes, 2 = On Track Change (detected silence gap). */
    val autoCycleMode: Int = TaktlichtPrefs.CYCLE_OFF,
    /** Auto-cycle interval in minutes (used when `autoCycleMode == CYCLE_TIMER`). */
    val autoCycleMinutes: Int = 5,
    /** Bitmask of enabled visualizers for cycling (bit `i` = catalog index `i`). */
    val cycleMask: Int = 0x01FF_FFFF,
    /** When true, auto-cycling a visualizer also advances the active color scheme. */
    val cyclePalettes: Boolean = false,
    /** Bitmask of enabled color schemes for palette cycling (bit `i` = palette index `i`). */
    val paletteCycleMask: Int = 0x01FF,
    /** Show the Horizon Baseline Strip with live OS track metadata & 16x16 squircle cover art. */
    val showNowPlaying: Boolean = true,
    /** Keep Taktlicht visible over the lock screen (`setShowWhenLocked`) without unlocking. */
    val showWhenLocked: Boolean = true,
    /** Manual input gain trim in dB (`-6..+30 dB`). */
    val inputGainDb: Int = 0,
    /** Music-safe auto-leveler (slow release + noise-floor gate + tanh soft-limiter). */
    val autoLevelAudio: Boolean = true,
) {
    val forceDemo: Boolean
        get() = audioSource == TaktlichtPrefs.AUDIO_DEMO

    val effectiveAutoCycleMinutes: Int
        get() = if (autoCycleMode == TaktlichtPrefs.CYCLE_TIMER) autoCycleMinutes.coerceIn(1, 1440) else 0

    val autoCycleTrackChange: Boolean
        get() = autoCycleMode == TaktlichtPrefs.CYCLE_TRACK_CHANGE
}

object TaktlichtPrefs {
    const val AUDIO_DEVICE = 0
    const val AUDIO_MIC = 1
    const val AUDIO_DEMO = 2

    const val CYCLE_OFF = 0
    const val CYCLE_TIMER = 1
    const val CYCLE_TRACK_CHANGE = 2

    private const val PREFS_NAME = "taktlicht_prefs"
    private const val KEY_VISUALIZER = "visualizer"
    private const val KEY_PALETTE = "palette"
    private const val KEY_DISPLAY = "display"
    private const val KEY_GROOVE = "groove"
    private const val KEY_VU_BANDS = "vu_bands"
    private const val KEY_AUDIO_SOURCE = "audio_source"
    private const val KEY_DEMO_FALLBACK = "demo_fallback_on_silence"
    private const val KEY_FORCE_DEMO = "force_demo"
    private const val KEY_AUTO_CYCLE_MODE = "auto_cycle_mode"
    private const val KEY_AUTO_CYCLE_MINS = "auto_cycle_minutes"
    private const val KEY_CYCLE_MASK = "cycle_mask"
    private const val KEY_CYCLE_PALETTES = "cycle_palettes"
    private const val KEY_PALETTE_CYCLE_MASK = "palette_cycle_mask"
    private const val KEY_SHOW_NOW_PLAYING = "show_now_playing"
    private const val KEY_SHOW_WHEN_LOCKED = "show_when_locked"
    private const val KEY_INPUT_GAIN_DB = "input_gain_db"
    private const val KEY_AUTO_LEVEL_AUDIO = "auto_level_audio"
    private const val DEFAULT_ALL_VIS_MASK = 0x01FF_FFFF
    private const val DEFAULT_ALL_PAL_MASK = 0x01FF

    fun load(context: Context): TaktlichtConfig {
        val sp = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val rawVisMask = sp.getInt(KEY_CYCLE_MASK, DEFAULT_ALL_VIS_MASK) and DEFAULT_ALL_VIS_MASK
        val rawPalMask = sp.getInt(KEY_PALETTE_CYCLE_MASK, DEFAULT_ALL_PAL_MASK) and DEFAULT_ALL_PAL_MASK
        val source = if (sp.contains(KEY_AUDIO_SOURCE)) {
            sp.getInt(KEY_AUDIO_SOURCE, AUDIO_DEVICE).coerceIn(AUDIO_DEVICE, AUDIO_DEMO)
        } else if (sp.getBoolean(KEY_FORCE_DEMO, false)) {
            AUDIO_DEMO
        } else {
            AUDIO_DEVICE
        }
        val savedMins = sp.getInt(KEY_AUTO_CYCLE_MINS, 0).coerceIn(0, 1440)
        val cycleMode = if (sp.contains(KEY_AUTO_CYCLE_MODE)) {
            sp.getInt(KEY_AUTO_CYCLE_MODE, CYCLE_OFF).coerceIn(CYCLE_OFF, CYCLE_TRACK_CHANGE)
        } else if (savedMins > 0) {
            CYCLE_TIMER
        } else {
            CYCLE_OFF
        }
        return TaktlichtConfig(
            visualizer = sp.getInt(KEY_VISUALIZER, 0).coerceAtLeast(0),
            palette = sp.getInt(KEY_PALETTE, 0).coerceAtLeast(0),
            display = sp.getInt(KEY_DISPLAY, 0).coerceAtLeast(0),
            groove = sp.getInt(KEY_GROOVE, 0).coerceAtLeast(0),
            vuBands = sp.getInt(KEY_VU_BANDS, 24).coerceIn(8, 48),
            audioSource = source,
            demoFallbackOnSilence = sp.getBoolean(KEY_DEMO_FALLBACK, true),
            autoCycleMode = cycleMode,
            autoCycleMinutes = if (savedMins > 0) savedMins else 5,
            cycleMask = if (rawVisMask == 0) DEFAULT_ALL_VIS_MASK else rawVisMask,
            cyclePalettes = sp.getBoolean(KEY_CYCLE_PALETTES, false),
            paletteCycleMask = if (rawPalMask == 0) DEFAULT_ALL_PAL_MASK else rawPalMask,
            showNowPlaying = sp.getBoolean(KEY_SHOW_NOW_PLAYING, true),
            showWhenLocked = sp.getBoolean(KEY_SHOW_WHEN_LOCKED, true),
            inputGainDb = sp.getInt(KEY_INPUT_GAIN_DB, 0).coerceIn(-6, 30),
            autoLevelAudio = sp.getBoolean(KEY_AUTO_LEVEL_AUDIO, true),
        )
    }

    fun save(context: Context, config: TaktlichtConfig) {
        val validVisMask = config.cycleMask and DEFAULT_ALL_VIS_MASK
        val validPalMask = config.paletteCycleMask and DEFAULT_ALL_PAL_MASK
        val source = config.audioSource.coerceIn(AUDIO_DEVICE, AUDIO_DEMO)
        val mode = config.autoCycleMode.coerceIn(CYCLE_OFF, CYCLE_TRACK_CHANGE)
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putInt(KEY_VISUALIZER, config.visualizer.coerceAtLeast(0))
            .putInt(KEY_PALETTE, config.palette.coerceAtLeast(0))
            .putInt(KEY_DISPLAY, config.display.coerceAtLeast(0))
            .putInt(KEY_GROOVE, config.groove.coerceAtLeast(0))
            .putInt(KEY_VU_BANDS, config.vuBands.coerceIn(8, 48))
            .putInt(KEY_AUDIO_SOURCE, source)
            .putBoolean(KEY_DEMO_FALLBACK, config.demoFallbackOnSilence)
            .putBoolean(KEY_FORCE_DEMO, source == AUDIO_DEMO)
            .putInt(KEY_AUTO_CYCLE_MODE, mode)
            .putInt(KEY_AUTO_CYCLE_MINS, config.autoCycleMinutes.coerceIn(1, 1440))
            .putInt(KEY_CYCLE_MASK, if (validVisMask == 0) DEFAULT_ALL_VIS_MASK else validVisMask)
            .putBoolean(KEY_CYCLE_PALETTES, config.cyclePalettes)
            .putInt(KEY_PALETTE_CYCLE_MASK, if (validPalMask == 0) DEFAULT_ALL_PAL_MASK else validPalMask)
            .putBoolean(KEY_SHOW_NOW_PLAYING, config.showNowPlaying)
            .putBoolean(KEY_SHOW_WHEN_LOCKED, config.showWhenLocked)
            .putInt(KEY_INPUT_GAIN_DB, config.inputGainDb.coerceIn(-6, 30))
            .putBoolean(KEY_AUTO_LEVEL_AUDIO, config.autoLevelAudio)
            .apply()
    }
}
