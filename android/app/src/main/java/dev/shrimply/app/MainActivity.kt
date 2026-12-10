package dev.shrimply.app

import android.os.Bundle
import android.os.Build
import android.app.ActivityManager
import android.content.pm.PackageManager
import android.graphics.SurfaceTexture
import android.view.TextureView
import android.view.WindowInsetsController
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.foundation.AndroidExternalSurface
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.shape.RoundedCornerShape
import android.view.InputDevice
import android.view.MotionEvent
import android.view.KeyEvent
import androidx.compose.foundation.focusable
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.pointerInteropFilter
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.window.embedding.RuleController
import java.lang.ref.WeakReference

internal val LocalNoriAppearance = staticCompositionLocalOf<() -> Unit> { {} }

internal class EditorModel(
    context: android.content.Context, stress: Boolean, benchmark: Boolean, private val task: Int,
) : ViewModel() {
    val projects = ProjectFiles(context.applicationContext)
    val timeline = TimelineSession(context.applicationContext, stress, benchmark, projects)
    val settings = SettingsSession(timeline, viewModelScope)
    var settingsCategory by mutableStateOf<String?>(null)

    init { sessions[task] = WeakReference(this) }

    override fun onCleared() {
        if (forTask(task) === this) sessions.remove(task)
        timeline.close()
        projects.close()
    }

    companion object {
        private val sessions = mutableMapOf<Int, WeakReference<EditorModel>>()
        fun forTask(task: Int): EditorModel? = sessions[task]?.get()
    }
}

class MainActivity : ComponentActivity() {
    private lateinit var timeline: TimelineSession
    private lateinit var projects: ProjectFiles
    private var focusGeneration by mutableIntStateOf(0)
    private var previewFullscreen by mutableStateOf(false)
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // App-sharing pickers can launch the current app above its permission activity.
        if (!isTaskRoot && intent.action == android.content.Intent.ACTION_MAIN &&
            intent.hasCategory(android.content.Intent.CATEGORY_LAUNCHER)) {
            finish()
            return
        }
        CrashDumps.install(applicationContext)
        if (Build.VERSION.SDK_INT < 35) enableEdgeToEdge()
        NativeTimeline.initialize(applicationContext, java.io.File(filesDir, "config").absolutePath,
            cacheDir.absolutePath, NativeTimeline.fontResources, NativeTimeline.videoEncoderNames)
        NativeI18n.initializeLocale(resources.configuration.locales.toLanguageTags())
        val stress = intent.getBooleanExtra("stress", false)
        val benchmark = intent.getBooleanExtra("benchmark", false)
        RuleController.getInstance(this).setRules(RuleController.parseRules(this, R.xml.settings_embedding))
        val model = ViewModelProvider(this, object : ViewModelProvider.Factory {
            override fun <T : ViewModel> create(modelClass: Class<T>): T =
                modelClass.cast(EditorModel(applicationContext, stress, benchmark, taskId))!!
        })[EditorModel::class.java]
        timeline = model.timeline
        projects = model.projects
        if (applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE != 0) intent.getStringExtra("throughput_project")?.let { path ->
            window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            Thread {
                try {
                    val report = NativeTimeline.throughput(path, intent.getStringExtra("throughput_scene") ?: "project",
                        intent.getIntExtra("throughput_frames", 600))
                    java.io.File(cacheDir, "pipeline-throughput.json").writeText(report)
                    android.util.Log.i("ShrimplyTimeline", "throughput_done")
                } catch (failure: Exception) {
                    android.util.Log.e("ShrimplyTimeline", "throughput_failed", failure)
                } finally {
                    runOnUiThread { window.clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
                }
            }.start()
        }
        val customCaptionSupported = Build.VERSION.SDK_INT >= 35 &&
            packageManager.hasSystemFeature(PackageManager.FEATURE_FREEFORM_WINDOW_MANAGEMENT)
        val caption = mutableStateOf(WindowCaption())
        window.decorView.setOnApplyWindowInsetsListener { view, insets ->
            caption.value = windowCaption(insets, customCaptionSupported)
            view.onApplyWindowInsets(insets)
        }
        setContent {
            StreamingNotificationPermission(timeline)
            if (applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE != 0) {
                val project = intent.getStringExtra("debug_project")
                LaunchedEffect(timeline.identity, project) {
                    if (project != null) {
                        timeline.request("open", "path" to project)
                        if (intent.getBooleanExtra("debug_playback_capture", false)) {
                            window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                            try {
                                timeline.request("performance_clear")
                                timeline.request("play")
                                kotlinx.coroutines.delay(java.time.Duration.ofMinutes(1).toMillis())
                                timeline.request("pause")
                                val report = timeline.request("performance_copy").getString("clipboard")
                                java.io.File(cacheDir, "playback-performance.json").writeText(report)
                            } finally { window.clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
                        }
                    }
                }
            }
            val currentCaption = caption.value
            val fullscreen = previewFullscreen
            val currentFocus = focusGeneration
            val context = LocalContext.current
            val dark = isSystemInDarkTheme()
            val themeStore = remember(context) { context.getSharedPreferences("nori", android.content.Context.MODE_PRIVATE) }
            var style by remember(themeStore) {
                mutableStateOf(themeStore.getString("theme", "material-expressive") ?: "material-expressive")
            }
            var appearanceOpen by remember { mutableStateOf(false) }
            val theme = remember(style, dark) { NativeLayout.noriTheme(style, dark) }
            fun color(index: Int): Color {
                val offset = 1 + index * 4
                return Color(theme[offset], theme[offset + 1], theme[offset + 2], theme[offset + 3])
            }
            val systemColors = if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
            val colors = systemColors.copy(
                background = color(0), onBackground = color(1), surface = color(2), onSurface = color(1),
                surfaceContainerLowest = color(0), surfaceContainerLow = color(2), surfaceContainer = color(3),
                surfaceContainerHigh = color(4), surfaceContainerHighest = color(4), outlineVariant = color(5),
                primary = color(6), onPrimary = color(7),
                secondaryContainer = color(4), onSecondaryContainer = color(1),
            )
            LaunchedEffect(window, fullscreen, dark, colors.primary, colors.surfaceContainerLowest, currentCaption.height > 0, currentFocus) {
                fun applySystemBars() {
                    val controller = WindowCompat.getInsetsController(window, window.decorView)
                    controller.isAppearanceLightStatusBars = !dark
                    controller.isAppearanceLightNavigationBars = !dark
                    if (Build.VERSION.SDK_INT >= 35) {
                        val transparent = WindowInsetsController.APPEARANCE_TRANSPARENT_CAPTION_BAR_BACKGROUND
                        val light = WindowInsetsController.APPEARANCE_LIGHT_CAPTION_BARS
                        val appearance = if (customCaptionSupported) transparent or (if (dark) 0 else light) else 0
                        window.insetsController?.setSystemBarsAppearance(appearance, transparent or light)
                    }
                    if (fullscreen) {
                        controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                        controller.hide(WindowInsetsCompat.Type.systemBars())
                    } else {
                        controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_DEFAULT
                        controller.show(WindowInsetsCompat.Type.systemBars())
                        window.decorView.requestApplyInsets()
                    }
                }
                applySystemBars()
                if (!fullscreen) {
                    // Edge-swipe Back can exit fullscreen while SystemUI is still animating
                    // transient bars; re-apply on the next frame so bars and insets settle.
                    withFrameNanos {}
                    applySystemBars()
                }
                if (!customCaptionSupported) {
                    // Developer-forced freeform can expose a legacy opaque caption shell.
                    setTaskDescription(ActivityManager.TaskDescription.Builder()
                        .setLabel(title.toString()).setIcon(R.mipmap.ic_launcher)
                        .setPrimaryColor(colors.primary.toArgb())
                        .setStatusBarColor(colors.surfaceContainerLowest.toArgb()).build())
                }
            }
            LaunchedEffect(timeline.identity, dark, style) {
                timeline.request("native_palette", "dark" to dark, "style" to style)
            }
            val shape = RoundedCornerShape(theme[0].dp)
            MaterialTheme(colorScheme = colors, shapes = Shapes(small = shape, medium = shape, large = shape)) {
                CompositionLocalProvider(LocalNoriAppearance provides { appearanceOpen = true }) {
                    Surface(Modifier.fillMaxSize()) {
                        if (benchmark) NativeSurface(timeline, Modifier.fillMaxSize())
                        else {
                            ProjectApp(timeline, projects, currentCaption) { previewFullscreen = it }
                            CrashDumpPrompt()
                        }
                    }
                }
                if (appearanceOpen) AlertDialog(
                    onDismissRequest = { appearanceOpen = false },
                    title = { Text(tr("Appearance")) },
                    text = {
                        Column {
                            for ((id, label) in listOf("adwaita" to "Adwaita", "fluent" to "Fluent", "material-expressive" to "Material Expressive")) {
                                TextButton(onClick = {
                                    style = id
                                    themeStore.edit().putString("theme", id).apply()
                                    appearanceOpen = false
                                }) { Text(if (id == style) "✓  $label" else label) }
                            }
                        }
                    },
                    confirmButton = { TextButton(onClick = { appearanceOpen = false }) { Text(tr("Close")) } },
                )
            }
        }
        window.decorView.requestApplyInsets()
    }
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) focusGeneration++
    }
    override fun onResume() {
        super.onResume()
        if (::timeline.isInitialized) {
            projects.resumed()
            timeline.active(true)
        }
    }
    override fun onPause() { if (::timeline.isInitialized) timeline.active(false); super.onPause() }
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun NativeSurface(timeline: TimelineSession, modifier: Modifier, role: Int = 0, enabled: Boolean = true) {
    val graph = role >= 2
    val visible = remember(timeline.identity, role) { booleanArrayOf(!graph) }
    val density = LocalDensity.current.density
    val viewConfiguration = android.view.ViewConfiguration.get(LocalContext.current)
    val focus = remember { FocusRequester() }
    val mouseButton = remember { intArrayOf(-1) }
    val surfaceModifier = modifier
        .onGloballyPositioned { coordinates ->
            if (graph) {
                val next = !coordinates.boundsInWindow(clipBounds = true).isEmpty
                if (visible[0] != next) { visible[0] = next; timeline.visible(role, next) }
            }
            val origin = coordinates.positionInRoot()
            if (!graph) timeline.menuOrigin = DpOffset((origin.x / density).dp, (origin.y / density).dp)
        }
        .focusRequester(focus)
        .onPreviewKeyEvent { key ->
            val event = key.nativeKeyEvent
            if (!enabled) return@onPreviewKeyEvent false
            if (event.action != KeyEvent.ACTION_DOWN || event.isSystem || event.keyCode == KeyEvent.KEYCODE_TAB) return@onPreviewKeyEvent false
            if (!graph) {
                return@onPreviewKeyEvent timeline.input(floatArrayOf(8f, event.keyCode.toFloat(), 0f,
                    event.shortcutCharacter().toFloat(), event.shortcutModifiers().toFloat(), 0f), role)
            }
            if (event.isAltPressed || event.isMetaPressed) return@onPreviewKeyEvent false
            val flags = (if (event.isCtrlPressed) 1 else 0) or (if (event.isShiftPressed) 2 else 0)
            timeline.input(floatArrayOf(28f, event.keyCode.toFloat(), 0f, event.shortcutCharacter().toFloat(), flags.toFloat(), 0f), role)
        }
        .focusable(enabled)
        .pointerInteropFilter { event ->
            if (!enabled) return@pointerInteropFilter false
            val action = event.actionMasked
            if (action == MotionEvent.ACTION_DOWN) focus.requestFocus()
            val mouse = event.isFromSource(InputDevice.SOURCE_MOUSE) || event.getToolType(0) == MotionEvent.TOOL_TYPE_STYLUS
            val flags = (if (event.metaState and KeyEvent.META_CTRL_MASK != 0) 1 else 0) or (if (event.metaState and KeyEvent.META_SHIFT_MASK != 0) 2 else 0)
            if (mouse || action == MotionEvent.ACTION_SCROLL) {
                val kind = when (action) {
                    MotionEvent.ACTION_DOWN -> {
                        mouseButton[0] = when {
                            event.buttonState and MotionEvent.BUTTON_SECONDARY != 0 -> if (graph) 2 else 3
                            event.buttonState and MotionEvent.BUTTON_TERTIARY != 0 -> 1
                            else -> 0
                        }
                        if (graph) 25f else if (mouseButton[0] == 3) 10f else 5f
                    }
                    MotionEvent.ACTION_UP -> if (graph) 26f else if (mouseButton[0] == 3) return@pointerInteropFilter true else 6f
                    MotionEvent.ACTION_MOVE, MotionEvent.ACTION_HOVER_MOVE, MotionEvent.ACTION_HOVER_ENTER -> if (graph) 24f else 4f
                    MotionEvent.ACTION_SCROLL -> if (graph) 27f else 7f
                    MotionEvent.ACTION_HOVER_EXIT -> if (graph) 30f else 9f
                    MotionEvent.ACTION_CANCEL -> if (graph) 29f else 3f
                    else -> return@pointerInteropFilter true
                }
                val touchpad = event.isFromSource(InputDevice.SOURCE_TOUCHPAD)
                val horizontal = event.getAxisValue(MotionEvent.AXIS_HSCROLL) * (if (touchpad) viewConfiguration.scaledHorizontalScrollFactor / density else 1f)
                val vertical = -event.getAxisValue(MotionEvent.AXIS_VSCROLL) * (if (touchpad) viewConfiguration.scaledVerticalScrollFactor / density else 1f)
                timeline.input(floatArrayOf(kind, event.x / density, event.y / density, if (kind == 7f || kind == 27f) horizontal else mouseButton[0].toFloat(), (flags or (if (touchpad) 4 else 0)).toFloat(), vertical), role)
                if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) mouseButton[0] = -1
            } else {
                val batch = FloatArray(event.pointerCount * 6)
                for (index in 0 until event.pointerCount) {
                    val phase = when {
                        action == MotionEvent.ACTION_CANCEL -> 3f
                        index == event.actionIndex && (action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_POINTER_DOWN) -> 0f
                        index == event.actionIndex && (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_POINTER_UP) -> 2f
                        else -> 1f
                    }
                    val offset = index * 6
                    batch[offset] = phase + if (graph) 20f else 0f
                    batch[offset + 1] = event.getX(index) / density
                    batch[offset + 2] = event.getY(index) / density
                    batch[offset + 3] = event.getPointerId(index).toFloat()
                }
                timeline.input(batch, role)
            }
            true
        }
    NativeTextureSurface(timeline, role, density, surfaceModifier, isVisible = { visible[0] })
}

@Composable
internal fun NativePreview(timeline: TimelineSession, modifier: Modifier, animateResize: Boolean) {
    NativeVideoSurface(timeline, 1, modifier.previewInput(timeline), animateResize)
}

@Composable
internal fun NativeVideoSurface(timeline: TimelineSession, role: Int, modifier: Modifier, animateResize: Boolean) {
    val density by rememberUpdatedState(LocalDensity.current.density)
    val coalesceSizes by rememberUpdatedState(animateResize)
    key(timeline.identity, role) {
        // SurfaceFlinger can present the video independently of Compose UI redraws.
        AndroidExternalSurface(modifier = modifier.clipToBounds()) {
            onSurface { surface, width, height ->
                timeline.surface(role, surface, width, height, density, true)
                surface.onChanged { w, h -> timeline.resize(role, w, h, coalesceSizes) }
                surface.onDestroyed { timeline.surface(role, null, 0, 0, density, false) }
            }
        }
    }
}

@Composable
private fun NativeTextureSurface(
    timeline: TimelineSession,
    role: Int,
    density: Float,
    modifier: Modifier,
    isVisible: () -> Boolean = { true },
) {
    val currentDensity by rememberUpdatedState(density)
    val currentIsVisible by rememberUpdatedState(isVisible)
    key(timeline.identity, role) {
        val activeSurface = remember { arrayOfNulls<android.view.Surface>(1) }
        val detach: () -> Unit = {
            if (activeSurface[0] != null) {
                timeline.surface(role, null, 0, 0, currentDensity, false)
                activeSurface[0]?.release()
                activeSurface[0] = null
            }
        }
        AndroidView(
            modifier = modifier.clipToBounds(),
            factory = { context ->
                TextureView(context).apply {
                    isOpaque = true
                    surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                        override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {
                            val surface = android.view.Surface(texture)
                            activeSurface[0] = surface
                            timeline.surface(role, surface, width, height, currentDensity, currentIsVisible())
                        }

                        override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {
                            timeline.resize(role, width, height)
                        }

                        override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
                            detach()
                            return true
                        }

                        override fun onSurfaceTextureUpdated(texture: SurfaceTexture) = Unit
                    }
                }
            },
            onRelease = { view ->
                view.surfaceTextureListener = null
                detach()
            },
        )
    }
}
