package dev.shrimply.app

import android.content.Context
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.fonts.SystemFonts
import android.graphics.text.TextRunShaper
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.DocumentsContract
import android.view.Choreographer
import android.view.KeyEvent
import android.view.Surface
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.unit.DpOffset
import kotlinx.coroutines.suspendCancellableCoroutine
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference
import java.util.concurrent.atomic.AtomicLong
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

internal interface TimelineListener {
    fun changed(payload: String)
    fun requestFrame()
}

internal object NativeTimeline {
    init { System.loadLibrary("shrimply_android") }
    val fontResources: String by lazy {
        val paint = Paint().apply { typeface = Typeface.SANS_SERIF }
        val sans = TextRunShaper.shapeTextRun("A", 0, 1, 0, 1, 0f, 0f, false, paint).getFont(0)
        val file = requireNotNull(sans.file)
        val directories = (SystemFonts.getAvailableFonts()
            .mapNotNull { it.file?.parent } + requireNotNull(file.parent)).distinct().sorted()
        JSONObject()
            .put("directories", JSONArray(directories))
            .put("sans_serif", JSONArray(listOf(file.absolutePath, sans.ttcIndex)))
            .toString()
    }
    val videoEncoderNames: String by lazy {
        val names = JSONObject()
        for ((kind, hardware) in listOf("hardware" to true, "software" to false)) {
            names.put(kind, JSONArray(listOf("video/avc", "video/hevc").map { mime ->
                videoEncoders(mime, hardware).firstOrNull()?.first?.name ?: JSONObject.NULL
            }))
        }
        names.toString()
    }
    external fun initialize(application: android.content.Context, config: String, cache: String, fonts: String, videoEncoderNames: String)
    external fun throughput(path: String, scene: String, frames: Int): String
    external fun create(stress: Boolean, benchmark: Boolean, files: ProjectFiles, listener: TimelineListener): Long
    external fun listProjects(includeRemote: Boolean): String
    external fun about(): String
    external fun request(handle: Long, request: String, descriptor: Int): String
    external fun surface(handle: Long, role: Int, surface: Surface?, width: Int, height: Int, density: Float, visible: Boolean)
    external fun visible(handle: Long, role: Int, visible: Boolean)
    external fun resize(handle: Long, role: Int, width: Int, height: Int, coalesce: Boolean)
    external fun active(handle: Long, active: Boolean)
    external fun frame(handle: Long)
    external fun recordShortcut(key: Int, character: Int, modifiers: Int): String
    external fun input(handle: Long, role: Int, batch: FloatArray): Boolean
    external fun dragOver(handle: Long, payload: String, x: Float, y: Float, files: Boolean)
    external fun destroy(handle: Long)

    fun exportDocument(context: Context, destination: String, mime: String, filename: String): ExportDocument {
        val resolver = context.contentResolver
        val uri = Uri.parse(destination)
        val document = if (filename.isEmpty()) uri else {
            val folder = DocumentsContract.buildDocumentUriUsingTree(uri, DocumentsContract.getTreeDocumentId(uri))
            checkNotNull(DocumentsContract.createDocument(resolver, folder, mime, filename)) { "Could not create '$filename'." }
        }
        return ExportDocument(resolver, document, filename.isNotEmpty())
    }
}

/** Project I/O runs on one executor. Rendering and exact playback belong to Rust.
 * Lifecycle surface release remains synchronous; a closed handle is never reused.
 */
internal class TimelineSession(context: Context, stress: Boolean, benchmark: Boolean, projects: ProjectFiles) : AutoCloseable {
    val identity = java.util.UUID.randomUUID().toString()
    val snapshot = mutableStateOf(JSONObject())
    private val streamingNotification = StreamingNotification(context, identity)
    var menuOrigin = DpOffset.Zero
    private val main = Handler(Looper.getMainLooper())
    private val executor = Executors.newSingleThreadExecutor()
    private val closed = AtomicBoolean(false)
    private val surfaceRoles = java.util.concurrent.ConcurrentHashMap.newKeySet<Int>()
    private val latest = AtomicReference<String?>(null)
    private val posted = AtomicBoolean(false)
    private val update = object : Runnable {
        override fun run() {
            if (closed.get()) { latest.set(null); posted.set(false); return }
            latest.getAndSet(null)?.let {
                val event = JSONObject(it)
                streamingNotification.update(event.optJSONObject("playback")?.optBoolean("streaming_video") == true)
                snapshot.value = event
            }
            posted.set(false)
            // A producer can race with the clear above; exactly one side posts.
            if (latest.get() != null && posted.compareAndSet(false, true)) main.post(this)
        }
    }
    private val displayFrame = Choreographer.FrameCallback { drawFrame() }
    private val handle = AtomicLong(NativeTimeline.create(stress, benchmark, projects, object : TimelineListener {
        override fun changed(payload: String) {
            if (!closed.get()) {
                latest.set(payload)
                if (posted.compareAndSet(false, true)) main.post(update)
            }
        }

        override fun requestFrame() {
            main.post {
                if (!closed.get()) Choreographer.getInstance().postFrameCallback(displayFrame)
            }
        }
    }))

    private fun drawFrame() {
        val current = handle.get()
        if (current != 0L) NativeTimeline.frame(current)
    }

    suspend fun request(command: JSONObject): JSONObject = request(command.getString("op"),
        *command.keys().asSequence().filter { it != "op" }.map { it to command.get(it) }.toList().toTypedArray())

    suspend fun request(operation: String, vararg arguments: Pair<String, Any>, descriptor: java.io.FileDescriptor? = null): JSONObject = suspendCancellableCoroutine { continuation ->
        val request = JSONObject().put("op", operation)
        arguments.forEach { (key, value) -> request.put(key, value) }
        executor.execute {
            try {
                val current = handle.get()
                check(current != 0L) { "The editor session is closed." }
                // Transfer a duplicate: scoped-storage grants permit reading the
                // descriptor but need not permit reopening its /proc path.
                val owned = descriptor?.let { android.os.ParcelFileDescriptor.dup(it) }
                val response = JSONObject(NativeTimeline.request(current, request.toString(), owned?.detachFd() ?: -1))
                check(response.getBoolean("ok")) { response.optString("error", "The project operation failed.") }
                val result = response.optJSONObject("result") ?: JSONObject()
                if (continuation.isActive) continuation.resume(result)
            } catch (error: Exception) {
                if (continuation.isActive) continuation.resumeWithException(error)
            }
        }
    }
    fun surface(role: Int, surface: Surface?, width: Int, height: Int, density: Float, visible: Boolean = role < 2) {
        val current = handle.get()
        if (current != 0L) {
            if (surface == null) surfaceRoles.remove(role) else surfaceRoles.add(role)
            NativeTimeline.surface(current, role, surface, width, height, density, visible)
        }
    }
    fun visible(role: Int, visible: Boolean) {
        val current = handle.get()
        if (current != 0L) NativeTimeline.visible(current, role, visible)
    }
    fun resize(role: Int, width: Int, height: Int, coalesce: Boolean = false) {
        val current = handle.get()
        if (current != 0L) NativeTimeline.resize(current, role, width, height, coalesce)
    }
    fun active(active: Boolean) {
        val current = handle.get()
        if (current != 0L) NativeTimeline.active(current, active)
    }
    fun refreshStreamingNotification() {
        streamingNotification.update(snapshot.value.optJSONObject("playback")?.optBoolean("streaming_video") == true)
    }
    fun input(batch: FloatArray, role: Int = 0): Boolean {
        val current = handle.get()
        return current != 0L && NativeTimeline.input(current, role, batch)
    }
    fun dragOver(payload: String, position: Offset, files: Boolean = false) {
        val current = handle.get()
        if (current != 0L) NativeTimeline.dragOver(current, payload, position.x, position.y, files)
    }
    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        streamingNotification.update(false)
        ScreenRecordingService.stopOwner(identity)
        InputRecordingService.releaseOwner(identity)
        latest.set(null)
        main.removeCallbacks(update)
        main.post { Choreographer.getInstance().removeFrameCallback(displayFrame) }
        val closing = handle.getAndSet(0)
        if (closing == 0L) return
        // Surface release acknowledges on the Vulkan worker, independently of queued imports.
        for (role in surfaceRoles) NativeTimeline.surface(closing, role, null, 0, 0, 1f, false)
        surfaceRoles.clear()
        executor.execute { NativeTimeline.destroy(closing) }
        executor.shutdown()
    }
}

internal fun KeyEvent.shortcutModifiers(): Int =
    (if (isShiftPressed) 4 else 0) or (if (isCtrlPressed) 8 else 0) or
        (if (isAltPressed) 16 else 0) or (if (isMetaPressed) 32 else 0)

internal fun KeyEvent.shortcutCharacter(): Int =
    getUnicodeChar(metaState and (KeyEvent.META_CTRL_MASK or KeyEvent.META_ALT_MASK or KeyEvent.META_META_MASK).inv())
