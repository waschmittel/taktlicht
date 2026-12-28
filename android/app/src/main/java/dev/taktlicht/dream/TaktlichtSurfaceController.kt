package dev.taktlicht.dream

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.audiofx.Visualizer
import android.view.Choreographer
import android.view.SurfaceHolder
import android.view.SurfaceView
import java.util.Calendar

/**
 * Shared SurfaceView + Choreographer + `Visualizer(0)` host for both the standalone
 * `TaktlichtActivity` app and the `TaktlichtDreamService` Android Screen Saver.
 */
class TaktlichtSurfaceController(
    private val context: Context,
    private var config: TaktlichtConfig,
) : SurfaceHolder.Callback, Choreographer.FrameCallback {

    private var engineHandle: Long = 0L
    private var visualizer: Visualizer? = null
    private var lastFrameNanos: Long = 0L
    private var lastLiveAudioMs: Long = 0L
    private var running: Boolean = false
    private val density: Float = context.resources.displayMetrics.density

    fun attach(surfaceView: SurfaceView) {
        surfaceView.holder.addCallback(this)
    }

    fun updateConfig(newConfig: TaktlichtConfig) {
        config = newConfig
        applyConfig(demoActive = shouldUseDemo(System.currentTimeMillis()))
    }

    fun start() {
        if (running) return
        running = true
        startAudioVisualizer()
        lastFrameNanos = System.nanoTime()
        Choreographer.getInstance().postFrameCallback(this)
    }

    fun stop() {
        if (!running) return
        running = false
        Choreographer.getInstance().removeFrameCallback(this)
        stopAudioVisualizer()
    }

    fun release() {
        stop()
        destroyEngine()
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        val frame = holder.surfaceFrame
        val w = frame.width().coerceAtLeast(1)
        val h = frame.height().coerceAtLeast(1)
        engineHandle = TaktlichtNative.nativeCreate(
            holder.surface,
            w,
            h,
            density,
            System.currentTimeMillis() / 1000.0,
        )
        applyConfig(demoActive = shouldUseDemo(System.currentTimeMillis()))
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        if (engineHandle != 0L) {
            TaktlichtNative.nativeResize(engineHandle, width, height, density)
        }
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        destroyEngine()
    }

    override fun doFrame(frameTimeNanos: Long) {
        if (!running) return
        val handle = engineHandle
        if (handle != 0L) {
            val dt = ((frameTimeNanos - lastFrameNanos).coerceAtLeast(0L) / 1_000_000_000.0f)
                .coerceAtMost(0.05f)
            lastFrameNanos = frameTimeNanos

            val nowMs = System.currentTimeMillis()
            applyConfig(demoActive = shouldUseDemo(nowMs))

            val cal = Calendar.getInstance()
            TaktlichtNative.nativeRenderFrame(
                handle,
                dt,
                nowMs / 1000.0,
                cal.get(Calendar.HOUR_OF_DAY),
                cal.get(Calendar.MINUTE),
            )
        }
        Choreographer.getInstance().postFrameCallback(this)
    }

    private fun shouldUseDemo(nowMs: Long): Boolean {
        if (config.forceDemo) return true
        return (nowMs - lastLiveAudioMs) >= 1500L
    }

    private fun applyConfig(demoActive: Boolean) {
        val handle = engineHandle
        if (handle == 0L) return
        TaktlichtNative.nativeConfigure(
            handle = handle,
            visualizer = config.visualizer,
            palette = config.palette,
            display = config.display,
            groove = config.groove,
            vuBands = config.vuBands,
            demoMode = demoActive,
            autoCycleMinutes = config.autoCycleMinutes,
            cycleMask = config.cycleMask,
        )
    }

    fun startAudioVisualizer() {
        if (visualizer != null) return
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            return
        }
        try {
            val v = Visualizer(0).apply {
                captureSize = Visualizer.getCaptureSizeRange()[1].coerceAtMost(1024)
                setDataCaptureListener(
                    object : Visualizer.OnDataCaptureListener {
                        override fun onWaveFormDataCapture(
                            visualizer: Visualizer?,
                            waveform: ByteArray?,
                            samplingRate: Int,
                        ) {
                            val handle = engineHandle
                            val bytes = waveform ?: return
                            if (handle == 0L || bytes.isEmpty()) return
                            // Android Visualizer waveform is unsigned 8-bit PCM centered at 128
                            val floats = FloatArray(bytes.size)
                            var peak = 0.0f
                            for (i in bytes.indices) {
                                val s = ((bytes[i].toInt() and 0xFF) - 128) / 128.0f
                                floats[i] = s
                                val a = kotlin.math.abs(s)
                                if (a > peak) peak = a
                            }
                            if (peak > 0.005f) {
                                lastLiveAudioMs = System.currentTimeMillis()
                            }
                            TaktlichtNative.nativePushPcm(handle, floats, 1, samplingRate / 1000)
                        }

                        override fun onFftDataCapture(
                            visualizer: Visualizer?,
                            fft: ByteArray?,
                            samplingRate: Int,
                        ) {
                            // Waveform feeds Taktlicht's own 64-band Hann FFT & tempo tracker directly
                        }
                    },
                    Visualizer.getMaxCaptureRate(),
                    true,
                    false,
                )
                enabled = true
            }
            visualizer = v
        } catch (_: Throwable) {
            // Gracefully falls back to Demo Groove when audio session 0 is unavailable
        }
    }

    private fun stopAudioVisualizer() {
        visualizer?.let {
            try {
                it.enabled = false
                it.release()
            } catch (_: Throwable) {
            }
        }
        visualizer = null
    }

    private fun destroyEngine() {
        if (engineHandle != 0L) {
            TaktlichtNative.nativeDestroy(engineHandle)
            engineHandle = 0L
        }
    }
}
