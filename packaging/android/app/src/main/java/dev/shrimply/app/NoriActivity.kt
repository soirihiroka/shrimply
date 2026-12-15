package dev.shrimply.app

import android.app.AlertDialog
import android.app.NativeActivity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.graphics.fonts.SystemFonts
import android.graphics.text.TextRunShaper
import android.media.MediaCodecList
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.view.View
import android.view.ViewConfiguration
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.webkit.MimeTypeMap
import android.widget.EditText
import android.widget.Toast
import android.window.BackEvent
import android.window.OnBackAnimationCallback
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import androidx.core.content.FileProvider
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.CompletableFuture

// Each winit event loop owns one activity and one process.
open class NoriActivity : NativeActivity() {
    private val projects by lazy { File(filesDir, "projects").apply { mkdirs() } }
    private val clipboard by lazy { requireNotNull(getSystemService(ClipboardManager::class.java)) }
    private var pending: CompletableFuture<String?>? = null
    @Volatile private var nextDialog: String? = null
    @Volatile private var windowInsets = IntArray(7)
    private var backCallback: OnBackInvokedCallback? = null

    override fun onCreate(state: Bundle?) {
        initialize(applicationContext, File(filesDir, "config").absolutePath,
            cacheDir.absolutePath, fontResources, videoEncoderNames)
        super.onCreate(state)
        window.setDecorFitsSystemWindows(false)
        val decor = window.decorView
        applySystemBarsAppearance(resources.configuration.isNightModeActive)
        decor.setOnApplyWindowInsetsListener { view, insets ->
            dispatchInsets(view, insets)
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

    private external fun frameReady()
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
            "dark" -> return resources.configuration.isNightModeActive.toString()
            "accent" -> return hexColor(android.R.color.system_accent1_500)
            "materialPalette" -> return materialPalette()
            "requestFrame" -> window.decorView.postOnAnimation { frameReady() }
            "touchSettings" -> {
                val slop = ViewConfiguration.get(this).scaledTouchSlop / resources.displayMetrics.density
                return JSONArray(listOf(slop, ViewConfiguration.getTapTimeout())).toString()
            }
            "insets" -> {
                val resolved = window.decorView.rootWindowInsets?.let {
                    resolveInsets(it, window.decorView.width)
                } ?: windowInsets
                return resolved.joinToString(",")
            }
            "systemBars" -> runOnUiThread { applySystemBarsAppearance(data != "light") }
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
            "external", "showFolder" -> {
                val intent = Intent(Intent.ACTION_VIEW)
                if (action == "showFolder") {
                    val file = File(data)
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
            "paste" -> return clipboard.primaryClip?.getItemAt(0)?.text?.toString()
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
                return if (action == "open") importDocument(Uri.parse(selected)) else selected
            }
        }
        return null
    }

    private fun applySystemBarsAppearance(dark: Boolean) {
        var lightMask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
            WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        var always = 0
        if (Build.VERSION.SDK_INT >= 35) {
            lightMask = lightMask or WindowInsetsController.APPEARANCE_LIGHT_CAPTION_BARS
            always = WindowInsetsController.APPEARANCE_TRANSPARENT_CAPTION_BAR_BACKGROUND
        }
        window.insetsController?.setSystemBarsAppearance(
            (if (dark) 0 else lightMask) or always,
            lightMask or always,
        )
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

    private fun hexColor(id: Int) =
        String.format(java.util.Locale.ROOT, "#%06x", getColor(id) and 0xFFFFFF)

    private fun materialPalette(): String? {
        if (Build.VERSION.SDK_INT < 34) return null
        fun scheme(ids: IntArray) = JSONArray(ids.map(::hexColor))
        val light = intArrayOf(
            android.R.color.system_surface_light,
            android.R.color.system_surface_bright_light,
            android.R.color.system_surface_container_highest_light,
            android.R.color.system_outline_light,
            android.R.color.system_surface_container_light,
            android.R.color.system_surface_container_low_light,
            android.R.color.system_on_surface_light,
            android.R.color.system_on_surface_variant_light,
            android.R.color.system_outline_variant_light,
            android.R.color.system_primary_light,
            android.R.color.system_on_primary_light,
            android.R.color.system_secondary_container_light,
            android.R.color.system_on_secondary_container_light,
            android.R.color.system_primary_container_light,
            android.R.color.system_on_primary_container_light,
            android.R.color.system_surface_container_high_light,
        )
        val dark = intArrayOf(
            android.R.color.system_surface_dark,
            android.R.color.system_surface_bright_dark,
            android.R.color.system_surface_container_highest_dark,
            android.R.color.system_outline_dark,
            android.R.color.system_surface_container_dark,
            android.R.color.system_surface_container_low_dark,
            android.R.color.system_on_surface_dark,
            android.R.color.system_on_surface_variant_dark,
            android.R.color.system_outline_variant_dark,
            android.R.color.system_primary_dark,
            android.R.color.system_on_primary_dark,
            android.R.color.system_secondary_container_dark,
            android.R.color.system_on_secondary_container_dark,
            android.R.color.system_primary_container_dark,
            android.R.color.system_on_primary_container_dark,
            android.R.color.system_surface_container_high_dark,
        )
        return JSONArray(listOf(scheme(light), scheme(dark))).toString()
    }

    private fun complete(path: String?) {
        pending?.complete(path)
        pending = null
    }

    private fun choose(action: String, options: JSONObject) {
        val title = options.getString("title")
        if (action == "open") {
            val extensions = options.getJSONArray("extensions")
            val mime = if (extensions.length() == 1) {
                MimeTypeMap.getSingleton().getMimeTypeFromExtension(extensions.getString(0))
            } else null
            val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType(mime ?: "*/*")
            startActivityForResult(Intent.createChooser(intent, title), DOCUMENT)
            return
        }
        val dialog = AlertDialog.Builder(this).setTitle(title)
            .setOnCancelListener { complete(null) }
            .setNegativeButton(android.R.string.cancel) { _, _ -> complete(null) }
        if (action == "folder") {
            val folders = listOf(projects) + projects.listFiles().orEmpty().filter { it.isDirectory }
            dialog.setItems(folders.map { it.name }.toTypedArray()) { _, i -> complete(folders[i].path) }.show()
            return
        }
        val directory = File(options.getString("directory")).canonicalFile
            .takeIf { it.isDirectory && it.toPath().startsWith(projects.canonicalFile.toPath()) } ?: projects
        val name = EditText(this).apply { setSingleLine(); setText(options.getString("name")) }
        dialog.setMessage("Shrimply / ${directory.relativeTo(projects)}")
            .setView(name).setPositiveButton(android.R.string.ok) { _, _ ->
                val leaf = name.text.toString().trim()
                if (leaf.isBlank() || leaf == "." || leaf == ".." || File(leaf).name != leaf) {
                    complete(null)
                    nori("error", "Invalid file name")
                } else {
                    val file = File(directory, leaf)
                    if (!file.exists()) complete(file.path)
                    else AlertDialog.Builder(this).setMessage("Replace $leaf?")
                        .setPositiveButton(android.R.string.ok) { _, _ -> complete(file.path) }
                        .setNegativeButton(android.R.string.cancel) { _, _ -> complete(null) }
                        .setOnCancelListener { complete(null) }.show()
                }
            }.show()
    }

    override fun onActivityResult(request: Int, result: Int, intent: Intent?) {
        when (request) {
            DOCUMENT -> complete(if (result == RESULT_OK) intent?.data?.toString() else null)
            EDITOR -> nextDialog = intent?.getStringExtra("dialog")
            else -> super.onActivityResult(request, result, intent)
        }
    }

    private fun importDocument(uri: Uri): String {
        ProjectDocumentsProvider.sourceFile(this, uri)?.let { return it.path }
        val name = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null } ?: error("Missing file name")
        require(name.isNotBlank() && File(name).name == name && name != "." && name != "..")
        val target = File(java.nio.file.Files.createTempDirectory(projects.toPath(), "import-").toFile(), name)
        try {
            requireNotNull(contentResolver.openInputStream(uri)).use { input ->
                target.outputStream().use { output -> input.copyTo(output) }
            }
        } catch (e: Exception) {
            target.delete()
            target.parentFile?.delete()
            throw e
        }
        return target.path
    }

    companion object {
        init { System.loadLibrary("shrimply_android") }

        private const val DOCUMENT = 1
        private const val EDITOR = 2
        private val INSET_TYPES =
            WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime()
        private val NON_CAPTION_INSET_TYPES =
            INSET_TYPES and WindowInsets.Type.captionBar().inv()

        private val fontResources: String by lazy {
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
