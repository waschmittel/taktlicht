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
        demoMode: Boolean,
        autoCycleSecs: Long,
    )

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
    external fun nativePaletteCount(): Int

    @JvmStatic
    external fun nativeDisplayCount(): Int

    @JvmStatic
    external fun nativeGrooveCount(): Int
}
