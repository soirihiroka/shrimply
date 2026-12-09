package dev.shrimply.app

import android.content.Intent
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.ImageDecoder
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.drawable.AdaptiveIconDrawable
import android.graphics.drawable.AnimatedImageDrawable
import android.graphics.drawable.Drawable
import android.view.View
import androidx.compose.foundation.layout.WindowInsets as ComposeInsets
import androidx.activity.BackEventCompat
import androidx.activity.compose.BackHandler
import androidx.activity.compose.PredictiveBackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.Modifier
import androidx.compose.ui.zIndex
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.graphics.drawable.toBitmap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import kotlin.math.roundToInt

private val ExpandedWidth = 840.dp
private val PaneHandleTargetSize = 48.dp
private val TimelineMinimumHeight = 120.dp
private val OverlayInspectorMinimumWidth = 384.dp
private const val MaximumTimelineFraction = 0.75f
private const val BackFadeThroughThreshold = 0.35f
private val BackEasing = CubicBezierEasing(0.1f, 0.1f, 0f, 1f)

/** Layout and actions follow launcher-gtk and preview-gtk, using Android native controls. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ProjectApp(
    timeline: TimelineSession,
    files: ProjectFiles,
    caption: WindowCaption = WindowCaption(),
    onFullscreenChanged: (Boolean) -> Unit = {},
) {
    val menuInputSource = remember { mutableStateOf("touch") }
    val event by timeline.snapshot
    val status = event.optJSONObject("status") ?: JSONObject()
    val project = status.optJSONObject("project")
    val projectPath = project?.getString("path")
    val localProjectPath = projectPath.takeUnless { project?.optBoolean("remote") == true }
    val workspaceState = rememberSaveableStateHolder()
    val workspaceKey = projectPath ?: "launcher"
    DisposableEffect(projectPath) { onDispose { projectPath?.let(workspaceState::removeState) } }
    val playback = event.optJSONObject("playback") ?: JSONObject()
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val focusManager = LocalFocusManager.current
    val enterDirection = if (LocalLayoutDirection.current == LayoutDirection.Rtl) -1f else 1f
    val projectServerAccess = rememberProjectServerAccess()
    var busy by remember { mutableStateOf(false) }
    val operations = remember { Mutex() }
    var progress by remember { mutableStateOf("") }
    var exportSettings by rememberSaveable { mutableStateOf(false) }
    var pendingExport by rememberSaveable { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var serverNotice by remember(workspaceKey) { mutableStateOf<String?>(null) }
    val servers = status.optJSONArray("project_servers")?.let { values ->
        List(values.length()) { values.getString(it) }
    }.orEmpty()
    var projectFilters by remember { mutableStateOf<List<ProjectFilter>?>(null) }
    var version by remember { mutableStateOf("") }
    var projects by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var catalogRevision by remember { mutableIntStateOf(0) }
    var refreshingProjects by remember { mutableStateOf(false) }
    val settings = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { catalogRevision++ }
    val openSettings = { settings.launch(Intent(context, SettingsActivity::class.java)) }
    var projectServer by rememberSaveable { mutableStateOf("") }
    var create by rememberSaveable { mutableStateOf(false) }
    var name by rememberSaveable { mutableStateOf("") }
    var canvasWidth by rememberSaveable { mutableStateOf("") }
    var canvasHeight by rememberSaveable { mutableStateOf("") }
    var fps by rememberSaveable { mutableStateOf("") }
    var presetIndex by rememberSaveable { mutableIntStateOf(-1) }
    var tags by rememberSaveable { mutableStateOf("") }
    var schema by remember { mutableStateOf(JSONObject()) }

    fun useSettings(settings: JSONObject) {
        name = settings.optString("name")
        canvasWidth = settings.optString("canvas_width")
        canvasHeight = settings.optString("canvas_height")
        fps = settings.optString("fps")
        presetIndex = settings.optInt("preset_index", -1)
        tags = settings.optJSONArray("tags")?.let { values -> (0 until values.length()).joinToString(", ") { values.getString(it) } } ?: ""
    }
    var choices by remember { mutableStateOf<List<File>>(emptyList()) }
    var versionOpen by rememberSaveable { mutableStateOf<String?>(null) }
    var loadingName by remember { mutableStateOf<String?>(null) }
    var confirmClose by rememberSaveable(projectPath) { mutableStateOf(false) }
    var closingEditor by remember { mutableStateOf(false) }
    val workspaceVisible = project != null || loadingName != null || versionOpen != null
    val editorReveal = remember { Animatable(if (workspaceVisible) 1f else 0f) }
    val backPreview = remember { Animatable(0f) }
    var backFromRight by remember { mutableStateOf(false) }
    val enterMotion = remember { tween<Float>() }
    val backMotion = remember { tween<Float>(easing = BackEasing) }
    LaunchedEffect(workspaceVisible) {
        editorReveal.animateTo(if (workspaceVisible) 1f else 0f, enterMotion)
    }
    var versionMessage by rememberSaveable { mutableStateOf("") }
    var versionMaintenance by rememberSaveable { mutableStateOf<String?>(null) }
    var comment by rememberSaveable { mutableStateOf(false) }
    var importTarget by rememberSaveable { mutableStateOf<String?>(null) }
    var pendingRemux by rememberSaveable(workspaceKey) { mutableStateOf<String?>(null) }
    var commentTarget by rememberSaveable { mutableStateOf<String?>(null) }
    var trackMenuTarget by rememberSaveable { mutableStateOf<String?>(null) }
    var inspectorFileTarget by rememberSaveable { mutableStateOf<String?>(null) }
    var pendingAudioRecord by rememberSaveable { mutableStateOf<String?>(null) }
    var lastActionToken by rememberSaveable { mutableStateOf<String?>(null) }
    var commentText by rememberSaveable { mutableStateOf("") }

    fun action(blocking: Boolean = true, block: suspend () -> Unit) {
        scope.launch { operations.withLock {
            // Picker results must queue behind startup/settings requests, never disappear
            // because rotation temporarily marks the new composition busy.
            if (blocking) busy = true
            try { block() } catch (cancelled: CancellationException) { throw cancelled }
            catch (failure: Exception) { error = failure.message ?: "The project operation failed." }
            finally { if (blocking) { busy = false; progress = "" } }
        } }
    }
    LaunchedEffect(project == null, servers, catalogRevision) {
        if (project != null) return@LaunchedEffect
        refreshingProjects = true
        try {
            val hasServers = servers.isNotEmpty()
            for (includeRemote in if (hasServers && projectFilters == null) listOf(false, true) else listOf(hasServers)) {
                if (includeRemote) projectServerAccess()
                val response = withContext(Dispatchers.IO) { JSONObject(NativeTimeline.listProjects(includeRemote)) }
                check(!response.has("error")) { response.getString("error") }
                projects = response.getJSONArray("projects").objects()
                projectFilters = response.getJSONArray("sources").objects().map {
                    ProjectFilter(it.getString("url"), it.getString("name"), it.getString("icon"))
                }
                version = response.getString("version")
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: Exception) {
            error = failure.message
        } finally {
            refreshingProjects = false
        }
    }
    fun command(operation: String, arguments: Array<out Pair<String, Any>>) = action(blocking = false) {
        val result = timeline.request(operation, *arguments)
        if (result.has("show_in_files")) files.showInFiles(result.getString("show_in_files"))
        if (result.has("message")) android.widget.Toast.makeText(context, result.getString("message"), android.widget.Toast.LENGTH_SHORT).show()
    }
    fun activeProject() = timeline.snapshot.value.optJSONObject("status")?.optJSONObject("project")

    suspend fun closeProject(animate: Boolean = false) {
        val active = activeProject() ?: return
        val path = active.getString("path")
        try {
            timeline.request("save", "project_path" to path)
            if (!active.optBoolean("remote")) files.flush(path)
            if (animate) {
                closingEditor = true
                coroutineScope { launch { editorReveal.animateTo(0f, backMotion) } }
            }
            timeline.request("close", "project_path" to path)
            snapshotFlow { activeProject() }.first { it == null }
        } catch (failure: Exception) {
            if (animate && failure !is CancellationException && activeProject() != null) {
                scope.launch { editorReveal.animateTo(1f, enterMotion) }
            }
            throw failure
        } finally {
            if (animate) {
                closingEditor = false
                backPreview.snapTo(0f)
            }
        }
    }
    suspend fun loadProject(title: String, buildRequest: suspend () -> JSONObject) {
        loadingName = title
        try {
            withFrameNanos {}
            closeProject()
            val request = buildRequest()
            if (request.optString("op") == "open_remote") projectServerAccess()
            val response = timeline.request(request)
            check(!response.has("error")) { response.getString("error") }
            response.optJSONObject("version_mismatch")?.let { mismatch ->
                versionMessage = mismatch.getString("body")
                versionOpen = request.put("force_version", mismatch.getJSONObject("identity")).toString()
                versionMaintenance = mismatch.optJSONObject("maintenance")?.toString()
            }
            if (versionOpen == null) {
                snapshotFlow { activeProject() }.first { it != null }
                snapshotFlow { editorReveal.value }.first { it == 1f }
                withFrameNanos {}
            }
        } catch (failure: Exception) {
            files.cancelOpen()
            throw failure
        } finally {
            if (versionOpen == null) loadingName = null
        }
    }
    suspend fun requestOpen(path: String, reconciled: Boolean = false) {
        loadProject(File(path).nameWithoutExtension) { files.openRequest(path, reconciled) }
    }
    fun open(path: String) = action { requestOpen(path) }

    val openFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) action {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
            val found = files.openTree(uri) { file -> scope.launch { progress = file } }
            if (found.size == 1) requestOpen(found.single().absolutePath, reconciled = true) else choices = found
        }
    }
    fun showCreateProject() {
        useSettings(schema.getJSONObject("defaults"))
        projectServer = ""
        create = true
    }
    val showOpenProject = { openFolder.launch(null) }
    val exportFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null && projectPath != null) action {
            if (localProjectPath != null) {
                timeline.request("export", "project_path" to localProjectPath)
                files.exportTree(localProjectPath, uri) { file -> scope.launch { progress = file } }
            } else {
                val folder = withContext(Dispatchers.IO) {
                    java.nio.file.Files.createTempDirectory(files.projectDirectory().toPath(), "export-").toFile()
                }
                try {
                    val copy = File(folder, File(projectPath).name).absolutePath
                    timeline.request("export", "project_path" to projectPath, "path" to copy)
                    files.exportTree(copy, uri) { file -> scope.launch { progress = file } }
                } finally {
                    withContext(Dispatchers.IO) { folder.deleteRecursively() }
                }
            }
        }
    }
    val saveExport = rememberExportPicker { uri ->
        val pending = pendingExport
        pendingExport = null
        if (uri != null && pending != null) action {
            timeline.request(JSONObject(pending).put("destination", uri.toString()))
            exportSettings = false
        }
    }

    fun pickExport(kind: String, projectPath: String, values: Array<out Pair<String, Any>>) = action {
        if (pendingExport != null) return@action
        val command = JSONObject().put("op", "export_destination").put("kind", kind).put("project_path", projectPath)
        values.forEach { (key, value) -> command.put(key, value) }
        val destination = timeline.request(command)
        pendingExport = command.put("op", "export_start").toString()
        try {
            saveExport(destination)
        } catch (failure: Exception) {
            pendingExport = null
            throw failure
        }
    }
    fun importPicked(uri: android.net.Uri, destination: String, confirmedName: String? = null) = action {
        val target = targetArguments(destination)
        var confirmation: String? = null
        files.importFile(uri) { name, path, descriptor ->
            check(confirmedName == null || confirmedName == name) { "The selected file changed. Select it again." }
            val result = timeline.request("import_file", "path" to path, "name" to name, *target,
                "remux_confirmed" to (confirmedName != null), descriptor = descriptor)
            confirmation = result.optJSONObject("confirmation")?.let { prompt ->
                val placement = JSONObject(destination).put("position", result.get("position"))
                JSONObject().put("uri", uri.toString()).put("destination", placement.toString())
                    .put("name", name).put("prompt", prompt).toString()
            }
        }
        pendingRemux = confirmation
    }
    val importFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val destination = importTarget
        importTarget = null
        if (uri != null && destination != null) importPicked(uri, destination)
    }
    pendingRemux?.let { encoded ->
        val pending = JSONObject(encoded)
        RemuxConfirmation(pending.getJSONObject("prompt")) { accepted ->
            pendingRemux = null
            if (accepted) importPicked(android.net.Uri.parse(pending.getString("uri")),
                pending.getString("destination"), pending.getString("name"))
        }
    }
    val inspectorFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val pending = inspectorFileTarget
        inspectorFileTarget = null
        if (uri != null && pending != null) action {
            val target = JSONObject(pending)
            files.importFile(uri) { name, path, descriptor ->
                timeline.request("inspector_file", "project_path" to target.getString("project_path"),
                    "command" to target.getJSONObject("command"), "path" to path, "name" to name, descriptor = descriptor)
            }
        }
    }
    fun defaultTarget(kind: String? = null): String = JSONObject().apply {
        put("project_path", project?.getString("path") ?: error("Open a project first."))
        if (kind != null) { put("kind", kind); put("track", 0) }
    }.toString()
    val trackMicrophoneId = "${timeline.identity}:track-microphone"
    val trackMicrophone = event.optJSONObject("playback")?.optBoolean("track_audio_recording") == true
    LaunchedEffect(projectPath, trackMicrophone) {
        if (projectPath == null) InputRecordingService.releaseOwner(timeline.identity)
        else if (!trackMicrophone) InputRecordingService.release(trackMicrophoneId)
    }
    fun recordTrackAudio(target: String) = action {
        val togglingOff = timeline.snapshot.value.optJSONObject("playback")
            ?.optBoolean("track_audio_recording") == true
        if (!togglingOff) InputRecordingService.acquire(
            context, trackMicrophoneId, android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE,
        )
        try {
            val expectedProject = JSONObject(target).getString("project_path")
            val activeProject = timeline.snapshot.value.optJSONObject("status")?.optJSONObject("project")?.optString("path")
            if (activeProject != expectedProject) {
                if (!togglingOff) InputRecordingService.release(trackMicrophoneId)
                return@action
            }
            timeline.request("record_audio", *targetArguments(target))
        } catch (error: Exception) {
            if (!togglingOff) InputRecordingService.release(trackMicrophoneId)
            throw error
        }
    }
    val microphonePermissionMessage = tr("Microphone permission is required to record audio.")
    val microphonePermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        val target = pendingAudioRecord
        pendingAudioRecord = null
        if (granted && target != null) recordTrackAudio(target)
        else if (!granted) error = microphonePermissionMessage
    }
    val trackAction = event.optJSONObject("timeline")?.optJSONObject("action")
    LaunchedEffect(trackAction?.optLong("serial")) {
        val serial = trackAction?.optLong("serial") ?: 0L
        val token = "${timeline.identity}:$serial"
        if (serial > 0 && token != lastActionToken && project != null) {
            lastActionToken = token
            val target = JSONObject(trackAction.toString())
            if (target.optString("project_path") != project.getString("path")) return@LaunchedEffect
            if (target.optString("service") == "audio_record") {
                if (context.checkSelfPermission(android.Manifest.permission.RECORD_AUDIO) == android.content.pm.PackageManager.PERMISSION_GRANTED) {
                    recordTrackAudio(target.toString())
                } else {
                    pendingAudioRecord = target.toString()
                    microphonePermission.launch(android.Manifest.permission.RECORD_AUDIO)
                }
            } else trackMenuTarget = target.toString()
        }
    }

    LaunchedEffect(Unit) { action {
        timeline.request("status")
        schema = timeline.request("settings_schema")
    } }
    LaunchedEffect(event.optString("error")) {
        event.optString("error").takeIf { it.isNotEmpty() && it != "null" }?.let { error = it }
    }
    LaunchedEffect(workspaceKey, event.optString("version_notice")) {
        event.optString("version_notice").takeIf { it.isNotEmpty() && it != "null" }?.let { serverNotice = it }
    }
    LaunchedEffect(status.optString("watch_error")) {
        status.optString("watch_error").takeIf { it.isNotEmpty() && it != "null" }?.let { error = it }
    }
    DisposableEffect(localProjectPath) {
        val owner = files.attach(localProjectPath) { error = it }
        onDispose { files.detach(owner) }
    }
    PredictiveBackHandler(enabled = workspaceVisible) { events ->
        val canClose = project != null && !busy && !confirmClose
        try {
            events.collect { back ->
                if (canClose) {
                    backFromRight = back.swipeEdge == BackEventCompat.EDGE_RIGHT
                    backPreview.snapTo(BackEasing.transform(back.progress))
                }
            }
            if (canClose && !busy) confirmClose = true
        } finally {
            if (canClose && !confirmClose) scope.launch { backPreview.animateTo(0f, backMotion) }
        }
    }

    MenuInputScope(menuInputSource) {
    PreviewImageAction(timeline)
    TimelineService(timeline, files)
    VideoRecordingAction(timeline) { error = it }
    if (project != null) event.optJSONObject("timeline")?.optJSONObject("context")?.let { menu ->
        TimelineContextMenu(menu, !busy, timeline.menuOrigin) { operation, arguments ->
            command(operation, arrayOf("project_path" to project.getString("path"), "serial" to menu.getLong("serial"), *arguments))
        }
    }
    // Keep the target screen composed for the portion of the transition that reveals it.
    val revealLauncher by remember { derivedStateOf { editorReveal.value < 1f || backPreview.value > 0f } }
    val revealEditor by remember { derivedStateOf { editorReveal.value > 0f } }
    val loadedProject = project?.takeIf { loadingName == null }
    Box(Modifier.fillMaxSize()) {
        if (!workspaceVisible || revealLauncher) workspaceState.SaveableStateProvider("launcher") {
            // Reserve the top edge even while the bars return from fullscreen preview.
            val launcherInsets = ComposeInsets.safeDrawing.union(
                ComposeInsets.systemBarsIgnoringVisibility.only(WindowInsetsSides.Top),
            )
            Box(Modifier.fillMaxSize().graphicsLayer {
                if (closingEditor) {
                    val exit = 1f - editorReveal.value
                    val fadeIn = ((exit - BackFadeThroughThreshold) / (1f - BackFadeThroughThreshold)).coerceIn(0f, 1f)
                    alpha = maxOf(fadeIn, backPreview.value * (1f - exit))
                    scaleX = 1.1f - 0.1f * fadeIn
                    scaleY = scaleX
                }
            }.windowInsetsPadding(launcherInsets)
                .semantics { if (workspaceVisible) hideFromAccessibility() }) {
                Launcher(projects, projectFilters, version, !workspaceVisible && !busy && schema.has("defaults"),
                    refreshingProjects, { if (!workspaceVisible && !busy && !refreshingProjects) catalogRevision++ },
                    ::showCreateProject, showOpenProject, openSettings,
                    { entry -> action {
                        if (!entry.isNull("remote")) projectServerAccess()
                        timeline.request("delete_project", "project" to entry)
                        catalogRevision++
                    } },
                    { entry ->
                        focusManager.clearFocus()
                        action {
                            if (activeProject() != null || versionOpen != null) return@action
                            if (!entry.isNull("path")) {
                                requestOpen(entry.getString("path"))
                            } else {
                                loadProject(entry.getString("name")) {
                                    JSONObject().put("op", "open_remote").put("project", entry)
                                }
                            }
                        }
                    })
                if (busy && !workspaceVisible) {
                    Surface(Modifier.align(Alignment.BottomCenter).fillMaxWidth(), color = MaterialTheme.colorScheme.surfaceContainerHigh, tonalElevation = 4.dp) {
                        Column(Modifier.padding(16.dp)) {
                            LinearProgressIndicator(Modifier.fillMaxWidth())
                            if (progress.isNotEmpty()) Text(progress, Modifier.padding(top = 8.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
        }
        if (workspaceVisible || revealEditor) Surface(Modifier.fillMaxSize().graphicsLayer {
            val reveal = editorReveal.value
            val exit = 1f - reveal
            val shrink = if (loadedProject == null) 0f else maxOf(backPreview.value, if (closingEditor) exit else 0f)
            alpha = if (closingEditor) (1f - exit / BackFadeThroughThreshold).coerceIn(0f, 1f) else reveal
            scaleX = 1f - 0.1f * shrink
            scaleY = scaleX
            if (shrink > 0f) {
                val shift = (size.width * 0.05f - 8.dp.toPx()).coerceAtLeast(0f)
                translationX = shift * shrink * if (backFromRight) -1f else 1f
                shape = RoundedCornerShape(24.dp * shrink)
                clip = true
            } else {
                val offset = 48.dp.toPx() * exit * enterDirection
                translationX = if (loadedProject == null) offset.roundToInt().toFloat() else offset
            }
        }) {
            if (loadedProject == null) {
                ProjectLoadingScreen(loadingName)
            } else workspaceState.SaveableStateProvider(loadedProject.getString("path")) {
                val project = loadedProject
                var shortcutsOpen by rememberSaveable(project.getString("path")) { mutableStateOf(false) }
                if (shortcutsOpen) KeyboardShortcutsDialog(timeline) { shortcutsOpen = false }
                Editor(timeline, files, project, playback, status, !busy,
                    onError = { error = it },
                    syncError = event.optString("sync_error").takeUnless { event.isNull("sync_error") },
                    selectFile = { control ->
                        inspectorFileTarget = JSONObject().put("project_path", project.getString("path"))
                            .put("command", control.getJSONObject("command")).toString()
                        inspectorFile.launch(arrayOf(control.getString("mime")))
                    },
                    command = ::command,
                    activateProjectMenu = { callback -> action {
                        val path = project.getString("path")
                        val result = timeline.request("project_menu", "action" to callback, "project_path" to path)
                        when (val effect = result.optString("effect")) {
                            "" -> Unit
                            "new-project" -> showCreateProject()
                            "open-project" -> showOpenProject()
                            "flush" -> localProjectPath?.let { files.flush(it) }
                            "save-as" -> exportFolder.launch(null)
                            "pick_media" -> { importTarget = defaultTarget(); importFile.launch(arrayOf("*/*")) }
                            "show_preferences" -> openSettings()
                            "show_shortcuts" -> { shortcutsOpen = true }
                            "about" -> context.startActivity(Intent(context, AboutActivity::class.java))
                            "close_workspace" -> confirmClose = true
                            else -> error("Unknown Android project menu effect: $effect")
                        }
                    } },
                    export = { exportSettings = true },
                    viewChange = { changes, finished -> action(blocking = false) {
                        try {
                            val saved = timeline.request("editor_layout", "changes" to changes)
                            val fields = changes.keys().asSequence().toList()
                            snapshotFlow { timeline.snapshot.value.optJSONObject("editor_layout") }.first { layout ->
                                layout != null && fields.all { layout.opt(it) == saved.opt(it) }
                            }
                        }
                        finally { finished() }
                    } }, pendingOperation = if (busy) progress else null, windowCaption = caption,
                    onFullscreenChanged = onFullscreenChanged)
            }
        }
    }
    if (project != null && confirmClose) {
        val dismiss: () -> Unit = {
            confirmClose = false
            scope.launch { backPreview.animateTo(0f, backMotion) }
        }
        AlertDialog(
            onDismissRequest = dismiss,
            title = { Text(tr("Close project?")) },
            dismissButton = { TextButton(onClick = dismiss) { Text(tr("Cancel")) } },
            confirmButton = { TextButton(enabled = !busy, onClick = {
                focusManager.clearFocus()
                confirmClose = false
                action { closeProject(animate = true) }
            }) { Text(tr("Close")) } },
        )
    }
    versionOpen?.let { request ->
        val dismiss = { versionOpen = null; loadingName = null; files.cancelOpen() }
        val maintenance = versionMaintenance?.let(::JSONObject)
        fun retry(maintain: Boolean) {
            action {
                if (versionOpen != request) return@action
                loadProject(loadingName.orEmpty()) {
                    versionOpen = null
                    val next = JSONObject(request)
                    if (maintain && maintenance != null) {
                        val identity = next.remove("force_version")
                        next.put("maintain_version", JSONObject()
                            .put("identity", identity)
                            .put("revision", maintenance.getString("revision")))
                    }
                    next
                }
            }
        }
        AlertDialog(onDismissRequest = dismiss, title = { Text(tr("Service Version Mismatch")) },
            text = { Text(versionMessage) },
            dismissButton = {
                TextButton(onClick = dismiss) { Text(tr("Close")) }
                if (maintenance != null) {
                    TextButton(onClick = { retry(false) }) { Text(tr("Open Anyway")) }
                }
            },
            confirmButton = {
                TextButton(onClick = { retry(maintenance != null) }) {
                    Text(tr(maintenance?.getString("label") ?: "Open Anyway"))
                }
            })
    }
    if (create && loadingName == null && schema.has("frame_rates")) AlertDialog(
        modifier = Modifier.imePadding(),
        onDismissRequest = { if (!busy) { create = false } },
        title = { Text(tr("Create Project")) },
        text = { Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (servers.isNotEmpty()) {
                ChoiceInput(tr("Location"), projectServer.ifEmpty { tr("On this device") },
                    listOf(tr("On this device")) + servers, !busy) { index ->
                    projectServer = servers.getOrNull(index - 1).orEmpty()
                }
            }
            OutlinedTextField(name, { name = it }, modifier = Modifier.fillMaxWidth(), label = { Text(tr("Project Name")) }, singleLine = true, enabled = !busy)
            OutlinedTextField(tags, { tags = it }, modifier = Modifier.fillMaxWidth(), label = { Text(tr("Tags")) }, singleLine = true, enabled = !busy)
            val presets = schema.getJSONArray("presets").objects()
            ChoiceInput(tr("Preset"), presets.getOrNull(presetIndex)?.getString("label") ?: tr("Custom"),
                presets.map { it.getString("label") }, !busy) { index ->
                val selected = presets[index]
                presetIndex = index
                canvasWidth = selected.getString("canvas_width")
                canvasHeight = selected.getString("canvas_height")
                fps = selected.getString("fps")
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(canvasWidth, { canvasWidth = it; presetIndex = -1 }, label = { Text(tr("Width")) }, singleLine = true, modifier = Modifier.weight(1f), enabled = !busy)
                OutlinedTextField(canvasHeight, { canvasHeight = it; presetIndex = -1 }, label = { Text(tr("Height")) }, singleLine = true, modifier = Modifier.weight(1f), enabled = !busy)
            }
            val rates = schema.getJSONArray("frame_rates").objects()
            ChoiceInput(tr("FPS"), rates.first { it.getString("value") == fps }.getString("label"),
                rates.map { it.getString("label") }, !busy) { fps = rates[it].getString("value"); presetIndex = -1 }
        } },
        confirmButton = { TextButton(enabled = !busy && name.isNotBlank(), onClick = {
            action {
                if (!create) return@action
                if (projectServer.isNotEmpty()) projectServerAccess()
                loadProject(name) {
                    JSONObject().put("op", "create")
                        .put("name", name).put("canvas_width", canvasWidth).put("canvas_height", canvasHeight)
                        .put("fps", fps).put("tags", tags).put("server", projectServer).apply {
                            if (projectServer.isEmpty()) put("directory", files.projectDirectory().absolutePath)
                        }
                }
                create = false
            }
        }) { Text(tr("Create")) } },
        dismissButton = { TextButton(onClick = { create = false }) { Text(tr("Cancel")) } })
    if (choices.isNotEmpty()) {
        val dismiss = {
            choices = emptyList()
            files.cancelOpen()
        }
        AlertDialog(onDismissRequest = dismiss,
            title = { Text(tr("Open Project")) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    ChoiceMenuItems(choices.map { it.nameWithoutExtension }) { index ->
                        val file = choices[index]
                        choices = emptyList()
                        open(file.absolutePath)
                    }
                }
            },
            confirmButton = { TextButton(onClick = dismiss) { Text(tr("Cancel")) } })
    }
    if (comment) AlertDialog(
        modifier = Modifier.imePadding(),
        onDismissRequest = { comment = false; commentTarget = null }, title = { Text(tr("Add Comment")) },
        text = { OutlinedTextField(commentText, { commentText = it }, label = { Text(tr("Comment")) }) },
        confirmButton = { TextButton(enabled = commentText.isNotBlank(), onClick = {
            comment = false
            val target = commentTarget
            commentTarget = null
            action { timeline.request("track_add", "action" to "Comment", "text" to commentText, *targetArguments(checkNotNull(target))) }
        }) { Text(tr("Add")) } }, dismissButton = { TextButton(onClick = { comment = false; commentTarget = null }) { Text(tr("Cancel")) } })
    trackMenuTarget?.let { savedTarget ->
        val destination = JSONObject(savedTarget)
        val entries = schema.optJSONObject("track_add")?.optJSONArray(destination.optString("kind"))
        AdaptiveMenu(expanded = true, bottomSheet = destination.getBoolean("bottom_sheet"), dismiss = { trackMenuTarget = null },
            offset = timeline.menuOrigin + DpOffset(destination.getDouble("x").dp, destination.getDouble("y").dp), atPoint = true) {
            for (index in 0 until (entries?.length() ?: 0)) {
                val entry = entries!!.getJSONObject(index)
                if (entry.optBoolean("separator")) HorizontalDivider()
                else DropdownMenuItem(text = { Text(tr(entry.getString("label"))) }, enabled = !busy, onClick = {
                    trackMenuTarget = null
                    when {
                        entry.optBoolean("needs_file") -> { importTarget = savedTarget; importFile.launch(arrayOf("*/*")) }
                        entry.optBoolean("needs_text") -> { commentTarget = savedTarget; commentText = ""; comment = true }
                        else -> action { timeline.request("track_add", "action" to entry.getString("action"), *targetArguments(savedTarget)) }
                    }
                })
            }
        }
    }
    (error ?: serverNotice)?.let { message ->
        val failed = error != null
        val dismiss = { if (failed) error = null else serverNotice = null }
        AlertDialog(onDismissRequest = dismiss,
            title = { Text(tr(if (failed) "Operation failed" else "Project Server Changed")) },
            text = { Text(message) },
            confirmButton = { TextButton(onClick = dismiss) { Text(tr("Close")) } })
    }
    if (project != null && exportSettings) {
        val projectPath = project.getString("path")
        MediaExportSettings(timeline, projectPath, !busy && pendingExport == null, { exportSettings = false }) { kind, values ->
            pickExport(kind, projectPath, values)
        }
    }
    event.optJSONObject("export")?.let { export ->
        ExportProgress(export, !busy, { destination -> action { showExportInFiles(context, destination) } }) { operation ->
            action { timeline.request(operation, "id" to export.getString("id")) }
        }
    }
    }
}

private fun targetArguments(saved: String): Array<Pair<String, Any>> {
    val target = JSONObject(saved)
    return listOf("project_path", "kind", "track", "track_id", "position", "import_targets").filter { target.has(it) && !target.isNull(it) }
        .map { it to target.get(it) }.toTypedArray()
}

private data class ProjectFilter(val url: String, val name: String, val icon: String)

@Composable
internal fun AppLogo(size: Dp) {
    val resources = LocalResources.current
    val configuration = LocalConfiguration.current
    val theme = LocalContext.current.theme
    val logoPixels = with(LocalDensity.current) { size.roundToPx() }
    val logo = remember(resources, configuration, theme, logoPixels) {
        resources.getDrawable(R.mipmap.ic_launcher, theme).toBitmap(logoPixels, logoPixels).asImageBitmap()
    }
    Image(logo, contentDescription = null, modifier = Modifier.size(size))
}

@Composable
private fun ProjectLoadingScreen(projectName: String?) {
    Box(Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
            AndroidView(
                modifier = Modifier.size(160.dp, 180.dp),
                factory = ::LoadingShrimpView,
            )
            Text(tr("Loading project…"), style = MaterialTheme.typography.titleLarge)
            if (!projectName.isNullOrEmpty()) {
                Text(projectName, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1,
                    overflow = TextOverflow.Ellipsis)
            }
            LinearProgressIndicator(Modifier.width(144.dp))
        }
    }
}

private class LoadingShrimpView(context: Context) : View(context) {
    private val gif = ImageDecoder.decodeDrawable(
        ImageDecoder.createSource(context.assets, "loading-shrimp.gif"),
    ) as AnimatedImageDrawable
    private val frame = Bitmap.createBitmap(gif.intrinsicWidth, gif.intrinsicHeight, Bitmap.Config.ARGB_8888)
    private val frameCanvas = Canvas(frame)
    private val destination = Rect()
    private val paint = Paint().apply { isFilterBitmap = false }

    init {
        gif.setBounds(0, 0, frame.width, frame.height)
        gif.callback = this
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        gif.start()
    }

    override fun onDetachedFromWindow() {
        gif.stop()
        super.onDetachedFromWindow()
    }

    override fun verifyDrawable(who: Drawable) = who === gif || super.verifyDrawable(who)

    override fun invalidateDrawable(drawable: Drawable) {
        if (drawable === gif) invalidate() else super.invalidateDrawable(drawable)
    }

    override fun onDraw(canvas: Canvas) {
        // Android versions without GIF sampling control draw into the same native-size frame.
        frame.eraseColor(android.graphics.Color.TRANSPARENT)
        gif.draw(frameCanvas)
        destination.set(0, 0, width, height)
        canvas.drawBitmap(frame, null, destination, paint)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Launcher(projects: List<JSONObject>, filters: List<ProjectFilter>?, version: String, enabled: Boolean,
    refreshing: Boolean, refresh: () -> Unit,
    create: () -> Unit, open: () -> Unit, settings: () -> Unit, delete: (JSONObject) -> Unit, select: (JSONObject) -> Unit) {
    var search by rememberSaveable { mutableStateOf("") }
    var pendingDelete by remember { mutableStateOf<JSONObject?>(null) }
    val settingsButton: @Composable () -> Unit = {
        ActionIcon("applications-system-symbolic", "Settings", enabled, action = settings)
    }
    var source by rememberSaveable { mutableStateOf("") }
    LaunchedEffect(filters) {
        if (filters != null && filters.none { it.url == source }) source = ""
    }
    val appIdentity: @Composable () -> Unit = {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            // The adaptive icon scales up its foreground by the extra inset on each side.
            val foregroundScale = 1f + 2f * AdaptiveIconDrawable.getExtraInsetFraction()
            Image(painterResource(R.drawable.shrimply), contentDescription = null,
                modifier = Modifier.size(56.dp).scale(foregroundScale))
            Column {
                Text(tr("Shrimply"), style = MaterialTheme.typography.titleMedium)
                Text(version, style = MaterialTheme.typography.labelMedium)
            }
        }
    }
    val projectsPane: @Composable ColumnScope.() -> Unit = {
        Text(tr("Projects"), Modifier.padding(horizontal = 12.dp), style = MaterialTheme.typography.titleMedium)
        Row(Modifier.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            SearchInput(search, { search = it }, enabled, tr("Search Projects"), Modifier.weight(1f))
            ActionIcon("list-add-symbolic", "Create Project", enabled, action = create)
            ActionIcon("document-open-symbolic", "Open Project", enabled, action = open)
        }
        val query = search.trim()
        val visible = remember(projects, query, source) { projects.filter { project ->
            val server = project.optJSONObject("remote")?.getString("server")
            (source.isEmpty() || source == (server ?: "local")) &&
                sequenceOf(project.getString("name"), project.optString("path"), server.orEmpty(),
                    project.getJSONArray("tags").toString()).any { it.contains(query, ignoreCase = true) }
        } }
        PullToRefreshBox(isRefreshing = refreshing, onRefresh = refresh, modifier = Modifier.weight(1f)) {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (visible.isEmpty()) item {
                    Box(Modifier.fillParentMaxSize(), contentAlignment = Alignment.Center) {
                        Text(tr(if (query.isEmpty()) "No Projects" else "No Matching Projects"))
                    }
                }
                items(visible) { project ->
                    val server = project.optJSONObject("remote")?.getString("server")
                    val access = project.optLong("opened_at").takeIf { it > 0 }?.let {
                        val date = java.text.DateFormat.getDateTimeInstance().format(java.util.Date(it * 1000))
                        tr("Last opened %{date}").replace("%{date}", date)
                    }
                    val details = listOfNotNull(access, server).joinToString(" · ")
                    var rowMenu by remember(project) { mutableStateOf(false) }
                    Card(shape = MaterialTheme.shapes.medium) {
                        ListItem(headlineContent = { Text(project.getString("name")) },
                            leadingContent = {
                                Icon(iconVector(if (server == null) "folder-open-symbolic" else "folder-remote-symbolic"),
                                    null, Modifier.size(16.dp))
                            },
                            trailingContent = {
                                Box {
                                    ActionIcon("view-more-symbolic", "Project options", enabled) { rowMenu = true }
                                    DropdownMenu(expanded = rowMenu, onDismissRequest = { rowMenu = false }) {
                                        DropdownMenuItem(text = { Text(tr("Delete Project…")) },
                                            onClick = { rowMenu = false; pendingDelete = project })
                                    }
                                }
                            },
                            colors = ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
                            supportingContent = details.takeIf { it.isNotEmpty() }?.let { value ->
                                { Text(value, maxLines = 2, overflow = TextOverflow.Ellipsis) }
                            },
                            modifier = Modifier.clickable(enabled = enabled) { select(project) })
                    }
                }
            }
        }
    }
    val sourceListSpacing = Modifier.padding(top = 8.dp)
    BoxWithConstraints(Modifier.fillMaxSize()) {
        if (maxWidth >= ExpandedWidth) Row(Modifier.fillMaxSize()) {
            Column(Modifier.width(212.dp).fillMaxHeight().padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)) {
                appIdentity()
                LazyColumn(sourceListSpacing.weight(1f)) {
                    items(filters.orEmpty(), key = { it.url }) { filter ->
                        NavigationDrawerItem(label = { Text(filter.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            icon = { Icon(iconVector(filter.icon), null, Modifier.size(20.dp)) },
                            selected = source == filter.url, onClick = { source = filter.url })
                    }
                }
                settingsButton()
            }
            Column(Modifier.weight(1f).fillMaxHeight().background(MaterialTheme.colorScheme.surfaceContainerLow),
                verticalArrangement = Arrangement.spacedBy(8.dp), content = projectsPane)
        } else Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(Modifier.padding(start = 12.dp, top = 12.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.weight(1f)) { appIdentity() }
                settingsButton()
            }
            LazyRow(modifier = sourceListSpacing, contentPadding = PaddingValues(horizontal = 12.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(filters.orEmpty(), key = { it.url }) { filter ->
                    FilterChip(selected = source == filter.url, onClick = { source = filter.url },
                        label = { Text(filter.name) }, leadingIcon = { Icon(iconVector(filter.icon), null, Modifier.size(18.dp)) })
                }
            }
            projectsPane()
        }
    }
    pendingDelete?.let { project ->
        val cancel = { pendingDelete = null }
        val message = if (project.optJSONObject("remote") == null) "Permanently delete this project file?"
                      else "Delete this project from the server for everyone?"
        AlertDialog(onDismissRequest = cancel, title = { Text(project.getString("name")) },
            text = { Text(tr(message)) }, dismissButton = { TextButton(onClick = cancel) { Text(tr("Cancel")) } },
            confirmButton = { TextButton(onClick = { cancel(); delete(project) }) { Text(tr("Delete Project")) } })
    }
}

@Composable
private fun ActionIcon(icon: String, description: String, enabled: Boolean = true,
    iconSize: Dp = 16.dp, targetSize: Dp = 48.dp, action: () -> Unit) {
    IconButton(onClick = action, enabled = enabled, modifier = Modifier.size(targetSize)) { Icon(iconVector(icon), tr(description), Modifier.size(iconSize)) }
}

@Composable
private fun ProjectTitle(name: String, enabled: Boolean, modifier: Modifier, rename: (String) -> Unit) {
    var editing by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    var draft by remember { mutableStateOf("") }
    val request = remember { FocusRequester() }
    val style = MaterialTheme.typography.titleMedium.copy(
        color = MaterialTheme.colorScheme.onSurface, textAlign = TextAlign.Center,
    )
    fun finish(commit: Boolean) {
        if (!editing) return
        editing = false
        focused = false
        if (commit && draft != name) rename(draft)
    }
    Box(modifier, contentAlignment = Alignment.Center) {
        if (editing) {
            InspectorInput(Modifier.fillMaxWidth(), enabled, focused = focused) {
                TextInput(draft, { draft = it }, enabled, tr("Project Name"),
                    modifier = Modifier.weight(1f).focusRequester(request).onFocusChanged {
                        if (it.isFocused) focused = true else if (focused) finish(true)
                    },
                    style = style, onSubmit = { finish(true) }, onEscape = { finish(false) },
                )
            }
            LaunchedEffect(Unit) { request.requestFocus() }
        } else {
            Text(name, modifier = Modifier.clickable(enabled = enabled) { draft = name; editing = true },
                style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Editor(timeline: TimelineSession, files: ProjectFiles, project: JSONObject, playback: JSONObject, status: JSONObject, enabled: Boolean,
    onError: (String) -> Unit, syncError: String?, selectFile: (JSONObject) -> Unit, command: (String, Array<out Pair<String, Any>>) -> Unit,
    activateProjectMenu: (String) -> Unit, export: () -> Unit, viewChange: (JSONObject, () -> Unit) -> Unit,
    pendingOperation: String? = null, windowCaption: WindowCaption = WindowCaption(),
    onFullscreenChanged: (Boolean) -> Unit = {}) {
    var fullscreen by rememberSaveable(project.getString("path")) { mutableStateOf(false) }
    var scopesOpen by rememberSaveable(project.getString("path")) { mutableStateOf(false) }
    var rgbParade by rememberSaveable(project.getString("path")) { mutableStateOf(false) }
    var scopeWidth by rememberSaveable { mutableFloatStateOf(320f) }
    val context = LocalContext.current
    val previewControls = timeline.snapshot.value.getJSONObject("preview_controls")
    val toolRail = remember(timeline) { EditorToolRail(previewControls.getJSONObject("rail")) }
    val serial = previewControls.optLong("clipboard_serial")
    LaunchedEffect(serial) {
        if (serial != 0L) {
            try {
                copyPreviewText(context, timeline.request("preview_copy_text", "serial" to serial))
            } catch (cancelled: kotlinx.coroutines.CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                onError(error.message.orEmpty())
            }
        }
    }
    val inspectorState = rememberSaveableStateHolder()
    val projectScope = rememberCoroutineScope()
    var settingsDocument by remember(project.getString("path")) { mutableStateOf<JSONObject?>(null) }
    var settingsOpen by remember(project.getString("path")) { mutableStateOf(false) }
    suspend fun requestSettings(request: JSONObject): JSONObject =
        timeline.request(request.put("op", "project_settings_dialog").put("project_path", project.getString("path")))
    fun settingsRequest(request: JSONObject = JSONObject()) {
        projectScope.launch {
            try {
                val document = requestSettings(request)
                if (settingsOpen && !request.optBoolean("close")) settingsDocument = document
            } catch (error: Exception) { onError(error.message.orEmpty()) }
        }
    }
    val paneDividerSize = remember { NativeLayout.panelDividerWidth().dp }
    BackHandler(fullscreen) { fullscreen = false }
    DisposableEffect(fullscreen) {
        onFullscreenChanged(fullscreen)
        onDispose { onFullscreenChanged(false) }
    }
    val layout = timeline.snapshot.value.getJSONObject("editor_layout")
    var timelineDraft by remember { mutableStateOf<Float?>(null) }
    var inspectorDraft by remember { mutableStateOf<Float?>(null) }
    val timelineFraction = timelineDraft ?: layout.getDouble("timeline_fraction").toFloat()
    val inspectorWidth = inspectorDraft ?: layout.getDouble("inspector_width").toFloat()
    val currentTimelineFraction by rememberUpdatedState(timelineFraction)
    val currentInspectorWidth by rememberUpdatedState(inspectorWidth)
    val inspectorDragInteraction = remember { MutableInteractionSource() }
    val timelineDragInteraction = remember { MutableInteractionSource() }
    val inspectorOpen = layout.getBoolean("inspector_visible")
    val timelineOpen = layout.getBoolean("timeline_visible")
    val inspectSerial = timeline.snapshot.value.optJSONObject("timeline")?.optLong("inspect_serial") ?: 0L
    var inspectOwner by rememberSaveable { mutableStateOf(timeline.identity) }
    var consumedInspectSerial by rememberSaveable { mutableLongStateOf(inspectSerial) }
    LaunchedEffect(inspectSerial, timeline.identity) {
        if (inspectOwner != timeline.identity) {
            inspectOwner = timeline.identity
            consumedInspectSerial = inspectSerial
        } else if (inspectSerial > consumedInspectSerial) {
            consumedInspectSerial = inspectSerial
            if (!inspectorOpen) viewChange(JSONObject().put("inspector_visible", true)) {}
        }
    }
    LaunchedEffect(inspectorOpen, project.getString("path")) {
        command("inspector_visible", arrayOf("visible" to inspectorOpen, "project_path" to project.getString("path")))
    }
    val density = LocalDensity.current.density
    settingsDocument?.let { document ->
        val close = {
            settingsOpen = false
            settingsDocument = null
            settingsRequest(JSONObject().put("close", true))
        }
        AlertDialog(
            onDismissRequest = close,
            title = {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(tr("Project Settings"), modifier = Modifier.weight(1f))
                    ActionIcon("window-close-symbolic", "Close", action = close)
                }
            },
            text = {
                Inspector(timeline, document, enabled, { fields ->
                    val payload = JSONObject()
                    fields.forEach { (key, value) -> payload.put(key, value) }
                    settingsRequest(JSONObject().put("command", payload))
                }, Modifier.fillMaxWidth().heightIn(max = 480.dp), numericRequest = { payload ->
                    val response = requestSettings(JSONObject().put("numeric", payload))
                    response.optJSONObject("document")?.let { if (settingsOpen) settingsDocument = it }
                    if (response.has("numeric_error")) error(response.getString("numeric_error"))
                    response.getJSONObject("number_response")
                }) {}
            },
            confirmButton = {},
        )
    }
    val divider = MaterialTheme.colorScheme.outlineVariant
    val caption = if (!fullscreen) windowCaption else WindowCaption()
    val systemInsets = ComposeInsets.systemBars.union(ComposeInsets.displayCutout)
    val safeInsets = if (caption.height > 0) systemInsets.exclude(ComposeInsets.captionBar)
        .union(ComposeInsets.statusBars).union(ComposeInsets.displayCutout) else systemInsets
    BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(safeInsets).background(MaterialTheme.colorScheme.background)
        .fileDropTarget(timeline, files, project.getString("path"), false, onError)) {
        val availableWidth = maxWidth.value
        val minInspectorWidth = remember { NativeLayout.inspectorMinWidth() }
        val maxInspectorWidth = NativeLayout.inspectorMaxWidth(availableWidth)
        val sideBySide = !NativeLayout.inspectorOverlay(availableWidth)
        val expandedMinimum = if (sideBySide) minInspectorWidth else maxOf(minInspectorWidth, OverlayInspectorMinimumWidth.value)
        val expandedInspectorWidth = inspectorWidth.coerceIn(expandedMinimum.coerceAtMost(maxInspectorWidth), maxInspectorWidth).dp
        val compact = NativeLayout.compactControls(maxWidth.value, maxHeight.value)
        val toolSize = toolRail.slotSize(compact)
        Column(Modifier.fillMaxSize()) {
            if (!fullscreen) WindowCaptionHeader(caption,
                title = { modifier, targetSize ->
                    val titleActionSize = minOf(targetSize, toolSize)
                    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(titleActionSize), contentAlignment = Alignment.Center) {
                            val saveError = syncError.orEmpty().ifEmpty {
                                if (status.isNull("save_error")) "" else status.optString("save_error")
                            }
                            when {
                                saveError.isNotEmpty() -> ActionIcon("dialog-error-symbolic", "Save Failed",
                                    targetSize = titleActionSize) { onError(saveError) }
                                status.optString("save_state") in listOf("pending", "saving") ->
                                    ActivityIndicator("document-save-symbolic", tr("Saving"), busy = true)
                            }
                        }
                        ProjectTitle(project.getString("name"), enabled, Modifier.weight(1f, fill = false)) { name ->
                            command("rename_project", arrayOf("name" to name, "project_path" to project.getString("path")))
                        }
                        ActionIcon("sliders-symbolic", "Project Settings", enabled, targetSize = titleActionSize) {
                            settingsOpen = true
                            settingsRequest()
                        }
                    }
                },
                left = { modifier, targetSize -> Row(modifier) {
                    val controls = listOf(
                        Triple("sidebar-show-symbolic", tr("Toggle Inspector"), inspectorOpen) to
                            { checked: Boolean -> viewChange(JSONObject().put("inspector_visible", checked)) {} },
                        Triple("bottom-sheet-symbolic", tr("Toggle Timeline"), timelineOpen) to
                            { checked: Boolean -> viewChange(JSONObject().put("timeline_visible", checked)) {} },
                        Triple("sidebar-show-right-symbolic", tr("Toggle Scopes"), scopesOpen) to
                            { checked: Boolean -> scopesOpen = checked },
                    )
                    for ((control, toggle) in controls) {
                        val (icon, label, checked) = control
                        IconToggleButton(checked = checked, onCheckedChange = toggle, enabled = enabled, modifier = Modifier.size(targetSize)) {
                            Icon(iconVector(icon), label, Modifier.size(16.dp))
                        }
                    }
                } },
                right = { modifier, targetSize -> Row(modifier) {
                    status.optJSONObject("project_menu")?.let { menu ->
                        AdaptiveMenuButton(enabled, Modifier.size(targetSize), icon = {
                            Icon(iconVector(menu.getString("icon")), menu.getString("label"), Modifier.size(16.dp))
                        }) { dismiss ->
                            ProjectMenuItems(menu, dismiss, activateProjectMenu)
                            HorizontalDivider()
                            DropdownMenuItem(text = { Text(tr("Export")) }, enabled = enabled, onClick = { dismiss(); export() })
                        }
                    }
                } })
            if (!fullscreen) HorizontalDivider()
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                val availableHeight = NativeLayout.splitPaneExtent(maxHeight.value, paneDividerSize.value, 1f)
                val minimumTimelineFraction = if (availableHeight > 0f) (TimelineMinimumHeight.value / availableHeight).coerceAtMost(MaximumTimelineFraction) else MaximumTimelineFraction
                val inspectorSize = expandedInspectorWidth
                val timelineSize = NativeLayout.splitPaneExtent(maxHeight.value, paneDividerSize.value,
                    timelineFraction.coerceIn(minimumTimelineFraction, MaximumTimelineFraction)).dp
                val dividerSize = paneDividerSize
                EditorPanes(
                    inspectorWidth = expandedInspectorWidth.value,
                    timelineFraction = timelineFraction.coerceIn(minimumTimelineFraction, MaximumTimelineFraction),
                    inspectorVisible = inspectorOpen && !fullscreen,
                    timelineVisible = timelineOpen && !fullscreen,
                    preview = {
                        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.previewBackground) {
                            BoxWithConstraints(Modifier.fillMaxSize()) {
                                val previewCompact = NativeLayout.compactControls(maxWidth.value, maxHeight.value)
                                val maxScopeWidth = maxWidth.value / 2
                                val minScopeWidth = minOf(80f, maxScopeWidth)
                                val visibleScopeWidth = scopeWidth.coerceIn(minScopeWidth, maxScopeWidth).dp
                                Column(Modifier.fillMaxSize()) {
                                    Box(Modifier.weight(1f).fillMaxWidth()) {
                                        Row(Modifier.fillMaxSize()) {
                                            if (!fullscreen) PreviewControls(timeline, previewControls, toolRail, previewCompact, pendingOperation)
                                            Box(Modifier.weight(1f).fillMaxHeight()) {
                                                NativePreview(timeline, Modifier.fillMaxSize())
                                                PreviewContextMenu(timeline)
                                            }
                                            if (scopesOpen && !fullscreen) {
                                                VerticalDivider(thickness = paneDividerSize, color = divider)
                                                ScopesPane(timeline, rgbParade, { rgbParade = it }, onError,
                                                    Modifier.width(visibleScopeWidth).fillMaxHeight())
                                            }
                                        }
                                        if (scopesOpen && !fullscreen) {
                                            val interaction = remember { MutableInteractionSource() }
                                            VerticalDragHandle(
                                                modifier = Modifier.align(Alignment.CenterEnd)
                                                    .offset(x = -visibleScopeWidth + PaneHandleTargetSize / 2)
                                                    .size(PaneHandleTargetSize)
                                                    .draggable(
                                                        state = rememberDraggableState { delta ->
                                                            scopeWidth = (visibleScopeWidth.value - delta / density)
                                                                .coerceIn(minScopeWidth, maxScopeWidth)
                                                        },
                                                        orientation = Orientation.Horizontal,
                                                        interactionSource = interaction,
                                                    ),
                                                interactionSource = interaction,
                                            )
                                        }
                                    }
                                    Transport(playback, enabled, command, previewCompact, fullscreen) { fullscreen = !fullscreen }
                                }
                            }
                        }
                    },
                    inspector = {
                        val inspector = timeline.snapshot.value.optJSONObject("inspector")
                        val surface = Modifier.fillMaxSize().let {
                            if (inspector?.has("media_bin") == true)
                                it.fileDropTarget(timeline, files, project.getString("path"), false, onError, mediaBin = true)
                            else it
                        }
                        Surface(surface, color = MaterialTheme.colorScheme.surfaceContainerLow) {
                            inspectorState.SaveableStateProvider("inspector") {
                                val timelineInset = if (timelineOpen) timelineSize + dividerSize else 0.dp
                                val inspectorIme = ComposeInsets.ime.exclude(ComposeInsets(bottom = timelineInset))
                                Inspector(timeline, inspector, enabled,
                                    { arguments -> command("inspector", arrayOf("project_path" to project.getString("path"), *arguments)) },
                                    Modifier.fillMaxSize().windowInsetsPadding(inspectorIme), selectFile = selectFile)
                            }
                        }
                    },
                    timeline = {
                        Surface(Modifier.fillMaxSize().clipToBounds(), color = MaterialTheme.colorScheme.background) {
                            Column(Modifier.fillMaxSize()) {
                                HorizontalDivider(thickness = paneDividerSize, color = divider)
                                Row(Modifier.weight(1f).fillMaxWidth()) {
                                    val toolsProgress = timeline.snapshot.value.optJSONObject("timeline")?.getDouble("tools_progress")?.toFloat() ?: 0f
                                    Box(Modifier.width(toolSize * toolsProgress).fillMaxHeight().clipToBounds()) {
                                        Column(Modifier.requiredWidth(toolSize).fillMaxHeight().verticalScroll(rememberScrollState()),
                                            horizontalAlignment = Alignment.CenterHorizontally) {
                                            val tools = timeline.snapshot.value.optJSONObject("timeline")?.optJSONArray("tools")
                                            for (index in 0 until (tools?.length() ?: 0)) {
                                                val tool = checkNotNull(tools).getJSONObject(index)
                                                if (index > 0 && tool.getInt("section") != tools.getJSONObject(index - 1).getInt("section")) EditorToolDivider(toolRail)
                                                EditorToolButton(toolRail, toolSize, checked = tool.getBoolean("active"), enabled = enabled,
                                                    onCheckedChange = { command("timeline_tool", arrayOf("id" to tool.getString("id"))) }) {
                                                    Icon(iconVector(tool.getString("icon")), tr(tool.getString("label")), Modifier.size(toolRail.iconSize))
                                                }
                                            }
                                        }
                                    }
                                    Box(Modifier.weight(1f).fillMaxHeight()) {
                                        NativeSurface(timeline, Modifier.fillMaxSize()
                                            .fileDropTarget(timeline, files, project.getString("path"), true, onError))
                                        CanvasButtonIndication(timeline)
                                    }
                                }
                            }
                        }
                    },
                )
                if (sideBySide && inspectorOpen && !fullscreen) {
                    Box(Modifier.offset { IntOffset(inspectorSize.roundToPx(), 0) }.width(paneDividerSize)
                        .height(maxHeight - if (timelineOpen) timelineSize + dividerSize else 0.dp).background(divider))
                    VerticalDragHandle(
                        modifier = Modifier.align(Alignment.TopStart)
                            .offset(x = inspectorSize + paneDividerSize / 2 - PaneHandleTargetSize / 2,
                                y = (maxHeight - if (timelineOpen) timelineSize + dividerSize else 0.dp) / 2 - PaneHandleTargetSize / 2)
                            .size(PaneHandleTargetSize).zIndex(2f)
                            .draggable(
                                state = rememberDraggableState { delta ->
                                    inspectorDraft = ((inspectorDraft ?: currentInspectorWidth) + delta / density)
                                        .coerceIn(minInspectorWidth, maxInspectorWidth.coerceAtLeast(minInspectorWidth))
                                },
                                orientation = Orientation.Horizontal,
                                enabled = enabled,
                                interactionSource = inspectorDragInteraction,
                                onDragStopped = {
                                    inspectorDraft?.let { preferred -> viewChange(JSONObject().put("inspector_width", preferred)) { inspectorDraft = null } }
                                },
                            ),
                        interactionSource = inspectorDragInteraction,
                    )
                }
                if (timelineOpen && !fullscreen) {
                    Box(Modifier.align(Alignment.BottomCenter)
                        .offset(y = -timelineSize - dividerSize / 2 + PaneHandleTargetSize / 2)
                        .size(PaneHandleTargetSize).zIndex(2f)
                        .draggable(
                            state = rememberDraggableState { delta ->
                                if (availableHeight > 0f) timelineDraft = ((timelineDraft ?: currentTimelineFraction)
                                    .coerceIn(minimumTimelineFraction, MaximumTimelineFraction) - delta / density / availableHeight)
                                    .coerceIn(minimumTimelineFraction, MaximumTimelineFraction)
                            },
                            orientation = Orientation.Vertical,
                            enabled = enabled,
                            interactionSource = timelineDragInteraction,
                            onDragStopped = {
                                timelineDraft?.let { preferred -> viewChange(JSONObject().put("timeline_fraction", preferred)) { timelineDraft = null } }
                            },
                        ), contentAlignment = Alignment.Center) {
                        VerticalDragHandle(Modifier.rotate(90f), interactionSource = timelineDragInteraction)
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Transport(playback: JSONObject, enabled: Boolean, command: (String, Array<out Pair<String, Any>>) -> Unit,
    compact: Boolean, fullscreen: Boolean, toggleFullscreen: () -> Unit) {
    val frames = playback.optLong("total_frames").coerceAtLeast(0)
    val position = playback.optLong("position_frame").coerceIn(0, frames)
    var seeking by remember { mutableStateOf<Float?>(null) }
    val iconSize = if (compact) 12.dp else 16.dp
    val targetSize = if (compact) 40.dp else 48.dp
    val sliderInteraction = remember { MutableInteractionSource() }
    val seek: (Float) -> Unit = { seeking = it }
    val finishSeek: () -> Unit = { seeking?.let { command("seek", arrayOf("frame" to (it * frames).toLong())) }; seeking = null }
    val value = seeking ?: if (frames == 0L) 0f else position.toFloat() / frames
    val transport: @Composable () -> Unit = {
        ActionIcon("media-seek-backward-symbolic", "Step back one frame", enabled, iconSize, targetSize) { command("step", arrayOf("frames" to -1)) }
        val playing = playback.optBoolean("playing")
        ActionIcon(if (playing) "media-playback-pause-symbolic" else "media-playback-start-symbolic", if (playing) "Pause" else "Play", enabled && frames > 0, iconSize, targetSize) { command(if (playing) "pause" else "play", emptyArray()) }
        ActionIcon("media-seek-forward-symbolic", "Step forward one frame", enabled, iconSize, targetSize) { command("step", arrayOf("frames" to 1)) }
    }
    val seekSlider: @Composable RowScope.() -> Unit = {
        if (compact) Slider(value = value, onValueChange = seek, onValueChangeFinished = finishSeek,
            enabled = enabled && frames > 0, modifier = Modifier.weight(1f).height(32.dp), interactionSource = sliderInteraction,
            thumb = { SliderDefaults.Thumb(interactionSource = sliderInteraction, enabled = enabled && frames > 0, thumbSize = DpSize(4.dp, 16.dp)) },
            track = { state -> SliderDefaults.Track(sliderState = state, enabled = enabled && frames > 0, drawStopIndicator = null) })
        else Slider(value = value, onValueChange = seek, onValueChangeFinished = finishSeek, enabled = enabled && frames > 0, modifier = Modifier.weight(1f))
    }
    val fullscreenControl: @Composable () -> Unit = {
        ActionIcon(if (fullscreen) "view-restore-symbolic" else "view-fullscreen-symbolic",
            if (fullscreen) "Exit fullscreen" else "Fullscreen preview", enabled, iconSize, targetSize, toggleFullscreen)
    }
    CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides targetSize) {
        BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 8.dp)) {
            val stacked = NativeLayout.transportStacked(maxWidth.value)
            val time: @Composable (Modifier) -> Unit = { modifier ->
                Text(playback.optString("time_label", "00:00:00.00 / 00:00:00.00"), modifier.padding(start = 8.dp),
                    maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.End,
                    fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.labelMedium)
            }
            Column(Modifier.fillMaxWidth()) {
                if (stacked) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) { seekSlider(); fullscreenControl() }
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) { transport(); time(Modifier.weight(1f)) }
                } else Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) { transport(); seekSlider(); time(Modifier); fullscreenControl() }
            }
        }
    }
}
