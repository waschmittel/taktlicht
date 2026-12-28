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
    val forceDemo: Boolean = false,
    /** Auto-cycle interval in minutes (`0` = disabled / never). */
    val autoCycleMinutes: Int = 0,
    /** Bitmask of enabled visualizers for cycling (bit `i` = catalog index `i`). */
    val cycleMask: Int = 0x01FF_FFFF,
)

object TaktlichtPrefs {
    private const val PREFS_NAME = "taktlicht_prefs"
    private const val KEY_VISUALIZER = "visualizer"
    private const val KEY_PALETTE = "palette"
    private const val KEY_DISPLAY = "display"
    private const val KEY_GROOVE = "groove"
    private const val KEY_VU_BANDS = "vu_bands"
    private const val KEY_FORCE_DEMO = "force_demo"
    private const val KEY_AUTO_CYCLE_MINS = "auto_cycle_minutes"
    private const val KEY_CYCLE_MASK = "cycle_mask"
    private const val DEFAULT_ALL_MASK = 0x01FF_FFFF

    fun load(context: Context): TaktlichtConfig {
        val sp = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val rawMask = sp.getInt(KEY_CYCLE_MASK, DEFAULT_ALL_MASK) and DEFAULT_ALL_MASK
        return TaktlichtConfig(
            visualizer = sp.getInt(KEY_VISUALIZER, 0).coerceAtLeast(0),
            palette = sp.getInt(KEY_PALETTE, 0).coerceAtLeast(0),
            display = sp.getInt(KEY_DISPLAY, 0).coerceAtLeast(0),
            groove = sp.getInt(KEY_GROOVE, 0).coerceAtLeast(0),
            vuBands = sp.getInt(KEY_VU_BANDS, 24).coerceIn(8, 48),
            forceDemo = sp.getBoolean(KEY_FORCE_DEMO, false),
            autoCycleMinutes = sp.getInt(KEY_AUTO_CYCLE_MINS, 0).coerceIn(0, 1440),
            cycleMask = if (rawMask == 0) DEFAULT_ALL_MASK else rawMask,
        )
    }

    fun save(context: Context, config: TaktlichtConfig) {
        val validMask = config.cycleMask and DEFAULT_ALL_MASK
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putInt(KEY_VISUALIZER, config.visualizer.coerceAtLeast(0))
            .putInt(KEY_PALETTE, config.palette.coerceAtLeast(0))
            .putInt(KEY_DISPLAY, config.display.coerceAtLeast(0))
            .putInt(KEY_GROOVE, config.groove.coerceAtLeast(0))
            .putInt(KEY_VU_BANDS, config.vuBands.coerceIn(8, 48))
            .putBoolean(KEY_FORCE_DEMO, config.forceDemo)
            .putInt(KEY_AUTO_CYCLE_MINS, config.autoCycleMinutes.coerceIn(0, 1440))
            .putInt(KEY_CYCLE_MASK, if (validMask == 0) DEFAULT_ALL_MASK else validMask)
            .apply()
    }
}
