package dev.taktlicht.dream

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.SurfaceView
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import kotlin.math.abs

/**
 * Standalone (non-screensaver) fullscreen OLED visualizer Activity for Android.
 *
 * Touch controls (zero chrome over pure #000000 OLED canvas):
 * - Swipe left / right: next / previous visualizer (all 25)
 * - Single tap: next color scheme (all 9)
 * - Double tap: cycle display emulation (OLED Pure -> CRT -> CRT + Phosphor -> VFD)
 * - Long press: open full Configuration dialog (auto-cycle minutes, visualizer cycle selection, audio, bands)
 *
 * Selections are saved to `TaktlichtPrefs` and automatically shared with `TaktlichtDreamService`.
 */
class TaktlichtActivity : Activity() {
    companion object {
        private const val REQ_RECORD_AUDIO = 1001
        private const val REQ_MEDIA_PROJECTION = 1002
        private const val SWIPE_MIN_DISTANCE_PX = 80f
    }

    private lateinit var controller: TaktlichtSurfaceController
    private lateinit var config: TaktlichtConfig
    private lateinit var gestureDetector: GestureDetector
    private var projectionPromptedThisSession = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        window.decorView.setBackgroundColor(Color.BLACK)

        config = TaktlichtPrefs.load(this)
        applyLockScreenPolicy()
        controller = TaktlichtSurfaceController(this, config)

        val surfaceView = SurfaceView(this).apply {
            setBackgroundColor(Color.TRANSPARENT)
        }
        controller.attach(surfaceView)
        setContentView(surfaceView)
        enableImmersiveFullscreen()

        gestureDetector = GestureDetector(
            this,
            object : GestureDetector.SimpleOnGestureListener() {
                override fun onDown(e: MotionEvent): Boolean = true

                override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
                    val count = TaktlichtNative.nativePaletteCount().coerceAtLeast(1)
                    mutateConfig(config.copy(palette = (config.palette + 1) % count))
                    return true
                }

                override fun onDoubleTap(e: MotionEvent): Boolean {
                    val count = TaktlichtNative.nativeDisplayCount().coerceAtLeast(1)
                    mutateConfig(config.copy(display = (config.display + 1) % count))
                    return true
                }

                override fun onLongPress(e: MotionEvent) {
                    startActivity(Intent(this@TaktlichtActivity, TaktlichtSettingsActivity::class.java))
                }

                override fun onFling(
                    e1: MotionEvent?,
                    e2: MotionEvent,
                    velocityX: Float,
                    velocityY: Float,
                ): Boolean {
                    val start = e1 ?: return false
                    val dx = e2.x - start.x
                    val dy = e2.y - start.y
                    if (abs(dx) > abs(dy) && abs(dx) > SWIPE_MIN_DISTANCE_PX) {
                        val count = TaktlichtNative.nativeVisualizerCount().coerceAtLeast(1)
                        val step = if (dx < 0) 1 else -1
                        val next = (config.visualizer + step + count) % count
                        mutateConfig(config.copy(visualizer = next))
                        return true
                    }
                    return false
                }
            },
        )

        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQ_RECORD_AUDIO)
        }
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        return gestureDetector.onTouchEvent(event) || super.onTouchEvent(event)
    }

    override fun onResume() {
        super.onResume()
        enableImmersiveFullscreen()
        val prevSource = config.audioSource
        config = TaktlichtPrefs.load(this)
        applyLockScreenPolicy()
        if (config.audioSource == TaktlichtPrefs.AUDIO_DEVICE && prevSource != TaktlichtPrefs.AUDIO_DEVICE) {
            projectionPromptedThisSession = false
        }
        if (config.audioSource != TaktlichtPrefs.AUDIO_DEVICE && TaktlichtAudioCaptureService.isCapturing) {
            TaktlichtAudioCaptureService.stopCapture(this)
        }
        controller.updateConfig(config)
        controller.start()
        maybeRequestDeviceAudioCapture()
    }

    override fun onPause() {
        controller.stop()
        super.onPause()
    }

    override fun onDestroy() {
        controller.release()
        if (isFinishing) {
            TaktlichtAudioCaptureService.stopCapture(this)
        }
        super.onDestroy()
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_RECORD_AUDIO &&
            grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED
        ) {
            controller.startAudioCapture()
            maybeRequestDeviceAudioCapture()
        }
    }

    @Suppress("DEPRECATION")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQ_MEDIA_PROJECTION && resultCode == RESULT_OK && data != null) {
            TaktlichtAudioCaptureService.startCapture(this, resultCode, data)
        }
    }

    @Suppress("DEPRECATION")
    private fun maybeRequestDeviceAudioCapture() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
        if (config.audioSource != TaktlichtPrefs.AUDIO_DEVICE) return
        if (TaktlichtAudioCaptureService.isCapturing) return
        if (projectionPromptedThisSession) return
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return

        projectionPromptedThisSession = true
        val mgr = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        startActivityForResult(mgr.createScreenCaptureIntent(), REQ_MEDIA_PROJECTION)
    }

    private fun applyLockScreenPolicy() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
            setShowWhenLocked(config.showWhenLocked)
        } else {
            @Suppress("DEPRECATION")
            if (config.showWhenLocked) {
                window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED)
            } else {
                window.clearFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED)
            }
        }
    }

    private fun mutateConfig(next: TaktlichtConfig) {
        config = next
        TaktlichtPrefs.save(this, next)
        controller.updateConfig(next)
    }

    private fun enableImmersiveFullscreen() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.setDecorFitsSystemWindows(false)
            window.insetsController?.let { insets ->
                insets.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
                insets.systemBarsBehavior =
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        } else {
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = (
                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                    or View.SYSTEM_UI_FLAG_FULLSCREEN
                    or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                    or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                    or View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                )
        }
    }
}
