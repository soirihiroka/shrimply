package dev.shrimply.app

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.IBinder
import android.os.PowerManager
import android.provider.Settings
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.withTimeoutOrNull

/** Keeps consented camera and microphone capture active when the editor is hidden. */
class InputRecordingService : Service() {
    companion object {
        private const val Channel = "input-recording"
        private const val NotificationId = 2
        private const val StartTimeoutMs = 5_000L
        private data class Capture(val type: Int, val ready: CompletableDeferred<Unit>)
        private val captures = mutableMapOf<String, Capture>()
        private var service: InputRecordingService? = null

        internal suspend fun acquire(context: Context, id: String, type: Int) {
            val capture = Capture(type, CompletableDeferred())
            val existing = captures.putIfAbsent(id, capture)
            try {
                if (existing == null) {
                    context.startForegroundService(Intent(context, InputRecordingService::class.java))
                }
                checkNotNull(withTimeoutOrNull(StartTimeoutMs) { (existing ?: capture).ready.await() }) {
                    "Could not start background recording"
                }
            } catch (error: Exception) {
                if (existing == null) release(id)
                throw error
            }
        }

        internal fun hasCapture(id: String): Boolean = captures[id]?.ready?.isCompleted == true

        internal fun release(id: String) {
            captures.remove(id)?.ready?.cancel() ?: return
            if (captures.isEmpty()) service?.stopSelf()
        }

        internal fun releaseOwner(owner: String) {
            captures.keys.filter { it.startsWith("$owner:") }.forEach(::release)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        service = this
        if (captures.isEmpty()) {
            stopSelf(startId)
            return START_NOT_STICKY
        }
        val sessions = captures.values.toList()
        val pending = sessions.filterNot { it.ready.isCompleted }
        try {
            val title = NativeI18n.text("Recording", "{}")
            val notificationManager = getSystemService(NotificationManager::class.java)
            notificationManager.createNotificationChannel(NotificationChannel(Channel, title, NotificationManager.IMPORTANCE_LOW))
            val editor = PendingIntent.getActivity(this, NotificationId,
                Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
            val notification = Notification.Builder(this, Channel)
                .setSmallIcon(R.drawable.shrimply_monochrome)
                .setContentTitle(title)
                .setContentIntent(editor)
                .setOngoing(true)
                .build()
            startForeground(NotificationId, notification, sessions.fold(0) { types, capture -> types or capture.type })
            pending.forEach { it.ready.complete(Unit) }
        } catch (error: Exception) {
            pending.forEach { it.ready.completeExceptionally(error) }
            if (pending.size == sessions.size) stopSelf(startId)
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        if (service === this) service = null
        super.onDestroy()
    }
}

/** Ask once after a recording starts, when protecting it from device power restrictions is relevant. */
internal fun requestBackgroundRecordingPermission(activity: Activity) {
    val power = activity.getSystemService(PowerManager::class.java)
    if (power.isIgnoringBatteryOptimizations(activity.packageName)) return
    val preferences = activity.getPreferences(Context.MODE_PRIVATE)
    val requested = "background_recording_permission_requested"
    if (preferences.getBoolean(requested, false)) return
    val request = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
        Uri.fromParts("package", activity.packageName, null))
    val launched = runCatching { activity.startActivity(request) }
        .recoverCatching { activity.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) }
    if (launched.isSuccess) preferences.edit().putBoolean(requested, true).apply()
}
