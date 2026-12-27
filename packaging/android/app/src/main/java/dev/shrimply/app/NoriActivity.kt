package dev.shrimply.app

import android.app.NativeActivity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Rect
import android.media.MediaCodecList
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsAnimation
import android.view.WindowInsetsController
import android.webkit.MimeTypeMap
import android.widget.Toast
import android.window.BackEvent
import android.window.OnBackAnimationCallback
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import androidx.core.content.FileProvider
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.CompletableFuture

// Each winit event loop owns one activity and one process.
open class NoriActivity : NativeActivity() {
    // Rust resolves /data/user/0 to /data/data before publishing a save.
    // Both the project binding and export lookup must use the same paths.
    private val projects by lazy { File(filesDir, "projects").apply { mkdirs() }.canonicalFile }
    private val outputs = java.util.concurrent.ConcurrentHashMap<File, Uri>()
    private val clipboard by lazy { requireNotNull(getSystemService(ClipboardManager::class.java)) }
    private var pending: CompletableFuture<String?>? = null
    @Volatile private var nextDialog: String? = null
    @Volatile private var fullscreen = false
    @Volatile private var windowInsets = IntArray(7)
    private var login: NoriLogin? = null
    external fun loginEdit(data: String)
    private var backCallback: OnBackInvokedCallback? = null

    val motion by lazy { NoriMotion(this) }

    override fun onCreate(state: Bundle?) {
        initialize(applicationContext, File(filesDir, "config").absolutePath,
            cacheDir.absolutePath, fontResources, videoEncoderNames)
        super.onCreate(state)
        window.setDecorFitsSystemWindows(false)
        val decor = window.decorView
        window.applySystemBarsAppearance(resources.configuration.isNightModeActive)
        // As in Compose WindowInsets.android.kt, onApply receives the destination
        // before the first animated frame. Resize Nori from the live IME edge.
        var imeAnimation: WindowInsetsAnimation? = null
        decor.setWindowInsetsAnimationCallback(object : WindowInsetsAnimation.Callback(
            WindowInsetsAnimation.Callback.DISPATCH_MODE_CONTINUE_ON_SUBTREE
        ) {
            override fun onPrepare(animation: WindowInsetsAnimation) {
                if (animation.typeMask and WindowInsets.Type.ime() != 0) imeAnimation = animation
            }

            override fun onProgress(
                insets: WindowInsets,
                runningAnimations: MutableList<WindowInsetsAnimation>,
            ): WindowInsets {
                if (imeAnimation != null) dispatchInsets(decor, insets)
                return insets
            }

            override fun onEnd(animation: WindowInsetsAnimation) {
                if (animation !== imeAnimation) return
                imeAnimation = null
                decor.requestApplyInsets()
            }
        })
        decor.setOnApplyWindowInsetsListener { view, insets ->
            if (imeAnimation == null) dispatchInsets(view, insets)
            view.onApplyWindowInsets(insets)
        }
        decor.addOnLayoutChangeListener { view, left, top, right, bottom, oldLeft, oldTop, oldRight, oldBottom ->
            if (right - left != oldRight - oldLeft || bottom - top != oldBottom - oldTop) {
                view.requestApplyInsets()
            }
        }
        decor.requestApplyInsets()
    }

    private external fun initialize(
        application: Context,
        config: String,
        cache: String,
        fonts: String,
        videoEncoderNames: String,
    )

    external fun cameraEvent(token: Long, message: String, value: Long)
    external fun cameraPacket(token: Long, ptsUs: Long, rotation: Int, keyframe: Boolean, data: ByteArray): Boolean
    private var camera: LiveCamera? = null

    private fun cameraCommand(command: JSONObject) {
        val token = command.getLong("token")
        val value = command.getString("value")
        val action = command.getString("action")
        if (action == "open") {
            if (isFinishing || isDestroyed || !window.decorView.isShown) {
                cameraEvent(token, "error:Open the editor to use the camera", 0)
                return
            }
            camera?.close()
            camera = LiveCamera(this, token, value)
            if (checkSelfPermission(android.Manifest.permission.CAMERA) == android.content.pm.PackageManager.PERMISSION_GRANTED) {
                camera?.open()
            } else {
                requestPermissions(arrayOf(android.Manifest.permission.CAMERA), CAMERA_PERMISSION)
            }
        } else {
            val current = camera?.takeIf { it.token == token } ?: return
            when (action) {
                "record" -> current.record(File(value))
                "finish" -> current.finish()
                "close" -> { current.close(); camera = null }
            }
        }
    }

    override fun onRequestPermissionsResult(request: Int, permissions: Array<out String>, results: IntArray) {
        super.onRequestPermissionsResult(request, permissions, results)
        if (request == CAMERA_PERMISSION) camera?.open()
    }

    override fun onStop() {
        camera?.let {
            it.close()
            cameraEvent(it.token, "error:Camera stopped while the editor was in the background", 0)
        }
        camera = null
        super.onStop()
    }

    private external fun frameReady()
    fun requestFrame() = window.decorView.postOnAnimation { frameReady() }
    private external fun requestBack()
    private external fun backProgress(progress: Float, swipeEdge: Int, touchY: Float)
    private external fun backCancel()
    private external fun setWindowInsets(
        left: Int,
        top: Int,
        right: Int,
        bottom: Int,
        captionLeading: Int,
        captionTrailing: Int,
        captionHeight: Int,
    )
    private external fun themeChanged()

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        themeChanged()
    }

    private fun setBackIntercept(intercept: Boolean) {
        if (intercept) {
            if (backCallback != null) return
            val callback = if (Build.VERSION.SDK_INT >= 34) {
                object : OnBackAnimationCallback {
                    override fun onBackStarted(event: BackEvent) =
                        backProgress(event.progress, event.swipeEdge, event.touchY)
                    override fun onBackProgressed(event: BackEvent) =
                        backProgress(event.progress, event.swipeEdge, event.touchY)
                    override fun onBackCancelled() = backCancel()
                    override fun onBackInvoked() = requestBack()
                }
            } else {
                OnBackInvokedCallback { requestBack() }
            }
            onBackInvokedDispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                callback,
            )
            backCallback = callback
        } else {
            backCallback?.let {
                onBackInvokedDispatcher.unregisterOnBackInvokedCallback(it)
                backCallback = null
            }
        }
    }

    override fun onDestroy() {
        setBackIntercept(false)
        pending?.complete(null)
        super.onDestroy()
        // A second NativeActivity cannot create another winit loop in this process.
        if (isFinishing) kotlin.system.exitProcess(0)
    }

    // Called from Rust. Picker requests wait on a worker, never the event or UI thread.
    fun nori(action: String, data: String): String? {
        when (action) {
            "localProject" -> return localProject(checkedName(JSONObject(data).getString("name"))).path
            "dark" -> return resources.configuration.isNightModeActive.toString()
            "accent" -> return hexColor(android.R.color.system_accent1_500)
            "materialPalette" -> return materialPalette()
            "touchSettings" -> return touchSettings()
            "login" -> runOnUiThread {
                if (data.isEmpty()) {
                    login?.close()
                    login = null
                } else {
                    val state = JSONObject(data)
                    if (login?.session != state.getLong("session")) {
                        login?.close()
                        login = NoriLogin(this, state.getLong("session"))
                    }
                    login?.update(state)
                }
            }
            "loginKeyboard" -> runOnUiThread { login?.showKeyboard() }
            "loginCommit" -> runOnUiThread {
                login?.close(commit = true)
                login = null
            }
            "insets" -> return windowInsets.joinToString(",")
            "systemBars" -> runOnUiThread {
                window.applySystemBarsAppearance(data != "light")
                val immersive = data == "fullscreen"
                if (fullscreen != immersive) {
                    fullscreen = immersive
                    window.insetsController?.apply {
                        if (immersive) {
                            systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                            hide(WindowInsets.Type.systemBars())
                        } else {
                            systemBarsBehavior = WindowInsetsController.BEHAVIOR_DEFAULT
                            show(WindowInsets.Type.systemBars())
                        }
                    }
                    window.decorView.requestApplyInsets()
                }
            }
            "captionExclusions" -> runOnUiThread {
                val rects = if (data.isEmpty()) {
                    emptyList()
                } else {
                    data.split(';').mapNotNull { entry ->
                        val p = entry.split(',')
                        if (p.size == 4) {
                            val l = p[0].toIntOrNull() ?: return@mapNotNull null
                            val t = p[1].toIntOrNull() ?: return@mapNotNull null
                            val r = p[2].toIntOrNull() ?: return@mapNotNull null
                            val b = p[3].toIntOrNull() ?: return@mapNotNull null
                            if (r > l && b > t) Rect(l, t, r, b) else null
                        } else null
                    }
                }
                window.setSystemGestureExclusionRects(rects)
            }
            "backIntercept" -> runOnUiThread { setBackIntercept(data == "true") }
            "cameraList" -> return LiveCamera.devices(this).toString()
            "camera" -> runOnUiThread { cameraCommand(JSONObject(data)) }
            "openOutput" -> {
                val uri = requireNotNull(outputs[File(data)]) { "Missing export destination" }
                return requireNotNull(contentResolver.openFileDescriptor(uri, "wt")).detachFd().toString()
            }
            "publishDocument" -> publishDocument(File(data))
            "external", "showFolder" -> {
                val intent = Intent(Intent.ACTION_VIEW)
                if (action == "showFolder") {
                    val file = File(data)
                    outputs[file]?.let { document ->
                        intent.setDataAndType(document, contentResolver.getType(document))
                            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        startActivity(intent)
                        return null
                    }
                    val uri = ProjectDocumentsProvider.directoryUri(this,
                        if (file.isDirectory) file else requireNotNull(file.parentFile))
                    intent.setDataAndType(uri, android.provider.DocumentsContract.Document.MIME_TYPE_DIR)
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                } else {
                    val uri = Uri.parse(data)
                    require(uri.scheme == "https" || uri.scheme == "http" || uri.scheme == "mailto")
                    intent.data = uri
                }
                startActivity(intent)
            }
            "project" -> return if (this is EditorActivity) intent.getStringExtra("project") else null
            "dialog" -> return nextDialog.also { nextDialog = null }
            "openEditor" -> runOnUiThread {
                startActivityForResult(Intent(this, EditorActivity::class.java).putExtra("project", data), EDITOR)
            }
            "launcher" -> runOnUiThread {
                setResult(RESULT_OK, Intent().putExtra("dialog", data))
            }
            "copy" -> clipboard.setPrimaryClip(ClipData.newPlainText("Shrimply", data))
            "paste" -> return clipboard.primaryClip?.takeIf { it.itemCount > 0 }
                ?.getItemAt(0)?.coerceToText(this)?.toString()
            "imagePath" -> return File.createTempFile("preview-", ".png",
                File(cacheDir, "exports/preview-images").apply { mkdirs() }).path
            "copyImage" -> {
                val uri = FileProvider.getUriForFile(this, "$packageName.preview-images", File(data))
                clipboard.setPrimaryClip(ClipData.newUri(contentResolver, "Shrimply", uri))
            }
            "error" -> runOnUiThread { Toast.makeText(this, data, Toast.LENGTH_LONG).show() }
            else -> {
                val options = JSONObject(data)
                val result = CompletableFuture<String?>()
                runOnUiThread {
                    if (isFinishing || isDestroyed || pending != null) {
                        result.complete(null)
                        return@runOnUiThread
                    }
                    pending = result
                    runCatching { choose(action, options) }.onFailure { complete(null); nori("error", it.toString()) }
                }
                val selected = result.get() ?: return null
                val uri = Uri.parse(selected)
                return when (action) {
                    "save" -> saveDocument(uri, extension(options))
                    "folder" -> requireNotNull(ProjectDocumentsProvider.sourceFile(this, uri)) {
                        "Choose a folder in Shrimply for local file access"
                    }
                    else -> importDocument(uri)
                }.path
            }
        }
        return null
    }

    private fun dispatchInsets(view: View, insets: WindowInsets) {
        val resolved = resolveInsets(insets, view.width)
        if (!resolved.contentEquals(windowInsets)) {
            windowInsets = resolved
            setWindowInsets(
                resolved[0], resolved[1], resolved[2], resolved[3],
                resolved[4], resolved[5], resolved[6],
            )
        }
    }

    private fun resolveInsets(insets: WindowInsets, viewWidth: Int): IntArray {
        // Transient bars overlay the preview. Never resize playback on a swipe.
        if (fullscreen && !isInMultiWindowMode) {
            return intArrayOf(0, 0, 0, insets.getInsets(WindowInsets.Type.ime()).bottom, 0, 0, 0)
        }
        if (Build.VERSION.SDK_INT >= 35) {
            val caption = insets.getInsets(WindowInsets.Type.captionBar())
            val bars = insets.getInsets(NON_CAPTION_INSET_TYPES)
            val overlap = caption.top - bars.top
            val width = if (viewWidth > 0) viewWidth else windowManager.currentWindowMetrics.bounds.width()
            val contentLeft = bars.left
            val contentRight = (width - bars.right).coerceAtLeast(contentLeft)
            if (overlap > 0 && contentRight > contentLeft && insets.isVisible(WindowInsets.Type.captionBar())) {
                val blocking = insets.getBoundingRects(WindowInsets.Type.captionBar())
                    .filter { !it.isEmpty && it.top < caption.top && it.bottom > bars.top }
                    .map { it.left.coerceIn(contentLeft, contentRight) to it.right.coerceIn(contentLeft, contentRight) }
                    .filter { it.first < it.second }
                    .sortedBy { it.first }
                if (blocking.isNotEmpty()) {
                    var cursor = contentLeft
                    var bestLeft = contentLeft
                    var bestRight = contentLeft
                    for ((l, r) in blocking) {
                        if (l - cursor > bestRight - bestLeft) {
                            bestLeft = cursor
                            bestRight = l
                        }
                        if (r > cursor) cursor = r
                    }
                    if (contentRight - cursor > bestRight - bestLeft) {
                        bestLeft = cursor
                        bestRight = contentRight
                    }
                    val minUnoccluded = ((if (this is EditorActivity) 206f else 96f) * resources.displayMetrics.density).toInt()
                    if (bestRight - bestLeft >= minUnoccluded) {
                        return intArrayOf(
                            bars.left,
                            bars.top,
                            bars.right,
                            bars.bottom,
                            bestLeft - contentLeft,
                            contentRight - bestRight,
                            overlap,
                        )
                    }
                }
            }
        }
        val bars = insets.getInsets(INSET_TYPES)
        return intArrayOf(bars.left, bars.top, bars.right, bars.bottom, 0, 0, 0)
    }

    private fun complete(path: String?) {
        pending?.complete(path)
        pending = null
    }

    private fun extension(options: JSONObject): String? =
        options.getJSONArray("extensions").let { if (it.length() == 1) it.getString(0) else null }

    private fun choose(action: String, options: JSONObject) {
        val ext = extension(options)
        val mime = ext?.let { MimeTypeMap.getSingleton().getMimeTypeFromExtension(it) }
        val picker = when (action) {
            "folder" -> Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).putExtra(
                android.provider.DocumentsContract.EXTRA_INITIAL_URI,
                ProjectDocumentsProvider.directoryUri(this, projects))
            "save" -> {
                val name = options.getString("name")
                val suggested = if (ext != null && !name.endsWith(".$ext", true)) "$name.$ext" else name
                Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType(mime ?: "application/octet-stream").putExtra(Intent.EXTRA_TITLE, suggested)
            }
            "open" -> Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType(mime ?: "*/*")
            else -> error("Unknown file picker")
        }
        startActivityForResult(picker, DOCUMENT)
    }

    // A project needs a local directory for atomic checkpoints, locks and linked
    // media. Keep its grant outside the directory exposed by our DocumentsProvider.
    private fun documentId(uri: Uri) =
        "document-" + java.util.UUID.nameUUIDFromBytes(uri.toString().toByteArray())

    private fun binding(file: File): File? {
        val folder = file.parentFile ?: return null
        if (folder.parentFile != projects || !folder.name.startsWith("document-")) return null
        return File(noBackupFilesDir, folder.name)
    }

    private fun saveDocument(uri: Uri, ext: String?, name: String = displayName(uri)): File {
        require(ext == null || name.endsWith(".$ext", true)) { "Choose a file ending in .$ext" }
        val persistent = ext == null || ext == "shrimplydb"
        if (persistent) {
            contentResolver.takePersistableUriPermission(uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
        val directory = if (persistent) {
            File(projects, documentId(uri)).also {
                check(it.mkdir()) { "A local copy already exists. Open it or choose another name." }
            }
        } else java.nio.file.Files.createTempDirectory(cacheDir.toPath(), "export-").toFile().canonicalFile
        val file = File(directory, name)
        if (persistent) {
            requireNotNull(binding(file)).writeText(JSONObject().put("name", name).put("uri", uri).toString())
        } else {
            outputs[file] = uri
        }
        return file
    }

    private fun digest(stream: java.io.InputStream): String = stream.use { input ->
        val hash = MessageDigest.getInstance("SHA-256")
        val bytes = ByteArray(DEFAULT_BUFFER_SIZE)
        while (true) {
            val count = input.read(bytes)
            if (count < 0) break
            hash.update(bytes, 0, count)
        }
        android.util.Base64.encodeToString(hash.digest(), android.util.Base64.NO_WRAP)
    }

    private fun publishDocument(file: File) {
        val output = outputs[file]
        val link = binding(file)
        val record = link?.let { JSONObject(it.readText()) }
        val uri = output ?: run {
            if (record == null || record.getString("name") != file.name) return
            Uri.parse(record.getString("uri"))
        }
        if (record != null && record.has("digest")) {
            val current = digest(requireNotNull(contentResolver.openInputStream(uri)))
            check(current == record.getString("digest")) {
                "The document changed outside Shrimply. Save a copy to keep both versions."
            }
        }
        file.inputStream().use { input ->
            requireNotNull(contentResolver.openOutputStream(uri, "wt")).use { input.copyTo(it) }
        }
        if (record != null && link != null) {
            record.put("digest", digest(file.inputStream()))
            val atomic = android.util.AtomicFile(link)
            val stream = atomic.startWrite()
            try {
                stream.write(record.toString().toByteArray())
                atomic.finishWrite(stream)
            } catch (e: Exception) {
                atomic.failWrite(stream)
                throw e
            }
        } else {
            file.delete()
            file.parentFile?.delete()
        }
    }

    override fun onActivityResult(request: Int, result: Int, intent: Intent?) {
        when (request) {
            DOCUMENT -> complete(if (result == RESULT_OK) intent?.data?.toString() else null)
            EDITOR -> nextDialog = intent?.getStringExtra("dialog")
            else -> super.onActivityResult(request, result, intent)
        }
    }

    private fun displayName(uri: Uri): String {
        val name = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null } ?: error("Missing file name")
        return checkedName(name)
    }

    private fun checkedName(name: String): String {
        require(name.isNotBlank() && File(name).name == name && name != "." && name != "..")
        return name
    }

    // Give each editable project its own directory for media, journals and locks.
    private fun localProject(name: String) =
        File(java.nio.file.Files.createTempDirectory(projects.toPath(), "local-").toFile(), name)

    private fun importDocument(uri: Uri): File {
        ProjectDocumentsProvider.sourceFile(this, uri)?.let { return it }
        val name = displayName(uri)
        val database = name.endsWith(".shrimplydb", true)
        if (database) {
            val link = File(noBackupFilesDir, documentId(uri))
            if (link.isFile) {
                val record = JSONObject(link.readText())
                val project = File(File(projects, link.name), record.getString("name"))
                if (project.isFile && record.getString("uri") == uri.toString() &&
                    record.optString("digest") == digest(requireNotNull(contentResolver.openInputStream(uri)))) {
                    return project
                }
            }
        }
        // Keep the original binding and its unsynced edits intact.
        val independentCopy = database && File(projects, documentId(uri)).exists()
        val target = if (database && !independentCopy) saveDocument(uri, "shrimplydb", name)
            else localProject(name)
        try {
            requireNotNull(contentResolver.openInputStream(uri)).use { input ->
                target.outputStream().use { output -> input.copyTo(output) }
            }
            binding(target)?.let { link ->
                link.writeText(JSONObject(link.readText()).put("digest", digest(target.inputStream())).toString())
            }
        } catch (e: Exception) {
            binding(target)?.delete()
            target.delete()
            target.parentFile?.delete()
            throw e
        }
        if (independentCopy) {
            nori("error", "Opened a separate local copy. Use Save As to save it elsewhere.")
        }
        return target
    }

    companion object {
        init { System.loadLibrary("shrimply_android") }

        private const val DOCUMENT = 1
        private const val EDITOR = 2
        private const val CAMERA_PERMISSION = 3
        private val INSET_TYPES =
            WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime()
        private val NON_CAPTION_INSET_TYPES =
            INSET_TYPES and WindowInsets.Type.captionBar().inv()

        private val videoEncoderNames: String by lazy {
            val codecs = runCatching { MediaCodecList(MediaCodecList.ALL_CODECS).codecInfos }.getOrDefault(emptyArray())
            val names = JSONObject()
            for ((kind, hardware) in listOf("hardware" to true, "software" to false)) {
                names.put(kind, JSONArray(listOf("video/avc", "video/hevc").map { mime ->
                    codecs.firstOrNull { codec ->
                        val matches = if (hardware) codec.isHardwareAccelerated && !codec.isSoftwareOnly else codec.isSoftwareOnly
                        codec.isEncoder && matches && codec.supportedTypes.any { it.equals(mime, ignoreCase = true) } &&
                            runCatching { codec.getCapabilitiesForType(mime) }.getOrNull() != null
                    }?.name ?: JSONObject.NULL
                }))
            }
            names.toString()
        }
    }
}

class EditorActivity : NoriActivity()
