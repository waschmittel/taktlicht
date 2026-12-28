package dev.taktlicht.dream

import android.content.Context

/**
 * Persistent preferences shared between the standalone `TaktlichtActivity` app and
 * `TaktlichtDreamService` screensaver.
 */
data class TaktlichtConfig(
    val visualizer: Int = 0,
    val palette: Int = 0,
    val display: Int = 0,
    val groove: Int = 0,
    val forceDemo: Boolean = false,
    val autoCycleSecs: Long = 0L,
)

object TaktlichtPrefs {
    private const val PREFS_NAME = "taktlicht_prefs"
    private const val KEY_VISUALIZER = "visualizer"
    private const val KEY_PALETTE = "palette"
    private const val KEY_DISPLAY = "display"
    private const val KEY_GROOVE = "groove"
    private const val KEY_FORCE_DEMO = "force_demo"
    private const val KEY_AUTO_CYCLE = "auto_cycle_secs"

    fun load(context: Context): TaktlichtConfig {
        val sp = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return TaktlichtConfig(
            visualizer = sp.getInt(KEY_VISUALIZER, 0),
            palette = sp.getInt(KEY_PALETTE, 0),
            display = sp.getInt(KEY_DISPLAY, 0),
            groove = sp.getInt(KEY_GROOVE, 0),
            forceDemo = sp.getBoolean(KEY_FORCE_DEMO, false),
            autoCycleSecs = sp.getLong(KEY_AUTO_CYCLE, 0L),
        )
    }

    fun save(context: Context, config: TaktlichtConfig) {
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putInt(KEY_VISUALIZER, config.visualizer)
            .putInt(KEY_PALETTE, config.palette)
            .putInt(KEY_DISPLAY, config.display)
            .putInt(KEY_GROOVE, config.groove)
            .putBoolean(KEY_FORCE_DEMO, config.forceDemo)
            .putLong(KEY_AUTO_CYCLE, config.autoCycleSecs)
            .apply()
    }
}
