package dev.taktlicht.dream

import android.view.Surface

/** JNI bindings to `libtaktlicht_ffi.so` via `taktlicht_jni.c`. */
object TaktlichtNative {
    init {
        System.loadLibrary("taktlicht_ffi")
        System.loadLibrary("taktlicht_jni")
    }

    @JvmStatic
    external fun nativeCreate(
        surface: Surface,
        width: Int,
        height: Int,
        scale: Float,
        initialEpochSecs: Double,
    ): Long

    @JvmStatic
    external fun nativeResize(handle: Long, width: Int, height: Int, scale: Float)

    @JvmStatic
    external fun nativeConfigure(
        handle: Long,
        visualizer: Int,
        palette: Int,
        display: Int,
        groove: Int,
        vuBands: Int,
        demoMode: Boolean,
        autoCycleMinutes: Int,
        autoCycleTrackChange: Boolean,
        cycleMask: Int,
        cyclePalettes: Boolean,
        paletteCycleMask: Int,
        showNowPlaying: Boolean,
    )

    @JvmStatic
    external fun nativeSetDemoMode(handle: Long, demoMode: Boolean)

    @JvmStatic
    external fun nativeSetNowPlaying(
        handle: Long,
        title: String,
        artist: String,
        elapsedSecs: Float,
        durationSecs: Float,
        isPlaying: Boolean,
        artworkLuma: ByteArray?,
    )

    @JvmStatic
    external fun nativeClearNowPlaying(handle: Long)

    @JvmStatic
    external fun nativePushPcm(handle: Long, samples: FloatArray, channels: Int, sampleRate: Int)

    @JvmStatic
    external fun nativeRenderFrame(
        handle: Long,
        dt: Float,
        nowEpochSecs: Double,
        hour: Int,
        minute: Int,
    ): Boolean

    @JvmStatic
    external fun nativeDestroy(handle: Long)

    @JvmStatic
    external fun nativeVisualizerCount(): Int

    @JvmStatic
    external fun nativeVisualizerName(index: Int): String

    @JvmStatic
    external fun nativePaletteCount(): Int

    @JvmStatic
    external fun nativePaletteName(index: Int): String

    @JvmStatic
    external fun nativeDisplayCount(): Int

    @JvmStatic
    external fun nativeDisplayName(index: Int): String

    @JvmStatic
    external fun nativeGrooveCount(): Int

    @JvmStatic
    external fun nativeGrooveName(index: Int): String

    @JvmStatic
    external fun nativeAllVisualizersMask(): Int

    @JvmStatic
    external fun nativeClocksMask(): Int

    @JvmStatic
    external fun nativeAudioOnlyMask(): Int

    @JvmStatic
    external fun nativeAllPalettesMask(): Int
}
