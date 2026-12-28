package dev.taktlicht.dream

import android.service.dreams.DreamService
import android.view.SurfaceView

/**
 * Android Daydream Screen Saver (`DreamService`) hosting Taktlicht's `wgpu` OLED renderer
 * over a `SurfaceView` and capturing global output audio via `android.media.audiofx.Visualizer(0)`.
 */
class TaktlichtDreamService : DreamService() {
    private var controller: TaktlichtSurfaceController? = null

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        isInteractive = false
        isFullscreen = true
        isScreenBright = true

        val ctrl = TaktlichtSurfaceController(this, TaktlichtPrefs.load(this))
        val surfaceView = SurfaceView(this)
        ctrl.attach(surfaceView)
        setContentView(surfaceView)
        controller = ctrl
    }

    override fun onDreamingStarted() {
        super.onDreamingStarted()
        controller?.updateConfig(TaktlichtPrefs.load(this))
        controller?.start()
    }

    override fun onDreamingStopped() {
        controller?.release()
        super.onDreamingStopped()
    }
}
