package dev.shrimply.app

import android.app.AlertDialog
import android.app.NativeActivity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.fonts.SystemFonts
import android.graphics.text.TextRunShaper
import android.media.MediaCodecList
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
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
    @Volatile private var safeInsets = intArrayOf(0, 0, 0, 0)
    private var backCallback: OnBackInvokedCallback? = null

    override fun onCreate(state: Bundle?) {
        initialize(applicationContext, File(filesDir, "config").absolutePath,
            cacheDir.absolutePath, fontResources, videoEncoderNames)
        super.onCreate(state)
        window.setDecorFitsSystemWindows(false)
        window.decorView.setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.getInsets(INSET_TYPES)
            safeInsets = intArrayOf(bars.left, bars.top, bars.right, bars.bottom)
            setSafeInsets(bars.left, bars.top, bars.right, bars.bottom)
            view.onApplyWindowInsets(insets)
        }
        window.decorView.requestApplyInsets()
    }

    private external fun initialize(
        application: Context,
        config: String,
        cache: String,
        fonts: String,
        videoEncoderNames: String,
    )

    private external fun requestBack()
    private external fun backProgress(progress: Float, swipeEdge: Int, touchY: Float)
    private external fun backCancel()
    private external fun setSafeInsets(left: Int, top: Int, right: Int, bottom: Int)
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
            "insets" -> {
                val root = window.decorView.rootWindowInsets?.getInsets(INSET_TYPES)
                val b = if (root != null) intArrayOf(root.left, root.top, root.right, root.bottom) else safeInsets
                return "${b[0]},${b[1]},${b[2]},${b[3]}"
            }
            "systemBars" -> runOnUiThread {
                val mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
                window.insetsController?.setSystemBarsAppearance(if (data == "light") mask else 0, mask)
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
            "project" -> return if (this is EditorActivity || intent.getStringExtra("project")?.startsWith("benchmark:") == true) intent.getStringExtra("project") else null
            "benchLog" -> android.util.Log.i("ShrimplyBench", data)
            "benchDir" -> return getExternalFilesDir(null)?.absolutePath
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
