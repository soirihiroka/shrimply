package dev.shrimply.app

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Process
import android.util.Log
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.FileProvider
import java.io.File
import java.time.Duration
import java.time.Instant
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private const val DUMP_LIMIT = 8 * 1024 * 1024

internal object CrashDumps {
    private var installed = false

    @Synchronized
    fun install(context: Context) {
        if (installed) return
        installed = true
        val config = File(context.filesDir, "config").apply { mkdirs() }
        val pending = File(config, "managed-crash-${Process.myPid()}.txt")
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            runCatching {
                pending.writeText("Thread: ${thread.name}\n${error.stackTraceToString()}")
            }
            previous?.uncaughtException(thread, error)
        }
        runCatching {
            val info = context.packageManager.getPackageInfo(context.packageName, PackageManager.PackageInfoFlags.of(0))
            val version = "${info.versionName} (${info.longVersionCode})".encodeToByteArray()
            context.getSystemService(ActivityManager::class.java).setProcessStateSummary(version.take(128).toByteArray())
        }.onFailure { Log.w("Shrimply", "Could not record the crash report version", it) }
    }

    data class Dump(val timestamp: Long, val summary: String, val file: File)

    @Synchronized
    fun latest(context: Context): Dump? {
        val lastShown = preferences(context).getLong("last_shown", 0)
        val exit = context.getSystemService(ActivityManager::class.java)
            .getHistoricalProcessExitReasons(context.packageName, 0, 0)
            .firstOrNull { it.timestamp > lastShown && it.processName == context.applicationInfo.processName &&
                (it.reason == ApplicationExitInfo.REASON_CRASH || it.reason == ApplicationExitInfo.REASON_CRASH_NATIVE) }
            ?: return null
        val directory = File(context.filesDir, "crash-reports").apply { mkdirs() }
        val file = File(directory, "shrimply-crash-${exit.timestamp}-${exit.pid}.zip")
        if (file.isFile) {
            val summary = ZipFile(file).use { archive ->
                archive.getInputStream(archive.getEntry("dump.txt")).bufferedReader().use { it.readText() }
            }
            return Dump(exit.timestamp, summary, file)
        }
        val config = File(context.filesDir, "config")
        val traceWindow = exit.timestamp - Duration.ofMinutes(1).toMillis()..exit.timestamp
        val pending = listOf(File(config, "managed-crash-${exit.pid}.txt"), File(config, "native-crash-${exit.pid}.txt"))
            .filter { it.isFile && it.lastModified() in traceWindow }
        val trace = if (exit.reason == ApplicationExitInfo.REASON_CRASH_NATIVE) runCatching {
            exit.traceInputStream?.use { it.readNBytes(DUMP_LIMIT + 1).takeIf { bytes -> bytes.size <= DUMP_LIMIT } }
        }.getOrNull() else null
        val summary = buildString {
            appendLine("Shrimply ${exit.processStateSummary?.decodeToString().orEmpty()}")
            appendLine("Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})")
            appendLine("Time: ${Instant.ofEpochMilli(exit.timestamp)}")
            appendLine("PID: ${exit.pid}")
            appendLine("Exit: ${if (exit.reason == ApplicationExitInfo.REASON_CRASH_NATIVE) "native crash" else "managed crash"} (${exit.status})")
            exit.description?.let { appendLine(it) }
            if (trace != null) appendLine("Android native crash trace: native-tombstone.pb")
            for (file in pending) {
                runCatching { file.inputStream().use { it.readNBytes(DUMP_LIMIT).decodeToString() } }
                    .onSuccess { appendLine(); appendLine(it) }
            }
        }
        val temporary = File.createTempFile(".crash-", ".tmp", directory)
        try {
            ZipOutputStream(temporary.outputStream().buffered()).use { zip ->
                zip.putNextEntry(ZipEntry("dump.txt"))
                zip.write(summary.encodeToByteArray())
                zip.closeEntry()
                if (trace != null) {
                    zip.putNextEntry(ZipEntry("native-tombstone.pb"))
                    zip.write(trace)
                    zip.closeEntry()
                }
            }
            check(temporary.renameTo(file)) { "Could not save the crash dump" }
            pending.forEach { it.delete() }
        } finally {
            temporary.delete()
        }
        return Dump(exit.timestamp, summary, file)
    }

    fun acknowledge(context: Context, dump: Dump) {
        preferences(context).edit().putLong("last_shown", dump.timestamp).apply()
    }

    private fun preferences(context: Context) = context.getSharedPreferences("crash-dumps", Context.MODE_PRIVATE)
}

@Composable
internal fun CrashDumpPrompt() {
    val context = LocalContext.current
    var pending by remember { mutableStateOf<CrashDumps.Dump?>(null) }
    LaunchedEffect(context) {
        pending = withContext(Dispatchers.IO) {
            runCatching { CrashDumps.latest(context.applicationContext) }
                .onFailure { Log.w("Shrimply", "Could not save the crash dump", it) }.getOrNull()
        }
    }
    val dump = pending ?: return
    var open by remember(dump) { mutableStateOf(false) }
    var shareFailure by remember(dump) { mutableStateOf(false) }
    val shareLabel = tr("Share Dump")
    val close = {
        CrashDumps.acknowledge(context, dump)
        pending = null
    }
    AlertDialog(
        onDismissRequest = close,
        title = { Text(tr(if (open) "Crash Dump" else "Editor Stopped Unexpectedly")) },
        text = {
            if (open) SelectionContainer {
                Text(dump.summary, Modifier.verticalScroll(rememberScrollState()))
            } else Text(tr("A crash dump was saved on this device."))
        },
        dismissButton = { TextButton(onClick = close) { Text(tr("Close")) } },
        confirmButton = {
            TextButton(onClick = {
                if (!open) open = true
                else runCatching {
                    val uri = FileProvider.getUriForFile(context, context.packageName + ".preview-images", dump.file)
                    val share = Intent(Intent.ACTION_SEND).apply {
                        type = "application/zip"
                        putExtra(Intent.EXTRA_STREAM, uri)
                        clipData = ClipData.newUri(context.contentResolver, dump.file.name, uri)
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    }
                    context.startActivity(Intent.createChooser(share, shareLabel))
                }.onFailure { shareFailure = true }
            }) { Text(if (open) shareLabel else tr("Show Dump")) }
        },
    )
    if (shareFailure) AlertDialog(
        onDismissRequest = { shareFailure = false },
        text = { Text(tr("Could not share the crash dump.")) },
        confirmButton = { TextButton(onClick = { shareFailure = false }) { Text(tr("Close")) } },
    )
}
