package dev.shrimply.app

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner

internal class StreamingNotification(private val context: Context, private val owner: String) {
    private val manager = context.getSystemService(NotificationManager::class.java)
    private var shown = false

    fun update(streaming: Boolean) {
        if (!streaming) {
            if (shown) manager.cancel(owner, NotificationId)
            shown = false
            return
        }
        if (shown || !manager.areNotificationsEnabled()) return
        if (Build.VERSION.SDK_INT >= 33 &&
            context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) return
        val title = NativeI18n.text("Streaming live video", "{}")
        manager.createNotificationChannel(NotificationChannel(Channel, title, NotificationManager.IMPORTANCE_LOW))
        val editor = PendingIntent.getActivity(context, 0,
            Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE)
        val notification = Notification.Builder(context, Channel)
            .setSmallIcon(R.drawable.shrimply_monochrome)
            .setContentTitle(title)
            .setContentIntent(editor)
            .setOngoing(true)
            .build()
        manager.notify(owner, NotificationId, notification)
        shown = true
    }

    private companion object {
        const val Channel = "live-streaming"
        const val NotificationId = 3
    }
}

@Composable
internal fun StreamingNotificationPermission(timeline: TimelineSession) {
    if (Build.VERSION.SDK_INT < 33) return
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val streaming by remember(timeline) {
        derivedStateOf { timeline.snapshot.value.optJSONObject("playback")?.optBoolean("streaming_video") == true }
    }
    val permission = Manifest.permission.POST_NOTIFICATIONS
    val request = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        timeline.refreshStreamingNotification()
    }
    LaunchedEffect(streaming, lifecycle) {
        if (!streaming) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            if (context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED) {
                timeline.refreshStreamingNotification()
                return@repeatOnLifecycle
            }
            val preferences = context.getSharedPreferences("streaming", Context.MODE_PRIVATE)
            if (!preferences.getBoolean("notification_permission_requested", false)) {
                preferences.edit().putBoolean("notification_permission_requested", true).apply()
                request.launch(permission)
            }
        }
    }
}
