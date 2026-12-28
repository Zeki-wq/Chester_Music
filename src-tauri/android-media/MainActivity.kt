package com.chester.music

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import java.lang.ref.WeakReference

class MainActivity : TauriActivity() {

    companion object {
        private var webViewRef: WeakReference<WebView>? = null

        fun dispatchMediaAction(action: String, value: Double = -1.0) {
            val wv = webViewRef?.get() ?: return
            val js = if (value >= 0.0) {
                "window.__chesterNativeMedia && window.__chesterNativeMedia('$action', $value);"
            } else {
                "window.__chesterNativeMedia && window.__chesterNativeMedia('$action');"
            }
            wv.post {
                try {
                    wv.evaluateJavascript(js, null)
                } catch (_: Exception) {
                }
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        requestNotificationPermissionIfNeeded()

        // Intercept Android system back button / edge-swipe gesture so it navigates cleanly
        // inside Chester Music (closes sheets/modals/Now Playing -> previous view -> Home -> background without killing playback!)
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                val wv = webViewRef?.get()
                if (wv == null) {
                    moveTaskToBack(true)
                    return
                }
                wv.evaluateJavascript(
                    "(function(){ return window.__chesterHandleBack ? window.__chesterHandleBack() : 'exit'; })()"
                ) { raw ->
                    val res = raw?.trim()?.trim('"') ?: "exit"
                    if (res != "handled") {
                        moveTaskToBack(true)
                    }
                }
            }
        })
    }

    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        webViewRef = WeakReference(webView)
        webView.settings.mediaPlaybackRequiresUserGesture = false
        webView.addJavascriptInterface(ChesterMediaBridge(applicationContext), "ChesterAndroid")
    }

    override fun onDestroy() {
        try {
            stopService(Intent(this, ChesterMediaService::class.java))
        } catch (_: Exception) {
        }
        super.onDestroy()
    }

    private fun requestNotificationPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1001)
            }
        }
    }

    private class ChesterMediaBridge(private val ctx: Context) {
        @JavascriptInterface
        fun updateMedia(
            title: String,
            artist: String,
            album: String,
            thumbnail: String,
            isPlaying: Boolean,
            durationMs: Long,
            positionMs: Long
        ) {
            val intent = Intent(ctx, ChesterMediaService::class.java).apply {
                action = ChesterMediaService.ACTION_UPDATE
                putExtra(ChesterMediaService.EXTRA_TITLE, title)
                putExtra(ChesterMediaService.EXTRA_ARTIST, artist)
                putExtra(ChesterMediaService.EXTRA_ALBUM, album)
                putExtra(ChesterMediaService.EXTRA_THUMB, thumbnail)
                putExtra(ChesterMediaService.EXTRA_PLAYING, isPlaying)
                putExtra(ChesterMediaService.EXTRA_DURATION_MS, durationMs)
                putExtra(ChesterMediaService.EXTRA_POSITION_MS, positionMs)
            }
            try {
                if (ChesterMediaService.isRunning || Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
                    ctx.startService(intent)
                } else {
                    ctx.startForegroundService(intent)
                }
            } catch (_: Exception) {
                try {
                    ctx.startService(intent)
                } catch (_: Exception) {
                }
            }
        }

        @JavascriptInterface
        fun clearMedia() {
            try {
                ctx.stopService(Intent(ctx, ChesterMediaService::class.java))
            } catch (_: Exception) {
            }
        }
    }
}
