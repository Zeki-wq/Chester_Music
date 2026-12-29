package com.chester.music

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors

class ChesterMediaService : Service() {

    companion object {
        @Volatile
        var isRunning: Boolean = false

        const val CHANNEL_ID = "chester_playback"
        const val NOTIFICATION_ID = 41720

        const val ACTION_UPDATE = "com.chester.music.ACTION_UPDATE"
        const val ACTION_PREV = "com.chester.music.ACTION_PREV"
        const val ACTION_TOGGLE = "com.chester.music.ACTION_TOGGLE"
        const val ACTION_NEXT = "com.chester.music.ACTION_NEXT"
        const val ACTION_STOP = "com.chester.music.ACTION_STOP"

        const val EXTRA_TITLE = "title"
        const val EXTRA_ARTIST = "artist"
        const val EXTRA_ALBUM = "album"
        const val EXTRA_THUMB = "thumb"
        const val EXTRA_PLAYING = "playing"
        const val EXTRA_DURATION_MS = "durationMs"
        const val EXTRA_POSITION_MS = "positionMs"
    }

    private var mediaSession: MediaSession? = null
    private lateinit var notificationManager: NotificationManager
    private var noisyReceiverRegistered: Boolean = false

    private val artExecutor = Executors.newSingleThreadExecutor()
    private val mainHandler = Handler(Looper.getMainLooper())

    private var curTitle: String = "Chester Music"
    private var curArtist: String = ""
    private var curAlbum: String = "Chester Music"
    private var curThumbUrl: String = ""
    private var curPlaying: Boolean = false
    private var curDurationMs: Long = 0L
    private var curPositionMs: Long = 0L

    private var cachedArtUrl: String = ""
    private var cachedBitmap: Bitmap? = null
    private var isForeground: Boolean = false

    // Pause cleanly when Bluetooth/wired headphones disconnect (does NOT interfere with WebView AudioFocus)
    private val becomingNoisyReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY && curPlaying) {
                MainActivity.dispatchMediaAction("pause")
            }
        }
    }

    override fun onCreate() {
        super.onCreate()
        isRunning = true
        notificationManager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        ensureChannel()

        try {
            val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                registerReceiver(becomingNoisyReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
            } else {
                registerReceiver(becomingNoisyReceiver, filter)
            }
            noisyReceiverRegistered = true
        } catch (_: Exception) {
        }

        // NOTE: Do NOT call AudioManager.requestAudioFocus() here — Android WebView's Chromium
        // audio engine manages AudioFocus natively for <audio>. Requesting focus from this Service
        // steals focus from our own WebView and immediately pauses playback!
        val session = MediaSession(this, "ChesterMusicSession")
        session.setCallback(object : MediaSession.Callback() {
            override fun onPlay() {
                MainActivity.dispatchMediaAction("play")
            }

            override fun onPause() {
                MainActivity.dispatchMediaAction("pause")
            }

            override fun onSkipToNext() {
                MainActivity.dispatchMediaAction("next")
            }

            override fun onSkipToPrevious() {
                MainActivity.dispatchMediaAction("prev")
            }

            override fun onSeekTo(pos: Long) {
                curPositionMs = pos.coerceAtLeast(0L)
                updateSessionPlaybackState()
                MainActivity.dispatchMediaAction("seek", curPositionMs / 1000.0)
            }

            override fun onStop() {
                MainActivity.dispatchMediaAction("stop")
                stopSelfCleanly()
            }
        })
        session.isActive = true
        mediaSession = session
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_PREV -> {
                MainActivity.dispatchMediaAction("prev")
                return START_NOT_STICKY
            }
            ACTION_TOGGLE -> {
                MainActivity.dispatchMediaAction("toggle")
                return START_NOT_STICKY
            }
            ACTION_NEXT -> {
                MainActivity.dispatchMediaAction("next")
                return START_NOT_STICKY
            }
            ACTION_STOP -> {
                MainActivity.dispatchMediaAction("stop")
                stopSelfCleanly()
                return START_NOT_STICKY
            }
            ACTION_UPDATE -> {
                val title = intent.getStringExtra(EXTRA_TITLE) ?: ""
                val artist = intent.getStringExtra(EXTRA_ARTIST) ?: ""
                val album = intent.getStringExtra(EXTRA_ALBUM) ?: "Chester Music"
                val thumb = intent.getStringExtra(EXTRA_THUMB) ?: ""
                val playing = intent.getBooleanExtra(EXTRA_PLAYING, false)
                val durationMs = intent.getLongExtra(EXTRA_DURATION_MS, 0L).coerceAtLeast(0L)
                val positionMs = intent.getLongExtra(EXTRA_POSITION_MS, 0L).coerceAtLeast(0L)

                if (title.isBlank()) {
                    stopSelfCleanly()
                    return START_NOT_STICKY
                }

                val thumbChanged = thumb != curThumbUrl
                curTitle = title
                curArtist = artist
                curAlbum = album.ifBlank { "Chester Music" }
                curThumbUrl = thumb
                curPlaying = playing
                curDurationMs = durationMs
                curPositionMs = positionMs

                if (thumbChanged && thumb != cachedArtUrl) {
                    cachedBitmap = null
                    fetchArtworkAsync(thumb)
                }

                updateSessionMetadata()
                updateSessionPlaybackState()
                postNotification()
            }
            else -> {
                if (curTitle.isNotBlank()) {
                    postNotification()
                }
            }
        }
        return START_NOT_STICKY
    }

    private fun ensureChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Müzik Oynatma",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Çalan şarkı ve kilit ekranı kontrolleri"
                setShowBadge(false)
                lockscreenVisibility = Notification.VISIBILITY_PUBLIC
            }
            notificationManager.createNotificationChannel(channel)
        }
    }

    private fun updateSessionMetadata() {
        val session = mediaSession ?: return
        val builder = MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, curTitle)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, curArtist)
            .putString(MediaMetadata.METADATA_KEY_ALBUM, curAlbum)
        if (curDurationMs > 0L) {
            builder.putLong(MediaMetadata.METADATA_KEY_DURATION, curDurationMs)
        }
        cachedBitmap?.let { bmp ->
            builder.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, bmp)
            builder.putBitmap(MediaMetadata.METADATA_KEY_ART, bmp)
        }
        session.setMetadata(builder.build())
    }

    private fun updateSessionPlaybackState() {
        val session = mediaSession ?: return
        val actions = PlaybackState.ACTION_PLAY or
            PlaybackState.ACTION_PAUSE or
            PlaybackState.ACTION_PLAY_PAUSE or
            PlaybackState.ACTION_SKIP_TO_PREVIOUS or
            PlaybackState.ACTION_SKIP_TO_NEXT or
            PlaybackState.ACTION_SEEK_TO or
            PlaybackState.ACTION_STOP

        val stateCode = if (curPlaying) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED
        val speed = if (curPlaying) 1.0f else 0.0f

        val pbState = PlaybackState.Builder()
            .setActions(actions)
            .setState(stateCode, curPositionMs, speed)
            .build()
        session.setPlaybackState(pbState)
    }

    private fun buildNotification(): Notification {
        val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE

        val openIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val contentPi = PendingIntent.getActivity(this, 0, openIntent, piFlags)

        val prevPi = PendingIntent.getService(
            this,
            1,
            Intent(this, ChesterMediaService::class.java).setAction(ACTION_PREV),
            piFlags
        )
        val togglePi = PendingIntent.getService(
            this,
            2,
            Intent(this, ChesterMediaService::class.java).setAction(ACTION_TOGGLE),
            piFlags
        )
        val nextPi = PendingIntent.getService(
            this,
            3,
            Intent(this, ChesterMediaService::class.java).setAction(ACTION_NEXT),
            piFlags
        )

        val playPauseIcon = if (curPlaying) {
            android.R.drawable.ic_media_pause
        } else {
            android.R.drawable.ic_media_play
        }
        val playPauseLabel = if (curPlaying) "Duraklat" else "Oynat"

        val prevAction = Notification.Action.Builder(
            Icon.createWithResource(this, android.R.drawable.ic_media_previous),
            "Önceki",
            prevPi
        ).build()

        val toggleAction = Notification.Action.Builder(
            Icon.createWithResource(this, playPauseIcon),
            playPauseLabel,
            togglePi
        ).build()

        val nextAction = Notification.Action.Builder(
            Icon.createWithResource(this, android.R.drawable.ic_media_next),
            "Sonraki",
            nextPi
        ).build()

        val mediaStyle = Notification.MediaStyle()
            .setShowActionsInCompactView(0, 1, 2)
        mediaSession?.sessionToken?.let { token ->
            mediaStyle.setMediaSession(token)
        }

        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }

        builder
            .setSmallIcon(playPauseIcon)
            .setContentTitle(curTitle)
            .setContentText(curArtist)
            .setSubText(curAlbum)
            .setContentIntent(contentPi)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            .setOngoing(curPlaying)
            .setOnlyAlertOnce(true)
            .addAction(prevAction)
            .addAction(toggleAction)
            .addAction(nextAction)
            .setStyle(mediaStyle)

        cachedBitmap?.let { builder.setLargeIcon(it) }

        return builder.build()
    }

    private fun postNotification() {
        val notification = buildNotification()
        if (!isForeground) {
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    startForeground(
                        NOTIFICATION_ID,
                        notification,
                        ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
                    )
                } else {
                    startForeground(NOTIFICATION_ID, notification)
                }
                isForeground = true
                return
            } catch (_: Exception) {
            }
        }
        try {
            notificationManager.notify(NOTIFICATION_ID, notification)
        } catch (_: Exception) {
        }
    }

    private fun fetchArtworkAsync(urlStr: String) {
        if (urlStr.isBlank()) return
        artExecutor.execute {
            try {
                val conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 5000
                    readTimeout = 5000
                    doInput = true
                    setRequestProperty("User-Agent", "ChesterMusic/4.2")
                }
                conn.connect()
                if (conn.responseCode in 200..299) {
                    conn.inputStream.use { stream ->
                        val bmp = BitmapFactory.decodeStream(stream)
                        if (bmp != null) {
                            mainHandler.post {
                                if (curThumbUrl == urlStr) {
                                    cachedArtUrl = urlStr
                                    cachedBitmap = bmp
                                    updateSessionMetadata()
                                    postNotification()
                                }
                            }
                        }
                    }
                }
                conn.disconnect()
            } catch (_: Exception) {
            }
        }
    }

    private fun stopSelfCleanly() {
        if (isForeground) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                stopForeground(STOP_FOREGROUND_REMOVE)
            } else {
                @Suppress("DEPRECATION")
                stopForeground(true)
            }
            isForeground = false
        }
        try {
            notificationManager.cancel(NOTIFICATION_ID)
        } catch (_: Exception) {
        }
        stopSelf()
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        stopSelfCleanly()
        super.onTaskRemoved(rootIntent)
    }

    override fun onDestroy() {
        isRunning = false
        if (noisyReceiverRegistered) {
            try {
                unregisterReceiver(becomingNoisyReceiver)
            } catch (_: Exception) {
            }
            noisyReceiverRegistered = false
        }
        mediaSession?.isActive = false
        mediaSession?.release()
        mediaSession = null
        artExecutor.shutdownNow()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null
}
