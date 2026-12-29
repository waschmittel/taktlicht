package dev.taktlicht.dream

import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.util.Log

data class NowPlayingSnapshot(
    val title: String,
    val artist: String,
    val elapsedSecs: Float,
    val durationSecs: Float,
    val isPlaying: Boolean,
    val artworkLuma: ByteArray?,
)

/**
 * Observes Android's active `MediaSession`s (Spotify, YouTube Music, Apple Music, Plexamp, etc.)
 * via `MediaSessionManager` and emits live `NowPlayingSnapshot` updates with a 16x16 BT.709
 * grayscale luminance matrix for Taktlicht's Horizon Baseline Strip.
 */
class TaktlichtNowPlaying(
    private val context: Context,
    private val onUpdate: (NowPlayingSnapshot?) -> Unit,
) {
    companion object {
        private const val TAG = "TaktlichtNowPlaying"
        private const val ARTWORK_GRID = 16

        fun hasNotificationAccess(context: Context): Boolean {
            val flat = Settings.Secure.getString(
                context.contentResolver,
                "enabled_notification_listeners",
            ) ?: return false
            return flat.contains(context.packageName)
        }

        private fun downsampleArtworkLuma(bitmap: Bitmap?): ByteArray? {
            if (bitmap == null || bitmap.isRecycled || bitmap.width <= 0 || bitmap.height <= 0) {
                return null
            }
            val scaled = Bitmap.createScaledBitmap(bitmap, ARTWORK_GRID, ARTWORK_GRID, true)
            val pixels = IntArray(ARTWORK_GRID * ARTWORK_GRID)
            scaled.getPixels(pixels, 0, ARTWORK_GRID, 0, 0, ARTWORK_GRID, ARTWORK_GRID)
            if (scaled !== bitmap) {
                scaled.recycle()
            }
            val luma = ByteArray(ARTWORK_GRID * ARTWORK_GRID)
            for (i in pixels.indices) {
                val c = pixels[i]
                val r = Color.red(c)
                val g = Color.green(c)
                val b = Color.blue(c)
                val y = (0.2126f * r + 0.7152f * g + 0.0722f * b).toInt().coerceIn(0, 255)
                luma[i] = y.toByte()
            }
            return luma
        }
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private val componentName = ComponentName(context, TaktlichtMediaListenerService::class.java)
    private var sessionManager: MediaSessionManager? = null
    private var activeController: MediaController? = null
    private var started = false

    private val sessionsListener = MediaSessionManager.OnActiveSessionsChangedListener { controllers ->
        bindBestController(controllers.orEmpty())
    }

    private val controllerCallback = object : MediaController.Callback() {
        override fun onMetadataChanged(metadata: MediaMetadata?) {
            emitFromController(activeController)
        }

        override fun onPlaybackStateChanged(state: PlaybackState?) {
            emitFromController(activeController)
        }

        override fun onSessionDestroyed() {
            refreshSessions()
        }
    }

    fun start() {
        if (started) {
            refreshSessions()
            return
        }
        if (!hasNotificationAccess(context)) {
            onUpdate(null)
            return
        }
        try {
            val mgr = context.getSystemService(Context.MEDIA_SESSION_SERVICE) as MediaSessionManager
            sessionManager = mgr
            mgr.addOnActiveSessionsChangedListener(sessionsListener, componentName, mainHandler)
            started = true
            refreshSessions()
        } catch (se: SecurityException) {
            Log.w(TAG, "Notification access not granted for MediaSessionManager", se)
            onUpdate(null)
        } catch (t: Throwable) {
            Log.w(TAG, "Failed to start MediaSession observer", t)
        }
    }

    fun stop() {
        if (!started) return
        started = false
        try {
            activeController?.unregisterCallback(controllerCallback)
        } catch (_: Throwable) {
        }
        activeController = null
        try {
            sessionManager?.removeOnActiveSessionsChangedListener(sessionsListener)
        } catch (_: Throwable) {
        }
        sessionManager = null
    }

    private fun refreshSessions() {
        val mgr = sessionManager ?: return
        try {
            val controllers = mgr.getActiveSessions(componentName)
            bindBestController(controllers)
        } catch (_: SecurityException) {
            onUpdate(null)
        }
    }

    private fun bindBestController(controllers: List<MediaController>) {
        val chosen = controllers.firstOrNull {
            it.playbackState?.state == PlaybackState.STATE_PLAYING && hasTitleOrArtist(it.metadata)
        } ?: controllers.firstOrNull {
            hasTitleOrArtist(it.metadata)
        }

        if (activeController?.sessionToken != chosen?.sessionToken) {
            try {
                activeController?.unregisterCallback(controllerCallback)
            } catch (_: Throwable) {
            }
            activeController = chosen
            try {
                chosen?.registerCallback(controllerCallback, mainHandler)
            } catch (_: Throwable) {
            }
        }
        emitFromController(activeController)
    }

    private fun hasTitleOrArtist(meta: MediaMetadata?): Boolean {
        if (meta == null) return false
        val title = meta.getString(MediaMetadata.METADATA_KEY_DISPLAY_TITLE)
            ?: meta.getString(MediaMetadata.METADATA_KEY_TITLE)
        val artist = meta.getString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE)
            ?: meta.getString(MediaMetadata.METADATA_KEY_ARTIST)
            ?: meta.getString(MediaMetadata.METADATA_KEY_ALBUM_ARTIST)
        return !title.isNullOrBlank() || !artist.isNullOrBlank()
    }

    private fun emitFromController(ctrl: MediaController?) {
        val meta = ctrl?.metadata
        if (ctrl == null || meta == null) {
            onUpdate(null)
            return
        }
        val title = (meta.getString(MediaMetadata.METADATA_KEY_DISPLAY_TITLE)
            ?: meta.getString(MediaMetadata.METADATA_KEY_TITLE)
            ?: "").trim()
        val artist = (meta.getString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE)
            ?: meta.getString(MediaMetadata.METADATA_KEY_ARTIST)
            ?: meta.getString(MediaMetadata.METADATA_KEY_ALBUM_ARTIST)
            ?: "").trim()
        if (title.isEmpty() && artist.isEmpty()) {
            onUpdate(null)
            return
        }

        val durationMs = meta.getLong(MediaMetadata.METADATA_KEY_DURATION).coerceAtLeast(0L)
        val state = ctrl.playbackState
        val isPlaying = state?.state == PlaybackState.STATE_PLAYING
        var posMs = (state?.position ?: 0L).coerceAtLeast(0L)
        if (isPlaying && state != null && state.lastPositionUpdateTime > 0L) {
            val deltaMs = (SystemClock.elapsedRealtime() - state.lastPositionUpdateTime).coerceAtLeast(0L)
            posMs += (deltaMs * state.playbackSpeed).toLong()
        }
        if (durationMs > 0L) {
            posMs = posMs.coerceAtMost(durationMs)
        }

        val artBmp = meta.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART)
            ?: meta.getBitmap(MediaMetadata.METADATA_KEY_ART)
            ?: meta.getBitmap(MediaMetadata.METADATA_KEY_DISPLAY_ICON)
        val luma = downsampleArtworkLuma(artBmp)

        onUpdate(
            NowPlayingSnapshot(
                title = title,
                artist = artist,
                elapsedSecs = posMs / 1000.0f,
                durationSecs = durationMs / 1000.0f,
                isPlaying = isPlaying,
                artworkLuma = luma,
            ),
        )
    }
}
