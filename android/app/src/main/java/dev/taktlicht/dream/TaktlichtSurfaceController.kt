package dev.taktlicht.dream

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.media.audiofx.Visualizer
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.view.Choreographer
import android.view.SurfaceHolder
import android.view.SurfaceView
import java.util.ArrayDeque
import java.util.Calendar
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.pow
import kotlin.math.sqrt
import kotlin.math.tanh

/**
 * Shared SurfaceView + Choreographer + live audio host for both the standalone
 * `TaktlichtActivity` app and the `TaktlichtDreamService` Android Screen Saver.
 *
 * Supports three audio sources:
 * - `AUDIO_DEVICE`: Android 10+ `AudioPlaybackCapture` (`TaktlichtAudioCaptureService`) with
 *   `Visualizer(0)` fallback and Demo Groove fallback when silent.
 * - `AUDIO_MIC`: Direct `AudioRecord` microphone capture (`UNPROCESSED` -> `VOICE_RECOGNITION` -> `MIC`)
 *   for visualizing external speakers / room audio.
 * - `AUDIO_DEMO`: Built-in synthetic beat grooves.
 */
class TaktlichtSurfaceController(
    private val context: Context,
    private var config: TaktlichtConfig,
) : SurfaceHolder.Callback, Choreographer.FrameCallback {

    companion object {
        private const val TAG = "TaktlichtSurface"
        private const val MIC_SAMPLE_RATE = 48_000
        private const val MAX_QUEUED_CHUNKS = 4
        private const val MAX_CHUNK_AGE_MS = 60L
        private const val LIVE_PEAK_THRESHOLD = 0.002f
    }

    private class PcmChunk(
        val samples: FloatArray,
        val channels: Int,
        val sampleRate: Int,
        val timestampMs: Long,
    )

    private var engineHandle: Long = 0L
    private var visualizer: Visualizer? = null
    private var visualizerSampleRate: Int = 48_000
    private var visualizerScalingMode: Int = Visualizer.SCALING_MODE_AS_PLAYED
    private var visualizerWaveBytes: ByteArray = ByteArray(1024)
    private var prevVisualizerWaveBytes: ByteArray = ByteArray(1024)
    private var hasPrevVisualizerBytes: Boolean = false
    private var visualizerWaveFloats: FloatArray = FloatArray(1024)
    private var smoothNormRms: Float = 0.35f
    private val visualizerPeakRms = Visualizer.MeasurementPeakRms()
    private val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    private var cachedOutputDeviceType: Int = AudioDeviceInfo.TYPE_BUILTIN_SPEAKER
    private var lastDeviceCheckMs: Long = 0L
    private val gainLock = Any()
    private var autoEnvRms: Float = 0.08f
    private var smoothAutoGain: Float = 1.5f
    private var micRecord: AudioRecord? = null
    @Volatile
    private var micRunning: Boolean = false
    private var micThread: Thread? = null

    private val pcmLock = Any()
    private val pcmQueue = ArrayDeque<PcmChunk>(MAX_QUEUED_CHUNKS)

    private var nowPlayingObserver: TaktlichtNowPlaying? = null
    @Volatile
    private var latestNowPlaying: NowPlayingSnapshot? = null
    @Volatile
    private var nowPlayingDirty: Boolean = false

    private var lastFrameNanos: Long = 0L
    @Volatile
    private var lastLiveAudioMs: Long = 0L
    @Volatile
    private var lastPlaybackCaptureAudioMs: Long = 0L
    private var lastDemoModeSent: Boolean? = null
    private var running: Boolean = false
    private val density: Float = context.resources.displayMetrics.density

    fun attach(surfaceView: SurfaceView) {
        surfaceView.holder.addCallback(this)
    }

    fun updateConfig(newConfig: TaktlichtConfig) {
        val sourceChanged = config.audioSource != newConfig.audioSource
        config = newConfig
        if (sourceChanged) {
            lastLiveAudioMs = 0L
            lastPlaybackCaptureAudioMs = 0L
            synchronized(gainLock) {
                autoEnvRms = if (newConfig.audioSource == TaktlichtPrefs.AUDIO_MIC) 0.04f else 0.14f
                smoothAutoGain = if (newConfig.audioSource == TaktlichtPrefs.AUDIO_MIC) 4.0f else 1.5f
            }
            synchronized(pcmLock) { pcmQueue.clear() }
            if (running) {
                stopAudioCapture()
                startAudioCapture()
            }
        }
        applyConfig(demoActive = shouldUseDemo(System.currentTimeMillis()))
    }

    fun start() {
        if (running) return
        running = true
        startAudioCapture()
        startNowPlaying()
        lastFrameNanos = System.nanoTime()
        Choreographer.getInstance().postFrameCallback(this)
    }

    fun stop() {
        if (!running) return
        running = false
        Choreographer.getInstance().removeFrameCallback(this)
        stopAudioCapture()
        stopNowPlaying()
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
        nowPlayingDirty = true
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
            val nowMs = System.currentTimeMillis()
            val nowMono = SystemClock.elapsedRealtime()
            pollVisualizerFallback(nowMs, nowMono)
            drainPcmQueue(handle, nowMono)
            if (nowPlayingDirty) {
                nowPlayingDirty = false
                val np = latestNowPlaying
                if (np != null) {
                    TaktlichtNative.nativeSetNowPlaying(
                        handle,
                        np.title,
                        np.artist,
                        np.elapsedSecs,
                        np.durationSecs,
                        np.isPlaying,
                        np.artworkLuma,
                    )
                } else {
                    TaktlichtNative.nativeClearNowPlaying(handle)
                }
            }

            val dt = ((frameTimeNanos - lastFrameNanos).coerceAtLeast(0L) / 1_000_000_000.0f)
                .coerceAtMost(0.05f)
            lastFrameNanos = frameTimeNanos

            val demoActive = shouldUseDemo(nowMs)
            if (lastDemoModeSent != demoActive) {
                TaktlichtNative.nativeSetDemoMode(handle, demoActive)
                lastDemoModeSent = demoActive
            }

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

    private fun enqueuePcm(samples: FloatArray, channels: Int, sampleRate: Int, peak: Float) {
        if (peak > LIVE_PEAK_THRESHOLD) {
            lastLiveAudioMs = System.currentTimeMillis()
        }
        val processed = applyInputGainAndAutoLevel(samples, channels, sampleRate)
        val ts = SystemClock.elapsedRealtime()
        synchronized(pcmLock) {
            while (pcmQueue.size >= MAX_QUEUED_CHUNKS) {
                pcmQueue.removeFirst()
            }
            pcmQueue.addLast(PcmChunk(processed, channels, sampleRate, ts))
        }
    }

    /**
     * Applies manual Input Gain trim (`-6..+30 dB`) and the music-safe auto-leveler (modeled on
     * `web/app/audio.js`: fast ~80 ms attack, slow ~14 s release so long quiet passages stay calm,
     * noise-floor gate so silence stays `#000000`, and `tanh` soft-limiter so peaks never clip).
     */
    private fun applyInputGainAndAutoLevel(
        samples: FloatArray,
        channels: Int,
        sampleRate: Int,
    ): FloatArray {
        val manualGain = 10.0.pow(config.inputGainDb / 20.0).toFloat()
        var totalGain = manualGain

        if (config.autoLevelAudio && samples.isNotEmpty()) {
            var sumSq = 0.0f
            for (s in samples) {
                sumSq += s * s
            }
            val rms = sqrt(sumSq / samples.size)
            val dt = (samples.size.toFloat() / (channels.coerceAtLeast(1) * sampleRate.coerceAtLeast(8_000)))
                .coerceIn(0.002f, 0.1f)
            val isMic = config.audioSource == TaktlichtPrefs.AUDIO_MIC
            val noiseFloor = if (isMic) 0.0018f else 0.0015f
            val targetRms = 0.28f
            val maxBoost = if (isMic) 22.0f else 4.0f
            val envFloor = if (isMic) 0.009f else 0.06f

            val effectiveAuto = synchronized(gainLock) {
                if (rms > autoEnvRms) {
                    val a = 1.0f - exp((-dt / 0.08f).toDouble()).toFloat()
                    autoEnvRms += (rms - autoEnvRms) * a
                } else if (rms > noiseFloor) {
                    val a = 1.0f - exp((-dt / 14.0f).toDouble()).toFloat()
                    autoEnvRms += (rms - autoEnvRms) * a
                }
                val targetAuto = (targetRms / autoEnvRms.coerceAtLeast(envFloor)).coerceIn(1.0f, maxBoost)
                val gAlpha = 1.0f - exp((-dt / 0.15f).toDouble()).toFloat()
                smoothAutoGain += (targetAuto - smoothAutoGain) * gAlpha

                val gateT = ((rms - noiseFloor * 0.6f) / (noiseFloor * 1.9f)).coerceIn(0.0f, 1.0f)
                val gate = gateT * gateT * (3.0f - 2.0f * gateT)
                1.0f + (smoothAutoGain - 1.0f) * gate
            }
            totalGain = effectiveAuto * manualGain
        }

        if (abs(totalGain - 1.0f) < 0.01f) {
            return samples
        }
        val out = FloatArray(samples.size)
        for (i in samples.indices) {
            out[i] = tanh((samples[i] * totalGain).toDouble()).toFloat()
        }
        return out
    }

    private fun drainPcmQueue(handle: Long, nowMono: Long) {
        while (true) {
            val chunk = synchronized(pcmLock) {
                if (pcmQueue.isEmpty()) null else pcmQueue.removeFirst()
            } ?: break
            // Never feed stale buffered PCM older than MAX_CHUNK_AGE_MS so lag can never accumulate.
            if (nowMono - chunk.timestampMs > MAX_CHUNK_AGE_MS) continue
            TaktlichtNative.nativePushPcm(handle, chunk.samples, chunk.channels, chunk.sampleRate)
        }
    }

    private fun shouldUseDemo(nowMs: Long): Boolean {
        if (config.audioSource == TaktlichtPrefs.AUDIO_DEMO) return true
        if (!config.demoFallbackOnSilence) return false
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
            autoCycleMinutes = config.effectiveAutoCycleMinutes,
            autoCycleTrackChange = config.autoCycleTrackChange,
            cycleMask = config.cycleMask,
            cyclePalettes = config.cyclePalettes,
            paletteCycleMask = config.paletteCycleMask,
            showNowPlaying = config.showNowPlaying,
        )
        lastDemoModeSent = demoActive
    }

    private fun startNowPlaying() {
        val observer = nowPlayingObserver ?: TaktlichtNowPlaying(context) { snap ->
            latestNowPlaying = snap
            nowPlayingDirty = true
        }.also { nowPlayingObserver = it }
        observer.start()
    }

    private fun stopNowPlaying() {
        nowPlayingObserver?.stop()
    }

    fun startAudioCapture() {
        when (config.audioSource) {
            TaktlichtPrefs.AUDIO_DEVICE -> {
                TaktlichtAudioCaptureService.pcmListener = { samples, channels, rate, peak ->
                    if (peak > LIVE_PEAK_THRESHOLD) {
                        lastPlaybackCaptureAudioMs = System.currentTimeMillis()
                    }
                    // When AudioPlaybackCapture is silent (e.g. Spotify opts out via
                    // allowAudioPlaybackCapture=false), avoid pushing silence over active
                    // Visualizer(0) frames.
                    if (peak > LIVE_PEAK_THRESHOLD ||
                        (System.currentTimeMillis() - lastPlaybackCaptureAudioMs) < 500L
                    ) {
                        enqueuePcm(samples, channels, rate, peak)
                    }
                }
                startVisualizerFallback()
            }
            TaktlichtPrefs.AUDIO_MIC -> {
                TaktlichtAudioCaptureService.pcmListener = null
                startMicCapture()
            }
            else -> {
                TaktlichtAudioCaptureService.pcmListener = null
            }
        }
    }

    private fun stopAudioCapture() {
        TaktlichtAudioCaptureService.pcmListener = null
        stopVisualizerFallback()
        stopMicCapture()
    }

    private fun startVisualizerFallback() {
        if (visualizer != null) return
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            return
        }
        try {
            val size = Visualizer.getCaptureSizeRange()[1].coerceAtMost(1024)
            val initialVolDb = currentMediaVolumeDb(SystemClock.elapsedRealtime())
            val mode = if (initialVolDb < -14.0f) {
                Visualizer.SCALING_MODE_NORMALIZED
            } else {
                Visualizer.SCALING_MODE_AS_PLAYED
            }
            val v = Visualizer(0).apply {
                captureSize = size
                scalingMode = mode
                measurementMode = Visualizer.MEASUREMENT_MODE_PEAK_RMS
                enabled = true
            }
            visualizerScalingMode = mode
            smoothNormRms = 0.35f
            visualizerSampleRate = (v.samplingRate / 1000).coerceIn(8_000, 192_000)
            if (visualizerWaveBytes.size != size) {
                visualizerWaveBytes = ByteArray(size)
                prevVisualizerWaveBytes = ByteArray(size)
                visualizerWaveFloats = FloatArray(size)
            }
            hasPrevVisualizerBytes = false
            visualizer = v
        } catch (_: Throwable) {
            // Gracefully falls back to AudioPlaybackCapture or Demo Groove when session 0 is unavailable.
        }
    }

    private fun currentMediaOutputDeviceType(nowMono: Long): Int {
        if (nowMono - lastDeviceCheckMs < 500L) {
            return cachedOutputDeviceType
        }
        lastDeviceCheckMs = nowMono
        val detected = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val attrs = AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build()
            audioManager.getAudioDevicesForAttributes(attrs).firstOrNull()?.type
                ?: AudioDeviceInfo.TYPE_BUILTIN_SPEAKER
        } else {
            val outs = audioManager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
            outs.firstOrNull { isBluetoothDeviceType(it.type) }?.type
                ?: AudioDeviceInfo.TYPE_BUILTIN_SPEAKER
        }
        cachedOutputDeviceType = detected
        return detected
    }

    private fun isBluetoothDeviceType(type: Int): Boolean {
        return type == AudioDeviceInfo.TYPE_BLUETOOTH_A2DP ||
            type == AudioDeviceInfo.TYPE_BLE_HEADSET ||
            type == AudioDeviceInfo.TYPE_BLE_SPEAKER ||
            type == AudioDeviceInfo.TYPE_BLE_BROADCAST ||
            type == AudioDeviceInfo.TYPE_HEARING_AID
    }

    private fun currentMediaVolumeDb(nowMono: Long): Float {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return 0f
        val deviceType = currentMediaOutputDeviceType(nowMono)
        // Bluetooth A2DP / BLE devices typically use Absolute Volume, keeping AudioFlinger at 0 dB
        // even when streamVolume is low; subtracting getStreamVolumeDb would clip the waveform.
        if (isBluetoothDeviceType(deviceType)) return 0f
        val vol = audioManager.getStreamVolume(AudioManager.STREAM_MUSIC)
        if (vol <= 0) return -96f
        return try {
            val db = audioManager.getStreamVolumeDb(AudioManager.STREAM_MUSIC, vol, deviceType)
            if (db.isFinite()) db.coerceIn(-80f, 0f) else 0f
        } catch (_: Throwable) {
            0f
        }
    }

    /**
     * Polls `Visualizer.getWaveForm()` + `getMeasurementPeakRms()` directly on the render frame
     * (zero Main-Looper Handler queue buildup) when `AudioPlaybackCapture` is inactive or silent,
     * skipping duplicate buffers when the display refresh rate (60–120 Hz) exceeds the mixer block
     * rate (~25 Hz) so we never inject fake FFT discontinuities.
     */
    private fun pollVisualizerFallback(nowMs: Long, nowMono: Long) {
        val v = visualizer ?: return
        if (config.audioSource != TaktlichtPrefs.AUDIO_DEVICE) return
        if (TaktlichtAudioCaptureService.isCapturing &&
            (nowMs - lastPlaybackCaptureAudioMs) < 500L
        ) {
            return
        }
        try {
            val volDb = currentMediaVolumeDb(nowMono)
            val desiredMode = if (volDb < -14.0f) {
                Visualizer.SCALING_MODE_NORMALIZED
            } else {
                Visualizer.SCALING_MODE_AS_PLAYED
            }
            if (desiredMode != visualizerScalingMode) {
                v.enabled = false
                v.scalingMode = desiredMode
                v.enabled = true
                visualizerScalingMode = desiredMode
                hasPrevVisualizerBytes = false
            }

            if (v.getWaveForm(visualizerWaveBytes) != Visualizer.SUCCESS) return
            val bytes = visualizerWaveBytes
            if (hasPrevVisualizerBytes && bytes.contentEquals(prevVisualizerWaveBytes)) {
                return
            }
            System.arraycopy(bytes, 0, prevVisualizerWaveBytes, 0, bytes.size)
            hasPrevVisualizerBytes = true

            val floats = visualizerWaveFloats
            var sumSq = 0.0f
            var rawPeak = 0.0f
            for (i in bytes.indices) {
                val s = ((bytes[i].toInt() and 0xFF) - 128) / 128.0f
                floats[i] = s
                sumSq += s * s
                val a = abs(s)
                if (a > rawPeak) rawPeak = a
            }
            if (rawPeak < 1e-4f) return

            // In SCALING_MODE_AS_PLAYED (Bluetooth A2DP, wired, and normal speaker volume),
            // apply only a gentle static volume compensation (if any) so transients and beats pass
            // through 100% untouched. In SCALING_MODE_NORMALIZED (very low speaker volume < -14 dB),
            // use a slowly smoothed normRms matching MeasurementPeakRms's ~500 ms window so fast
            // kick/snare transients are never inverted or erased.
            var gain = if (desiredMode == Visualizer.SCALING_MODE_AS_PLAYED && volDb < -0.5f) {
                10.0.pow((-volDb / 20.0).toDouble()).toFloat().coerceIn(1.0f, 5.0f)
            } else {
                1.0f
            }
            if (desiredMode == Visualizer.SCALING_MODE_NORMALIZED &&
                v.getMeasurementPeakRms(visualizerPeakRms) == Visualizer.SUCCESS
            ) {
                val rmsMb = visualizerPeakRms.mRms
                if (rmsMb <= -9500) {
                    return
                }
                val measuredDb = rmsMb / 100.0f
                val preVolDb = (measuredDb - volDb).coerceIn(-72.0f, 0.0f)
                val targetRms = 10.0.pow((preVolDb / 20.0).toDouble()).toFloat()
                val instRms = sqrt(sumSq / floats.size).coerceAtLeast(1e-4f)
                smoothNormRms += (instRms - smoothNormRms) * 0.06f
                gain = (targetRms / smoothNormRms.coerceAtLeast(0.05f)).coerceIn(0.0f, 2.0f)
            }

            val out = FloatArray(floats.size)
            var scaledPeak = 0.0f
            for (i in floats.indices) {
                val s = (floats[i] * gain).coerceIn(-1.0f, 1.0f)
                out[i] = s
                val a = abs(s)
                if (a > scaledPeak) scaledPeak = a
            }
            enqueuePcm(out, 1, visualizerSampleRate, scaledPeak)
        } catch (_: Throwable) {
        }
    }

    private fun stopVisualizerFallback() {
        visualizer?.let {
            try {
                it.enabled = false
                it.release()
            } catch (_: Throwable) {
            }
        }
        visualizer = null
    }

    private fun startMicCapture() {
        if (micRunning) return
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            return
        }
        val minBuf = AudioRecord.getMinBufferSize(
            MIC_SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_FLOAT,
        ).coerceAtLeast(4096)

        val audioFormat = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
            .setSampleRate(MIC_SAMPLE_RATE)
            .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
            .build()

        val sources = intArrayOf(
            MediaRecorder.AudioSource.UNPROCESSED,
            MediaRecorder.AudioSource.VOICE_RECOGNITION,
            MediaRecorder.AudioSource.MIC,
        )
        var created: AudioRecord? = null
        for (src in sources) {
            try {
                val rec = AudioRecord.Builder()
                    .setAudioSource(src)
                    .setAudioFormat(audioFormat)
                    .setBufferSizeInBytes(minBuf)
                    .build()
                if (rec.state == AudioRecord.STATE_INITIALIZED) {
                    created = rec
                    Log.i(TAG, "Microphone AudioRecord initialized with source=$src")
                    break
                }
                rec.release()
            } catch (_: Throwable) {
            }
        }
        val record = created ?: return

        micRecord = record
        micRunning = true
        try {
            record.startRecording()
        } catch (t: Throwable) {
            Log.e(TAG, "Failed to start mic recording", t)
            stopMicCapture()
            return
        }

        micThread = Thread(
            {
                val buf = FloatArray(512) // ~10.7 ms @ 48 kHz mono
                while (micRunning) {
                    val n = record.read(buf, 0, buf.size, AudioRecord.READ_BLOCKING)
                    if (n > 0) {
                        var peak = 0f
                        for (i in 0 until n) {
                            val a = abs(buf[i])
                            if (a > peak) peak = a
                        }
                        enqueuePcm(buf.copyOf(n), 1, MIC_SAMPLE_RATE, peak)
                    } else if (n < 0) {
                        break
                    }
                }
            },
            "taktlicht-mic-capture",
        ).apply {
            isDaemon = true
            start()
        }
    }

    private fun stopMicCapture() {
        micRunning = false
        try {
            micRecord?.stop()
        } catch (_: Throwable) {
        }
        try {
            micThread?.join(250)
        } catch (_: Throwable) {
        }
        micThread = null
        try {
            micRecord?.release()
        } catch (_: Throwable) {
        }
        micRecord = null
    }

    private fun destroyEngine() {
        if (engineHandle != 0L) {
            TaktlichtNative.nativeDestroy(engineHandle)
            engineHandle = 0L
            lastDemoModeSent = null
        }
    }
}
