package dev.taktlicht.dream

import android.service.notification.NotificationListenerService

/**
 * Minimal `NotificationListenerService` required by Android's `MediaSessionManager.getActiveSessions`
 * so Taktlicht can read live track title, artist, progress, and album art from active media apps
 * (Spotify, YouTube Music, Plexamp, etc.) — including while the screen is locked.
 *
 * Taktlicht never reads or stores personal notifications; this service exists solely as the
 * component token required by Android's MediaSession API.
 */
class TaktlichtMediaListenerService : NotificationListenerService()
