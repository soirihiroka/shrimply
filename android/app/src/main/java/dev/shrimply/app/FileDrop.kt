package dev.shrimply.app

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.draganddrop.dragAndDropTarget
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import android.view.DragEvent
import androidx.compose.ui.Modifier
import androidx.compose.ui.draganddrop.DragAndDropEvent
import androidx.compose.ui.draganddrop.DragAndDropTarget
import androidx.compose.ui.draganddrop.toAndroidDragEvent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

internal const val projectFileDragMime = "application/x-shrimply-project-file"

private data class ProjectFileHover(val payload: String, val position: Offset) {
    fun request(operation: String, project: String): JSONObject = JSONObject()
        .put("op", operation).put("project_path", project).put("payload", payload)
        .put("point", JSONObject().put("x", position.x).put("y", position.y))
}

/** Only URI leases, coordinates, and native presentation live here. Rust owns the import. */
@Composable
internal fun Modifier.fileDropTarget(
    timeline: TimelineSession,
    files: ProjectFiles,
    projectPath: String?,
    atTimeline: Boolean,
    onError: (String) -> Unit,
    mediaBin: Boolean = false,
): Modifier {
    val activity = checkNotNull(LocalActivity.current)
    val density = LocalDensity.current.density
    val scope = rememberCoroutineScope()
    val currentPath by rememberUpdatedState(projectPath)
    val report by rememberUpdatedState(onError)
    val coordinates = remember { arrayOfNulls<LayoutCoordinates>(1) }
    var pending by remember(timeline, projectPath) { mutableStateOf<String?>(null) }
    val active = remember(timeline, projectPath) { booleanArrayOf(true) }
    DisposableEffect(timeline, projectPath) {
        onDispose {
            active[0] = false
            pending?.let { encoded ->
                val session = JSONObject(encoded)
                scope.launch(NonCancellable, start = CoroutineStart.UNDISPATCHED) {
                    runCatching { timeline.request("file_drop_cancel", "project_path" to session.getString("project_path"),
                        "id" to session.getString("id")) }
                }
            }
        }
    }
    val hover = remember(timeline, projectPath) { MutableStateFlow<ProjectFileHover?>(null) }
    if (atTimeline && projectPath != null) {
        LaunchedEffect(hover) {
            var previewSent = false
            hover.collect { event ->
                if (event !== hover.value || (event == null && !previewSent)) return@collect
                try {
                    val command = event?.request("file_drop_project_preview", projectPath)
                        ?: JSONObject().put("op", "file_drop_project_preview").put("project_path", projectPath)
                    previewSent = event != null
                    timeline.request(command)
                } catch (failure: CancellationException) {
                    throw failure
                } catch (failure: Exception) {
                    report(failure.message.orEmpty())
                }
            }
        }
    }
    val target = remember(timeline, files, activity, density, atTimeline, projectPath, mediaBin) {
        object : DragAndDropTarget {
            private var hovering = false

            private fun timelinePoint(event: DragEvent): Offset? {
                if (!atTimeline) return null
                val local = coordinates[0]?.takeIf { it.isAttached } ?: return null
                return local.localPositionOf(local.findRootCoordinates(), Offset(event.x, event.y)) / density
            }

            override fun onEntered(event: DragAndDropEvent) = onMoved(event)

            override fun onMoved(event: DragAndDropEvent) {
                val drag = event.toAndroidDragEvent()
                if (drag.clipDescription?.hasMimeType(projectFileDragMime) != true) return
                val payload = drag.localState as? String ?: return
                val point = timelinePoint(drag) ?: return
                hovering = true
                hover.value = ProjectFileHover(payload, point)
            }

            override fun onExited(event: DragAndDropEvent) {
                if (hovering) hover.value = null
                hovering = false
            }

            override fun onEnded(event: DragAndDropEvent) = onExited(event)

            override fun onDrop(event: DragAndDropEvent): Boolean {
                val project = currentPath ?: return false
                val androidEvent = event.toAndroidDragEvent()
                val clip = androidEvent.clipData ?: return false
                val point = timelinePoint(androidEvent)
                if (atTimeline && point == null) return false
                if (androidEvent.clipDescription?.hasMimeType(projectFileDragMime) == true) {
                    if (point == null || clip.itemCount != 1) return false
                    val payload = clip.getItemAt(0).text?.toString() ?: return false
                    hovering = false
                    hover.value = null
                    scope.launch(start = CoroutineStart.UNDISPATCHED) {
                        try {
                            timeline.request(ProjectFileHover(payload, point).request("file_drop_project_file", project))
                        } catch (failure: CancellationException) {
                            throw failure
                        } catch (failure: Exception) {
                            report(failure.message.orEmpty())
                        }
                    }
                    return true
                }
                val uris = (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }.distinct()
                if (uris.isEmpty()) return false
                val permission = activity.requestDragAndDropPermissions(androidEvent)
                // Enter the lease before returning to Android, even if the target is disposed.
                scope.launch(start = CoroutineStart.UNDISPATCHED) {
                    var id: String? = null
                    var handedOff = false
                    try {
                        val begin = JSONObject().put("op", "file_drop_begin").put("project_path", project).put("media_bin", mediaBin)
                        point?.let { begin.put("point", JSONObject().put("x", it.x).put("y", it.y)) }
                        val sessionId = withContext(NonCancellable) {
                            timeline.request(begin).getString("id").also { id = it }
                        }
                        for (uri in uris) files.importFile(uri) { name, path, descriptor ->
                            timeline.request("file_drop_file", "project_path" to project, "id" to sessionId,
                                "name" to name, "path" to path, descriptor = descriptor)
                        }
                        val result = withContext(NonCancellable) {
                            timeline.request("file_drop_commit", "project_path" to project, "id" to sessionId).also {
                                handedOff = !it.has("confirmation")
                            }
                        }
                        currentCoroutineContext().ensureActive()
                        if (!active[0]) throw kotlinx.coroutines.CancellationException("File drop target closed")
                        result.optJSONObject("confirmation")?.let { prompt ->
                            pending = JSONObject().put("id", id).put("project_path", project).put("prompt", prompt).toString()
                        }
                        handedOff = true
                    } catch (failure: Exception) {
                        if (failure !is kotlinx.coroutines.CancellationException) report(failure.message ?: failure.toString())
                    } finally {
                        try {
                            val abandoned = id
                            if (!handedOff && abandoned != null) withContext(NonCancellable) {
                                runCatching { timeline.request("file_drop_cancel", "project_path" to project, "id" to abandoned) }
                            }
                        } finally { permission?.release() }
                    }
                }
                return true
            }
        }
    }
    pending?.let { encoded ->
        val session = JSONObject(encoded)
        val prompt = session.getJSONObject("prompt")
        fun finish(accepted: Boolean) {
            pending = null
            scope.launch(NonCancellable, start = CoroutineStart.UNDISPATCHED) {
                try { timeline.request("file_drop_remux", "project_path" to session.getString("project_path"),
                    "id" to session.getString("id"), "accepted" to accepted) }
                catch (failure: Exception) { report(failure.message ?: failure.toString()) }
            }
        }
        RemuxConfirmation(prompt, ::finish)
    }
    return onGloballyPositioned { coordinates[0] = it }
            .dragAndDropTarget(shouldStartDragAndDrop = { event ->
            currentPath != null && (atTimeline || event.toAndroidDragEvent().clipDescription
                ?.hasMimeType(projectFileDragMime) != true)
        }, target = target)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun RemuxConfirmation(prompt: JSONObject, finish: (Boolean) -> Unit) {
    ModalBottomSheet(onDismissRequest = { finish(false) }) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text(prompt.getString("title"), style = MaterialTheme.typography.headlineSmall)
            Text(prompt.getString("body"))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                TextButton(onClick = { finish(false) }) { Text(prompt.getString("cancel_label")) }
                Button(onClick = { finish(true) }) { Text(prompt.getString("confirm_label")) }
            }
        }
    }
}
