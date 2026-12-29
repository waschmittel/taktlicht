package dev.taktlicht.dream

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log
import kotlin.math.abs

/**
 * Foreground service (`mediaProjection`) that captures true 48 kHz stereo PCM directly from
 * Android's system audio mixer via `AudioPlaybackCaptureConfiguration` (API 29+).
 *
 * Works across deep-buffer, Bluetooth, and offload media streams where `Visualizer(0)` only
 * sees the idle primary notification mixer on modern devices (e.g. Pixel 9 Pro).
 */
class TaktlichtAudioCaptureService : Service() {
    companion object {
        private const val TAG = "TaktlichtAudioCapture"
        private const val CHANNEL_ID = "taktlicht_audio_capture"
        private const val NOTIF_ID = 47620
        private const val EXTRA_RESULT_CODE = "result_code"
        private const val EXTRA_RESULT_DATA = "result_data"
        private const val SAMPLE_RATE = 48_000

        @Volatile
        var isCapturing: Boolean = false
            private set

        @Volatile
        var pcmListener: ((samples: FloatArray, channels: Int, sampleRate: Int, peak: Float) -> Unit)? = null

        fun startCapture(context: Context, resultCode: Int, data: Intent) {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
            val intent = Intent(context, TaktlichtAudioCaptureService::class.java).apply {
                putExtra(EXTRA_RESULT_CODE, resultCode)
                putExtra(EXTRA_RESULT_DATA, data)
            }
            context.startForegroundService(intent)
        }

        fun stopCapture(context: Context) {
            context.stopService(Intent(context, TaktlichtAudioCaptureService::class.java))
        }
    }

    private var projection: MediaProjection? = null
    private var audioRecord: AudioRecord? = null
    @Volatile
    private var running = false
    private var captureThread: Thread? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || intent == null) {
            stopSelf()
            return START_NOT_STICKY
        }

        val resultCode = intent.getIntExtra(EXTRA_RESULT_CODE, Activity.RESULT_CANCELED)
        @Suppress("DEPRECATION")
        val data: Intent? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(EXTRA_RESULT_DATA, Intent::class.java)
        } else {
            intent.getParcelableExtra(EXTRA_RESULT_DATA)
        }

        if (resultCode != Activity.RESULT_OK || data == null) {
            stopSelf()
            return START_NOT_STICKY
        }

        startForegroundNotification()
        stopInternal()

        try {
            val mgr = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
            val proj = mgr.getMediaProjection(resultCode, data)
            if (proj == null) {
                Log.w(TAG, "getMediaProjection returned null")
                stopSelf()
                return START_NOT_STICKY
            }
            proj.registerCallback(
                object : MediaProjection.Callback() {
                    override fun onStop() {
                        stopInternal()
                        stopSelf()
                    }
                },
                Handler(Looper.getMainLooper()),
            )
            projection = proj

            val captureCfg = AudioPlaybackCaptureConfiguration.Builder(proj)
                .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
                .addMatchingUsage(AudioAttributes.USAGE_GAME)
                .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
                .build()

            val audioFormat = AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
                .setSampleRate(SAMPLE_RATE)
                .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
                .build()

            val minBuf = AudioRecord.getMinBufferSize(
                SAMPLE_RATE,
                AudioFormat.CHANNEL_IN_STEREO,
                AudioFormat.ENCODING_PCM_FLOAT,
            ).coerceAtLeast(4096)

            val record = AudioRecord.Builder()
                .setAudioFormat(audioFormat)
                .setBufferSizeInBytes(minBuf * 2)
                .setAudioPlaybackCaptureConfig(captureCfg)
                .build()

            if (record.state != AudioRecord.STATE_INITIALIZED) {
                Log.e(TAG, "AudioRecord failed to initialize for playback capture")
                record.release()
                stopInternal()
                stopSelf()
                return START_NOT_STICKY
            }

            audioRecord = record
            running = true
            isCapturing = true
            record.startRecording()
            Log.i(TAG, "AudioPlaybackCapture started at ${SAMPLE_RATE}Hz stereo")

            captureThread = Thread(
                {
                    val buf = FloatArray(1024) // 512 stereo frames (~10.7 ms)
                    while (running) {
                        val n = record.read(buf, 0, buf.size, AudioRecord.READ_BLOCKING)
                        if (n > 0) {
                            var peak = 0f
                            for (i in 0 until n) {
                                val a = abs(buf[i])
                                if (a > peak) peak = a
                            }
                            val copy = buf.copyOf(n)
                            pcmListener?.invoke(copy, 2, SAMPLE_RATE, peak)
                        } else if (n < 0) {
                            break
                        }
                    }
                },
                "taktlicht-playback-capture",
            ).apply {
                isDaemon = true
                start()
            }
        } catch (t: Throwable) {
            Log.e(TAG, "Failed to start AudioPlaybackCapture", t)
            stopInternal()
            stopSelf()
        }

        return START_NOT_STICKY
    }

    override fun onDestroy() {
        stopInternal()
        super.onDestroy()
    }

    private fun startForegroundNotification() {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val channel = NotificationChannel(
            CHANNEL_ID,
            "Taktlicht Audio Capture",
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            setSound(null, null)
            enableVibration(false)
            setShowBadge(false)
        }
        nm.createNotificationChannel(channel)

        val notif = Notification.Builder(this, CHANNEL_ID)
            .setContentTitle("Taktlicht")
            .setContentText("Visualizing live device audio")
            .setSmallIcon(R.mipmap.ic_launcher)
            .setOngoing(true)
            .build()

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
        } else {
            startForeground(NOTIF_ID, notif)
        }
    }

    private fun stopInternal() {
        running = false
        isCapturing = false
        try {
            audioRecord?.stop()
        } catch (_: Throwable) {
        }
        try {
            captureThread?.join(250)
        } catch (_: Throwable) {
        }
        captureThread = null
        try {
            audioRecord?.release()
        } catch (_: Throwable) {
        }
        audioRecord = null
        try {
            projection?.stop()
        } catch (_: Throwable) {
        }
        projection = null
    }
}
