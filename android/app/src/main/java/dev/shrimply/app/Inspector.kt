package dev.shrimply.app

import android.content.ClipData
import androidx.compose.foundation.draganddrop.dragAndDropSource
import androidx.compose.ui.draganddrop.DragAndDropTransferData
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CornerSize
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

internal fun JSONArray.objects(): List<JSONObject> = (0 until length()).map { getJSONObject(it) }

private fun JSONArray.stringSet(): Set<String> = (0 until length()).map(::getString).toSet()

/** Render localized Rust widget descriptions and forward their opaque commands. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun Inspector(timeline: TimelineSession, document: JSONObject?, enabled: Boolean, command: (Array<out Pair<String, Any>>) -> Unit, modifier: Modifier, numericRequest: (suspend (JSONObject) -> JSONObject)? = null,
    externalCategory: String? = null, selectFile: (JSONObject) -> Unit) {
    val categories = document?.optJSONArray("categories")?.objects().orEmpty()
    val category = categories.firstOrNull {
        if (externalCategory == null) it.getBoolean("selected") else it.getString("key") == externalCategory
    }
    val preview = document?.optJSONObject("preview")?.takeIf { category?.optString("key") == "preview" }
    var showInfo by remember(timeline.identity, document?.optString("target"), preview != null) { mutableStateOf(false) }
    val send: (JSONObject) -> Unit = { payload -> command(payload.keys().asSequence().map { it to payload.get(it) }.toList().toTypedArray()) }
    val bin = document?.optJSONObject("media_bin")
    val fileActions = bin?.getJSONArray("file_actions")
    val activeProjectPath by remember(timeline, bin != null) {
        derivedStateOf { if (bin == null) "" else timeline.snapshot.value.optJSONObject("project")?.optString("path").orEmpty() }
    }
    val projectPath = activeProjectPath
    var mediaQuery by rememberSaveable(timeline.identity) { mutableStateOf("") }
    var showMediaActions by remember { mutableStateOf(false) }
    var mediaActionPoint by remember { mutableStateOf<Offset?>(null) }
    val mediaActions: @Composable (() -> Unit) -> Unit = { dismiss ->
        bin?.getJSONArray("actions")?.objects()?.forEach { action ->
            DropdownMenuItem(text = { Text(action.getString("label")) },
                enabled = enabled && action.getBoolean("enabled"),
                onClick = {
                    dismiss()
                    if (action.getString("widget") == "file") selectFile(action)
                    else send(action.getJSONObject("command"))
                })
        }
    }
    val scope = rememberCoroutineScope()
    var mediaBinResult by remember(timeline.identity, projectPath) { mutableStateOf<JSONObject?>(null) }
    suspend fun refreshMediaBin(operation: String, vararg arguments: Pair<String, Any>) {
        val query = mediaQuery
        try {
            val result = timeline.request(operation, "project_path" to projectPath, "query" to query, *arguments)
            if (activeProjectPath == projectPath && mediaQuery == query) mediaBinResult = result
        } catch (cancelled: CancellationException) { throw cancelled }
        catch (_: Exception) { }
    }
    val paths = bin?.optJSONArray("paths")?.toString()
    LaunchedEffect(timeline.identity, projectPath, mediaQuery, paths) {
        if (bin != null) refreshMediaBin("media_bin_search")
    }
    val matchingFiles = mediaBinResult?.optJSONArray("paths")?.stringSet()
    val selectedFiles = mediaBinResult?.optJSONArray("selected_paths")?.stringSet().orEmpty()
    val selectionDrag = mediaBinResult?.optString("selected_drag").orEmpty()
    val contextMenu = if (bin == null) Modifier else Modifier.contextClick(PointerEventPass.Final) {
        mediaActionPoint = it
    }
    Column(modifier.clipToBounds()) {
        if (bin != null) Row(
            Modifier.fillMaxWidth().padding(start = 12.dp, end = 8.dp, top = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SearchInput(mediaQuery, { mediaQuery = it }, enabled, bin.getString("search_label"), Modifier.weight(1f))
            Box {
                IconButton(onClick = { showMediaActions = true }, enabled = enabled) {
                    Icon(iconVector("plus-symbolic"), bin.getString("add_label"), Modifier.size(16.dp))
                }
                val dismiss = { showMediaActions = false }
                DropdownMenu(expanded = showMediaActions, onDismissRequest = dismiss) {
                    mediaActions(dismiss)
                }
            }
        }
        if (externalCategory == null && categories.size > 1) {
            SingleChoiceSegmentedButtonRow(
                Modifier.align(Alignment.CenterHorizontally).padding(horizontal = 12.dp, vertical = 6.dp)
                    .horizontalScroll(rememberScrollState()).height(36.dp),
            ) {
                categories.forEachIndexed { index, candidate ->
                    SegmentedButton(
                        selected = candidate == category,
                        onClick = { send(candidate.getJSONObject("command")) },
                        shape = SegmentedButtonDefaults.itemShape(index, categories.size),
                        enabled = enabled,
                        contentPadding = PaddingValues(horizontal = 4.dp),
                        icon = { Icon(iconVector(candidate.getString("icon")), null, Modifier.size(16.dp)) },
                    ) {
                        Text(candidate.getString("label"), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
        val rows: @Composable (Modifier) -> Unit = { modifier ->
            LazyColumn(modifier.clipToBounds().then(contextMenu), contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp)) {
                category?.getJSONArray("items")?.objects()?.forEachIndexed { index, section ->
                    val id = section.getString("id")
                    val card = section.getBoolean("card")
                    val expanded = section.optBoolean("expanded", true)
                    val controls = if (expanded) section.getJSONArray("controls").objects().filter { control ->
                        bin == null || matchingFiles?.contains(control.optString("media_path")) != false
                    } else emptyList()
                    if (index > 0) item(key = "$id/gap", contentType = "gap") { Spacer(Modifier.height(8.dp)) }
                    if (card) item(key = "$id/header", contentType = "header") {
                        Card(Modifier.fillMaxWidth().animateItem(),
                            shape = if (controls.isEmpty()) MaterialTheme.shapes.medium else MaterialTheme.shapes.medium.copy(bottomStart = CornerSize(0.dp), bottomEnd = CornerSize(0.dp)),
                            colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer)) {
                            InspectorItemHeader(section, enabled, send)
                        }
                    }
                    itemsIndexed(controls, key = { _, control -> "$id/${control.getString("id")}" }, contentType = { _, control -> control.getString("widget") }) { row, control ->
                        if (card) Card(Modifier.fillMaxWidth().animateItem(),
                            shape = MaterialTheme.shapes.medium.copy(topStart = CornerSize(0.dp), topEnd = CornerSize(0.dp),
                                bottomStart = if (row == controls.lastIndex) MaterialTheme.shapes.medium.bottomStart else CornerSize(0.dp),
                                bottomEnd = if (row == controls.lastIndex) MaterialTheme.shapes.medium.bottomEnd else CornerSize(0.dp)),
                            colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer)) {
                            Box(Modifier.padding(start = 12.dp, end = 12.dp, top = 4.dp, bottom = if (row == controls.lastIndex) 12.dp else 4.dp)) {
                                InspectorControl(timeline, control, enabled, send, selectFile, numericRequest = numericRequest)
                            }
                        } else Box(Modifier.padding(vertical = 2.dp)) {
                            if (fileActions != null && control.has("media_path")) {
                                val path = control.getString("media_path")
                                val selected = path in selectedFiles
                                val singlePayload = control.getString("media_drag")
                                val payload = if (selected && singlePayload.isNotEmpty()) selectionDrag.ifEmpty { singlePayload } else singlePayload
                                MediaFileRow(timeline, control, fileActions, projectPath, path, selected, payload, enabled, selectFile) {
                                    scope.launch { refreshMediaBin("media_bin_select", "path" to path) }
                                }
                            } else InspectorControl(timeline, control, enabled, send, selectFile,
                                settings = preview != null, numericRequest = numericRequest)
                        }
                    }
                }
            }
        }
        Box(Modifier.fillMaxSize()) {
            if (preview == null) rows(Modifier.fillMaxSize())
            else {
                Box(Modifier.fillMaxWidth().padding(horizontal = 12.dp).heightIn(min = 120.dp),
                    contentAlignment = Alignment.Center) {
                    when {
                        preview.optBoolean("loading") -> CircularProgressIndicator(Modifier.size(24.dp))
                        preview.has("image") -> InspectorThumbnail(preview.getString("image"), tr("Preview"),
                            tr("No preview available"), Modifier.fillMaxWidth().height(180.dp))
                        else -> Text(preview.optString("text"), Modifier.padding(horizontal = 40.dp, vertical = 12.dp))
                    }
                    IconButton(onClick = { showInfo = true }, modifier = Modifier.align(Alignment.TopEnd).size(36.dp)) {
                        Icon(iconVector("info-outline-symbolic"), tr("Info"), Modifier.size(16.dp))
                    }
                }
                if (showInfo) SettingsDialog({ showInfo = false }, modifier = Modifier.widthIn(max = 540.dp).fillMaxWidth(.94f), heading = {
                    Text(tr("Info"), Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                }) {
                    rows(Modifier.fillMaxWidth().weight(1f, fill = false))
                }
            }
            if (bin != null) mediaActionPoint?.let { point ->
                val dismiss = { mediaActionPoint = null }
                val offset = with(LocalDensity.current) { DpOffset(point.x.toDp(), point.y.toDp()) }
                AdaptiveMenu(expanded = true, bottomSheet = false, dismiss = dismiss, offset = offset, atPoint = true) {
                    mediaActions(dismiss)
                }
            }
        }
    }
    document?.optJSONObject("font_picker")?.let { picker ->
        val close = { send(picker.getJSONObject("close")) }
        Dialog(onDismissRequest = close) {
            Surface(Modifier.fillMaxWidth().heightIn(max = 640.dp).fillMaxHeight(0.85f),
                shape = MaterialTheme.shapes.extraLarge, tonalElevation = 6.dp) {
                Column {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(picker.getString("title"), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                        TextButton(onClick = close) { Text(picker.getString("close_label")) }
                    }
                    FontPreferences(picker, enabled && !picker.getBoolean("busy"), send)
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun MediaFileRow(timeline: TimelineSession, control: JSONObject, actions: JSONArray, projectPath: String,
    path: String, selected: Boolean, dragPayload: String, enabled: Boolean, selectFile: (JSONObject) -> Unit, onSelect: () -> Unit,
) {
    val icon = control.getString("media_icon")
    val source = control.getString("media_source")
    val tooltip = rememberTooltipState()
    val drag = if (!enabled || dragPayload.isEmpty()) Modifier else Modifier.dragAndDropSource(transferData = {
        DragAndDropTransferData(clipData = ClipData("", arrayOf(projectFileDragMime), ClipData.Item(dragPayload)), localState = dragPayload)
    })
    var menuPoint by remember(timeline.identity, projectPath, path, enabled) { mutableStateOf<Offset?>(null) }
    val context = if (!enabled || path.isEmpty()) Modifier else Modifier.contextClick(PointerEventPass.Initial, projectPath to path) {
        menuPoint = it
    }
    val highlight = if (selected) Modifier.background(MaterialTheme.colorScheme.secondaryContainer, MaterialTheme.shapes.small) else Modifier
    val select = if (path.isEmpty()) Modifier else Modifier.selectable(selected = selected, enabled = enabled, onClick = onSelect)
    Box(Modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth().then(context).then(highlight).then(select).heightIn(min = 36.dp).padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (icon.isNotEmpty()) Box(Modifier.size(24.dp).then(drag), contentAlignment = Alignment.Center) {
                Icon(iconVector(icon), if (dragPayload.isEmpty()) null else tr("Drag file to timeline"), Modifier.size(16.dp))
            }
            TooltipBox(
                positionProvider = TooltipDefaults.rememberPlainTooltipPositionProvider(),
                tooltip = { PlainTooltip { Text(source) } },
                state = tooltip, enableUserInput = source.isNotEmpty(), modifier = Modifier.weight(1f),
            ) {
                Column(Modifier.fillMaxWidth().heightIn(min = 36.dp), verticalArrangement = Arrangement.Center) {
                    Text(control.getString("label"), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    val detail = control.optString("display")
                    if (detail.isNotEmpty()) Text(detail, style = MaterialTheme.typography.bodySmall)
                }
            }
            control.optJSONObject("media_access")?.let { access ->
                Icon(iconVector(access.getString("icon")), access.getString("label"), Modifier.size(16.dp))
            }
        }
        if (enabled) menuPoint?.let { point ->
            val offset = with(LocalDensity.current) { DpOffset(point.x.toDp(), point.y.toDp()) }
            key(projectPath, path) {
                MediaFileMenu(timeline, projectPath, path, actions, offset, { menuPoint = null }, selectFile)
            }
        }
    }
}

@Composable
private fun MediaFileMenu(timeline: TimelineSession, projectPath: String, path: String, actions: JSONArray,
    offset: DpOffset, dismiss: () -> Unit, selectFile: (JSONObject) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var selectedAction by remember { mutableStateOf<JSONObject?>(null) }
    var properties by remember { mutableStateOf<JSONObject?>(null) }
    var failure by remember { mutableStateOf("") }
    var saving by remember { mutableStateOf(false) }
    LaunchedEffect(timeline, projectPath, path) {
        try {
            properties = timeline.request("media_file_properties", "project_path" to projectPath, "path" to path)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            failure = error.message.orEmpty()
        }
    }

    val action = selectedAction
    val file = properties
    val actionId = action?.getString("id")
    if (actionId == "replace_source" && file != null && file.isNull("replacement_files")) {
        LaunchedEffect(file) {
            dismiss()
            selectFile(JSONObject().put("mime", "*/*").put("command", JSONObject()
                .put("op", "replace_media_file").put("rename_token", file.getString("rename_token"))))
        }
        return
    }

    fun applyChange(operation: String, argument: Pair<String, String>) {
        if (file == null || saving) return
        saving = true
        failure = ""
        scope.launch {
            try {
                timeline.request(operation, "rename_token" to file.getString("rename_token"), argument)
                dismiss()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                failure = error.message.orEmpty()
            } finally {
                saving = false
            }
        }
    }

    key(actionId) {
        AdaptiveMenu(expanded = true, bottomSheet = false, dismiss = dismiss, offset = offset, atPoint = true) {
            if (action == null) {
                for (item in actions.objects()) DropdownMenuItem(
                    text = { Text(item.getString("label")) }, onClick = { selectedAction = item })
            } else if (file == null) {
                Text(failure.ifBlank { tr("Loading…") }, Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
            } else when (actionId) {
                "rename" -> MediaFileRename(file, action.getString("label"), saving, failure, dismiss) { newPath ->
                    applyChange("rename_media_file", "new_path" to newPath)
                }
                "properties" -> MediaFileReadout(file, action.getString("label"), dismiss)
                "replace_source" -> {
                    val candidates = file.getJSONArray("replacement_files")
                    if (failure.isNotEmpty()) Text(failure, Modifier.padding(16.dp), color = MaterialTheme.colorScheme.error)
                    if (candidates.length() == 0) DropdownMenuItem(
                        text = { Text(tr("No compatible project files")) }, onClick = {}, enabled = false)
                    for (index in 0 until candidates.length()) {
                        val replacement = candidates.getString(index)
                        DropdownMenuItem(text = { Text(replacement) }, enabled = !saving,
                            onClick = { applyChange("replace_media_file", "source_key" to replacement) })
                    }
                }
                else -> error("Unknown media file action: $actionId")
            }
        }
    }
}

@Composable
private fun MediaFileRename(file: JSONObject, title: String, saving: Boolean, failure: String, dismiss: () -> Unit,
    rename: (String) -> Unit,
) {
    val original = file.getString("path")
    var draft by remember(file) { mutableStateOf(original) }
    var focused by remember { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    val submit: () -> Unit = {
        if (!saving && draft.isNotEmpty()) {
            if (draft == original) dismiss() else rename(draft)
        }
    }
    Column(Modifier.widthIn(min = 220.dp, max = 320.dp).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(title, style = MaterialTheme.typography.titleSmall)
        InspectorInput(Modifier.fillMaxWidth(), !saving, focused = focused) {
            TextInput(draft, { draft = it }, !saving, tr("Project Path"),
                modifier = Modifier.weight(1f).focusRequester(focus).onFocusChanged { focused = it.isFocused },
                initialSelection = TextRange(file.getInt("selection_start"), file.getInt("selection_end")),
                onEscape = dismiss, onSubmit = submit)
        }
        LaunchedEffect(Unit) { focus.requestFocus() }
        if (failure.isNotEmpty()) Text(failure, color = MaterialTheme.colorScheme.error)
        TextButton(onClick = submit, enabled = !saving && draft.isNotEmpty(), modifier = Modifier.align(Alignment.End)) {
            Text(tr("Save"))
        }
    }
}

@Composable
private fun MediaFileReadout(file: JSONObject, title: String, dismiss: () -> Unit) {
    val fields = listOf(tr("Project Path") to file.getString("path")) +
        file.getJSONArray("fields").objects().map { it.getString("label") to it.getString("value") }
    Column(Modifier.widthIn(min = 220.dp, max = 320.dp).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(title, style = MaterialTheme.typography.titleSmall)
        for ((label, value) in fields) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(label)
            SelectionContainer(Modifier.weight(1f)) { Text(value) }
        }
        TextButton(onClick = dismiss, modifier = Modifier.align(Alignment.End)) { Text(tr("Close")) }
    }
}

@Composable
internal fun InspectorDisclosure(expanded: Boolean, label: String, enabled: Boolean, toggle: () -> Unit) {
    val rotation by animateFloatAsState(if (expanded) 90f else 0f, label = "Inspector fold")
    IconButton(onClick = toggle, enabled = enabled) {
        Icon(iconVector("go-next-symbolic"), label, Modifier.size(16.dp).rotate(rotation))
    }
}

@Composable
private fun InspectorItemHeader(item: JSONObject, enabled: Boolean, send: (JSONObject) -> Unit) {
    val title = item.getString("title")
    val expansion = item.optJSONObject("expansion")
    if (title.isNotEmpty()) Row(Modifier.fillMaxWidth()
        .padding(start = if (expansion == null) 12.dp else 0.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically) {
        expansion?.let {
            InspectorDisclosure(item.getBoolean("expanded"), expansion.getString("label"), enabled) {
                send(expansion.getJSONObject("command"))
            }
        }
        Text(title, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall)
        item.optJSONObject("toggle")?.let { toggle -> Switch(checked = toggle.getBoolean("selected"), enabled = enabled,
            onCheckedChange = { send(toggle.getJSONObject("command")) }, modifier = Modifier.semantics { contentDescription = title }) }
        item.optJSONObject("button_toggle")?.let { toggle ->
            IconToggleButton(checked = toggle.getBoolean("selected"), enabled = enabled, onCheckedChange = { send(toggle.getJSONObject("command")) }) {
                Icon(iconVector(toggle.getString("icon")), toggle.getString("label"), Modifier.size(16.dp))
            }
        }
        item.optJSONObject("reset")?.let { reset ->
            IconButton(onClick = { send(reset.getJSONObject("command")) }, enabled = enabled) {
                Icon(iconVector(reset.getString("icon")), reset.getString("label"), Modifier.size(16.dp))
            }
        }
        val actions = item.getJSONArray("actions").objects()
        if (item.optBoolean("inline_actions")) {
            actions.forEach { action ->
                IconButton(
                    onClick = { send(action.getJSONObject("command")) },
                    enabled = enabled && action.getBoolean("enabled"),
                    modifier = Modifier.size(40.dp),
                ) {
                    Icon(iconVector(action.getString("icon")), action.getString("label"), Modifier.size(16.dp))
                }
            }
        } else if (actions.isNotEmpty()) AdaptiveMenuButton(enabled,
            icon = { Icon(iconVector("view-more-symbolic"), item.getString("actions_label"), Modifier.size(16.dp)) }) { dismiss ->
            actions.forEach { action ->
                DropdownMenuItem(text = { Text(action.getString("label")) }, enabled = enabled && action.getBoolean("enabled"),
                    leadingIcon = { Icon(iconVector(action.getString("icon")), null, Modifier.size(16.dp)) },
                    onClick = { dismiss(); send(action.getJSONObject("command")) })
            }
        }
    }
}

@Composable
internal fun InspectorControl(timeline: TimelineSession, control: JSONObject, enabled: Boolean, send: (JSONObject) -> Unit, selectFile: (JSONObject) -> Unit, settings: Boolean = false, submitEditor: (suspend (JSONObject) -> Unit)? = null, discover: (suspend (JSONObject) -> JSONObject)? = null, numericRequest: (suspend (JSONObject) -> JSONObject)? = null, searchRow: Int = -1) {
    val title = control.getString("label")
    val label = if (control.optBoolean("wide")) "" else title
    val summary = control.getString("subtitle")
    val active = enabled && control.getBoolean("enabled")
    val editable = active && control.getBoolean("editable")
    val settingsColor = settings && control.has("picker") && control.has("editor")
    val widget = if (settingsColor) "color" else control.getString("widget")
    var editor by remember { mutableStateOf<JSONObject?>(null) }
    var confirmation by remember { mutableStateOf<JSONObject?>(null) }
    val activateAction: (JSONObject) -> Unit = { action ->
        val form = action.optJSONObject("editor")
        if (form != null) editor = form else send(action.getJSONObject("command"))
    }
    val toggles = control.optJSONArray("toggles")?.objects().orEmpty()
    val wide = control.optBoolean("wide")
    val renderToggles: @Composable () -> Unit = {
        toggles.forEach { toggle ->
            IconToggleButton(checked = toggle.getBoolean("selected"), enabled = toggle.optBoolean("editable", editable),
                onCheckedChange = { send(toggle.getJSONObject("command")) }, modifier = Modifier.size(40.dp)) {
                Icon(iconVector(toggle.getString("icon")), toggle.getString("label"), Modifier.size(16.dp))
            }
        }
    }
    val toggleButtons = renderToggles.takeUnless { toggles.isEmpty() }
    val trailing = toggleButtons.takeUnless { wide }
    Column(Modifier.fillMaxWidth()) {
        if (wide) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(title, Modifier.weight(1f), style = MaterialTheme.typography.labelMedium)
            toggleButtons?.invoke()
        }
        when (widget) {
            "tags" -> {
                InlineTextInput(label, control.getJSONObject("editor"), editable, send)
                val tags = control.getJSONArray("tags").objects()
                if (tags.isNotEmpty()) FlowRow(Modifier.padding(top = 6.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    tags.forEach { tag -> key(tag.getString("value")) {
                        InputChip(selected = false, onClick = { send(tag.getJSONObject("command")) }, enabled = editable,
                            shape = MaterialTheme.shapes.small, border = null,
                            colors = InputChipDefaults.inputChipColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
                            label = { Text(tag.getString("value")) }, trailingIcon = {
                                Icon(iconVector(control.getString("remove_icon")), tag.getString("remove_label"), Modifier.size(16.dp))
                            })
                    } }
                }
            }
            "group" -> {
                val children: @Composable ColumnScope.() -> Unit = {
                    control.getJSONArray("controls").objects().forEachIndexed { index, child ->
                        key(child.getString("id")) {
                            SearchTarget(index == searchRow) {
                                InspectorControl(timeline, child, active, send, selectFile, settings, submitEditor, discover, numericRequest)
                            }
                        }
                    }
                }
                if (settings) {
                    val headerAction = control.optJSONObject("header_action")
                    SettingsGroup(label, headerAction = headerAction?.let { action ->
                        { SettingsActionButton(action, active, activateAction) }
                    }, content = children)
                }
                else {
                    if (label.isNotEmpty()) Text(label, color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.labelLarge)
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp), content = children)
                }
            }
            "file" -> {
                val value = control.getString("display").ifEmpty { control.getString("choose_label") }
                InspectorEditorButton(label, value, editable) { selectFile(control) }
                control.optJSONObject("clear")?.let { clear ->
                    TextButton(onClick = { send(clear.getJSONObject("command")) }, enabled = editable) { Text(clear.getString("label")) }
                }
            }
            "actions" -> Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                control.getJSONArray("actions").objects().forEach { action ->
                    TextButton(enabled = editable, onClick = {
                        if (action.has("confirmation")) confirmation = action else send(action.getJSONObject("command"))
                    }) { Text(action.getString("label")) }
                }
            }
            "settings_list" -> SettingsList(control, active, send) { editor = it }
            "action_row" -> SettingsRow(label, summary, active, trailing = {
                control.getJSONArray("actions").objects().forEach { action ->
                    SettingsActionButton(action, active, activateAction)
                }
            })
            "action_list" -> {
                val rows = control.getJSONArray("rows").objects()
                val add = control.getJSONObject("add")
                InspectorField(label) { field ->
                    Column(field) {
                        if (rows.isEmpty()) InspectorNavigationInput(
                            control.getString("empty"), false, editable, Modifier.fillMaxWidth()
                        ) { send(add.getJSONObject("command")) }
                        rows.forEach { row ->
                            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                InspectorNavigationInput(row.getString("label"), row.getBoolean("google"),
                                    editable, Modifier.weight(1f)) { send(row.getJSONObject("command")) }
                                AdaptiveMenuButton(editable, Modifier.size(40.dp), icon = {
                                    Icon(iconVector("view-more-symbolic"), control.getString("actions_label"), Modifier.size(16.dp))
                                }) { dismiss ->
                                    row.getJSONArray("actions").objects().filter { it.getBoolean("enabled") }.forEach { action ->
                                        DropdownMenuItem(text = { Text(action.getString("label")) },
                                            leadingIcon = { Icon(iconVector(action.getString("icon")), null, Modifier.size(16.dp)) },
                                            onClick = { dismiss(); send(action.getJSONObject("command")) })
                                    }
                                }
                            }
                        }
                    }
                }
                if (rows.isNotEmpty()) TextButton(enabled = editable, onClick = { send(add.getJSONObject("command")) }) {
                    Text(add.getString("label"))
                }
            }
            "image" -> InspectorImage(control)
            "toggle" -> {
                val checked = control.getBoolean("selected")
                val busy = control.optBoolean("busy")
                Box(if (settings) settingsRowSurface(summary.isNotEmpty()) else Modifier,
                    contentAlignment = Alignment.Center) {
                    InspectorField(label, supportingText = summary, minimumFieldWidth = if (busy) 84.dp else 56.dp, trailing = trailing) { field ->
                        Row(field, horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                            verticalAlignment = Alignment.CenterVertically) {
                            if (busy) CircularProgressIndicator(Modifier.size(20.dp))
                            Switch(checked = checked, enabled = editable,
                                onCheckedChange = { send(control.getJSONObject("command")) },
                                modifier = Modifier.semantics { contentDescription = title },
                                thumbContent = if (checked) { { Icon(iconVector("object-select-symbolic"), null, Modifier.size(SwitchDefaults.IconSize)) } } else null)
                        }
                    }
                }
            }
            "choice" -> {
                val choices = control.getJSONArray("choices").objects()
                val selected = control.getString("display")
                val labels = choices.map { it.getString("label") }
                Box(if (settings) settingsRowSurface(summary.isNotEmpty()) else Modifier,
                    contentAlignment = Alignment.Center) {
                    ChoiceInput(label, selected, labels, editable,
                        button = control.getString("choice_style") == "button",
                        buttonIcon = control.optString("choice_icon").takeIf { it.isNotEmpty() },
                        summary = summary,
                        selectedIndex = control.optInt("selected_index", labels.indexOf(selected)),
                        trailing = trailing) {
                        send(choices[it].getJSONObject("command"))
                    }
                }
            }
            "progress" -> Column(Modifier.fillMaxWidth()) {
                TextButton(onClick = { send(control.getJSONObject("command")) }, enabled = active) { Text(control.optString("cancel_label").ifEmpty { label }) }
                control.getString("tooltip").takeIf { it.isNotEmpty() }?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                if (!control.isNull("progress")) {
                    val progress = control.getDouble("progress").toFloat()
                    if (progress < 0f) LinearProgressIndicator(Modifier.fillMaxWidth())
                    else LinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth())
                }
            }
            "button" -> if (settings) SettingsRow(label, summary, active,
                modifier = Modifier.clickable(enabled = active) { send(control.getJSONObject("command")) })
            else TextButton(onClick = { send(control.getJSONObject("command")) }, enabled = active) { Text(label) }
            "live_rows" -> LiveRows(timeline, control.getJSONObject("resource"), active)
            "property", "file_location" -> Row(Modifier.fillMaxWidth().padding(vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically) {
                val display = control.getString("display")
                Column(Modifier.weight(1f)) {
                    if (label.isNotEmpty()) Text(label, style = MaterialTheme.typography.labelMedium)
                    if (display.isNotEmpty()) SelectionContainer {
                        Text(display, color = MaterialTheme.colorScheme.onSurfaceVariant,
                            style = MaterialTheme.typography.bodyMedium)
                    }
                }
                control.optJSONObject("reveal")?.let { reveal ->
                    IconButton(enabled = active, onClick = { send(reveal.getJSONObject("command")) }) {
                        Icon(iconVector(reveal.getString("icon")), reveal.getString("label"), Modifier.size(16.dp))
                    }
                }
            }
            "text", "loading" -> {
                val display = control.getString("display")
                if (settings) SettingsRow(label, display, active)
                else if (display.isEmpty()) {
                    if (label.isNotEmpty()) Text(label, style = MaterialTheme.typography.labelMedium)
                } else InspectorField(label) { modifier ->
                    Text(display, modifier, color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodyMedium)
                }
                if (widget == "loading") LinearProgressIndicator(Modifier.fillMaxWidth())
            }
            "color" -> ColorInput(control, editable, send, trailing, settings = settingsColor)
            "number" -> NumberInput(timeline, control, active, trailing, send, numericRequest)
            "font" -> {
                val open = { send(control.getJSONObject("command")) }
                if (settings) SettingsRow(label, control.getString("display"), editable,
                    modifier = Modifier.clickable(enabled = editable, onClick = open),
                    trailing = { Icon(iconVector("go-next-symbolic"), null, Modifier.size(20.dp)) })
                else InspectorEditorButton(label, control.getString("display"), editable, open)
            }
            "inline_text" -> InlineTextInput(label, control.getJSONObject("editor"), editable, send)
            "editor" -> {
                val description = control.getJSONObject("editor")
                if (settings) {
                    val icon = control.optString("icon").takeIf { it.isNotEmpty() }
                    SettingsRow(label,
                        listOf(control.getString("display"), summary).filter { it.isNotEmpty() }.joinToString("\n"), editable,
                        modifier = Modifier.clickable(enabled = editable, role = Role.Button) { editor = description },
                        leading = icon?.let { { Icon(iconVector(it), null, Modifier.size(20.dp)) } })
                } else InspectorEditorButton(label, control.getString("display"), editable) { editor = description }
            }
            else -> error("Unknown native widget: $widget")
        }
        if (summary.isNotEmpty() && !settings && widget != "toggle" && widget != "choice")
            Text(summary, style = MaterialTheme.typography.bodySmall)
        if (toggles.isNotEmpty()) {
            val duration = control.getInt("reveal_duration_ms")
            InlineSection(control.optJSONObject("graph"), duration) { graph -> FrameGraphEditor(timeline, graph) }
            control.optString("graph_error").takeUnless { it.isEmpty() || it == "null" }?.let {
                Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
            }
            InlineSection(control.optJSONObject("expression_editor"), duration) { expression ->
                InspectorExpression(timeline, expression, editable)
            }
        }
    }
    editor?.let { description -> InspectorEdit(description, { editor = null }, submitEditor ?: { send(it) }, discover) }
    confirmation?.let { action ->
        val dialog = action.getJSONObject("confirmation")
        AlertDialog(onDismissRequest = { confirmation = null },
            title = { Text(dialog.getString("title")) }, text = { Text(dialog.getString("message")) },
            confirmButton = { TextButton(onClick = { send(action.getJSONObject("command")); confirmation = null }) { Text(dialog.getString("confirm_label")) } },
            dismissButton = { TextButton(onClick = { confirmation = null }) { Text(dialog.getString("cancel_label")) } })
    }
}

@Composable
private fun SettingsActionButton(action: JSONObject, enabled: Boolean, activate: (JSONObject) -> Unit) {
    FilledTonalButton(onClick = { activate(action) }, enabled = enabled && action.optBoolean("enabled", true)) {
        val icon = action.optString("icon")
        val label = action.getString("label")
        if (icon.isEmpty()) Text(label)
        else Icon(iconVector(icon), label, Modifier.size(16.dp))
    }
}

@Composable
private fun InspectorEditorButton(label: String, value: String, enabled: Boolean, open: () -> Unit) {
    InspectorField(label) { modifier -> InspectorNavigationInput(value, false, enabled, modifier, open) }
}

@Composable
private fun InspectorNavigationInput(value: String, google: Boolean, enabled: Boolean, modifier: Modifier, open: () -> Unit) {
    InspectorInput(modifier, enabled, onClick = open) {
        Text(value, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.bodyMedium)
        if (google) GoogleFontIcon()
        Icon(iconVector("go-next-symbolic"), null, Modifier.size(16.dp))
    }
}

@Composable
private fun InlineTextInput(label: String, editor: JSONObject, enabled: Boolean, send: (JSONObject) -> Unit) {
    val command = editor.getJSONObject("command")
    val field = editor.getJSONArray("fields").getJSONObject(0)
    val value = field.getString("value")
    val multiline = field.getBoolean("multiline")
    val submitOnly = editor.optBoolean("submit_only")
    val focus = LocalFocusManager.current
    key(if (submitOnly) null else command.toString()) {
        var draft by rememberSaveable { mutableStateOf(value) }
        var initial by remember { mutableStateOf(value) }
        var editing by remember { mutableStateOf(false) }
        fun commit() {
            if (enabled && (if (submitOnly) draft.isNotBlank() else draft != initial)) {
                send(JSONObject(command.toString()).put("value", draft))
                if (submitOnly) draft = "" else initial = draft
            }
        }
        if (!submitOnly) {
            val finish by rememberUpdatedState { if (editing) commit() }
            DisposableEffect(Unit) { onDispose { finish() } }
        }
        InspectorField(label) { modifier ->
            InspectorInput(modifier, enabled, focused = editing) {
                TextInput(
                    value = if (editing || submitOnly) draft else value, onValueChange = { draft = it },
                    enabled = enabled, description = editor.getString("title"), multiline = multiline,
                    placeholder = field.optString("placeholder"),
                    modifier = Modifier.weight(1f).onFocusChanged {
                        if (!submitOnly) {
                            if (it.isFocused && !editing) {
                                initial = value
                                draft = value
                            } else if (!it.isFocused && editing) {
                                commit()
                            }
                        }
                        editing = it.isFocused
                    },
                    onSubmit = { commit(); if (!submitOnly) focus.clearFocus() },
                    onEscape = { draft = initial; focus.clearFocus() },
                )
                if (multiline && editing && draft != initial) IconButton(onClick = { commit(); focus.clearFocus() },
                    enabled = enabled, modifier = Modifier.size(40.dp)) {
                    Icon(iconVector("object-select-symbolic"), editor.getString("confirm_label"), Modifier.size(16.dp))
                }
            }
        }
    }
}

/** Preserve the outgoing child during collapse; descriptor updates do not restart the animation. */
@Composable
private fun InlineSection(description: JSONObject?, duration: Int, content: @Composable (JSONObject) -> Unit) {
    AnimatedContent(targetState = description, modifier = Modifier.fillMaxWidth(), contentKey = { it != null }, label = "Inspector section",
        transitionSpec = { (fadeIn(tween(duration)) togetherWith fadeOut(tween(duration)))
            .using(SizeTransform(sizeAnimationSpec = { _, _ -> tween(duration) })) }) { current ->
        if (current == null) Spacer(Modifier.fillMaxWidth())
        else Column(Modifier.fillMaxWidth().padding(top = 6.dp)) { content(current) }
    }
}

@Composable
private fun InspectorExpression(timeline: TimelineSession, editor: JSONObject, enabled: Boolean) {
    val owner = editor.getJSONObject("command").toString()
    val field = editor.getJSONArray("fields").getJSONObject(0)
    val source = field.getString("value")
    var failure by remember(owner) { mutableStateOf<String?>(null) }
    val finish = remember(owner) { editor.getJSONObject("finish") }
    val scope = rememberCoroutineScope()
    val submit: (JSONObject) -> Unit = { command -> scope.launch(start = CoroutineStart.UNDISPATCHED) {
        try { timeline.request(command); failure = null }
        catch (cancelled: kotlinx.coroutines.CancellationException) { throw cancelled }
        catch (error: Exception) { failure = error.message }
    } }
    LaunchedEffect(timeline.identity, owner) {
        try { awaitCancellation() }
        finally { withContext(NonCancellable) {
            // Every source packet is already queued; release its Rust owner afterwards.
            try { timeline.request(finish) }
            catch (_: Exception) { /* The owning project may already be closed. */ }
        } }
    }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        val names = editor.getJSONArray("names").let { words ->
            (0 until words.length()).joinToString(" ") { words.getString(it) }
        }
        key(owner) {
            ExpressionCodeEditor(
                source = source,
                names = names,
                title = editor.getString("title"),
                enabled = enabled,
                dark = MaterialTheme.colorScheme.surface.luminance() < 0.5f,
                modifier = Modifier.fillMaxWidth().height(editor.getInt("height").dp),
                edited = { submit(JSONObject(owner).put("values", JSONArray(listOf(it)))) },
                committed = { submit(finish) },
            )
        }
        editor.getJSONObject("output").let { output ->
            val error = failure ?: output.optString("error").takeUnless { it.isEmpty() || it == "null" }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(output.getString("label"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                androidx.compose.foundation.text.selection.SelectionContainer(Modifier.weight(1f)) {
                    Text(output.getString("value"), Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
                        textAlign = androidx.compose.ui.text.style.TextAlign.End,
                        color = if (error == null) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall)
                }
            }
            error?.let { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall) }
        }
    }
}

/** Display the bounded thumbnail prepared by the shared Rust metadata worker. */
@Composable
private fun InspectorImage(control: JSONObject) {
    val label = control.getString("label")
    Text(label, style = MaterialTheme.typography.labelMedium)
    InspectorThumbnail(control.getString("thumbnail"), label, control.getString("error"),
        Modifier.fillMaxWidth().height(control.getInt("height").dp))
}

@Composable
private fun InspectorThumbnail(key: String, label: String, errorLabel: String, modifier: Modifier) {
    var image by remember(key) { mutableStateOf<ImageBitmap?>(null) }
    var failure by remember(key) { mutableStateOf<String?>(null) }
    LaunchedEffect(key) {
        try {
            image = withContext(Dispatchers.IO) {
                checkNotNull(android.graphics.BitmapFactory.decodeFile(key)) { errorLabel }.asImageBitmap()
            }
        } catch (cancelled: kotlinx.coroutines.CancellationException) { throw cancelled }
        catch (error: Exception) { failure = error.message ?: errorLabel }
    }
    image?.let { Image(it, contentDescription = label, modifier = modifier) }
    if (image == null && failure == null) LinearProgressIndicator(Modifier.fillMaxWidth())
    failure?.let { Text(it, color = MaterialTheme.colorScheme.error) }
}

@Composable
private fun InspectorEdit(editor: JSONObject, dismiss: () -> Unit, submit: suspend (JSONObject) -> Unit, discover: (suspend (JSONObject) -> JSONObject)?) {
    val fields = editor.getJSONArray("fields").objects()
    val values = remember(editor) { fields.map { mutableStateOf(it.getString("value")) } }
    val scope = rememberCoroutineScope()
    val signInError = tr("Could not sign in")
    var busy by remember(editor) { mutableStateOf(false) }
    var failure by remember(editor) { mutableStateOf<String?>(null) }
    var nearby by remember(editor) { mutableStateOf<JSONObject?>(null) }
    val discoveryError = tr("Could not discover project servers")
    val discoveryProgress = tr("Looking for nearby project servers…")
    LaunchedEffect(editor) {
        val command = editor.optJSONObject("discovery") ?: return@LaunchedEffect
        val browse = discover ?: return@LaunchedEffect
        nearby = JSONObject().put("message", discoveryProgress)
        try {
            nearby = browse(command)
        } catch (cancelled: kotlinx.coroutines.CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            nearby = JSONObject().put("message", discoveryError)
        }
    }
    AlertDialog(modifier = Modifier.imePadding(), onDismissRequest = { if (!busy) dismiss() }, title = { Text(editor.getString("title")) }, text = {
        Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            nearby?.let { discovery ->
                discovery.optString("message").takeIf { it.isNotEmpty() }?.let { Text(it) }
                val servers = discovery.optJSONArray("servers")?.objects().orEmpty()
                if (servers.isNotEmpty() && !busy) {
                    val labels = servers.map { it.getString("label") }
                    val index = servers.indexOfFirst { it.getString("url") == values[0].value }
                    ChoiceInput(discovery.getString("label"), labels.getOrNull(index).orEmpty(), labels) {
                        values[0].value = servers[it].getString("url")
                    }
                }
            }
            fields.forEachIndexed { index, field ->
                val choices = field.optJSONArray("choices")
                if (choices != null) {
                    val options = choices.objects()
                    ChoiceInput(if (field.isNull("label")) "" else field.getString("label"), options.firstOrNull { it.getString("value") == values[index].value }?.getString("label").orEmpty(), options.map { it.getString("label") }) {
                        values[index].value = options[it].getString("value")
                    }
                } else {
                    val keyboard = when (field.getString("keyboard")) {
                        "decimal" -> KeyboardType.Decimal
                        "password" -> KeyboardType.Password
                        else -> KeyboardType.Text
                    }
                    OutlinedTextField(value = values[index].value, onValueChange = { values[index].value = it }, enabled = !busy,
                        modifier = Modifier.fillMaxWidth(),
                        label = if (!field.isNull("label") && field.getString("label").isNotEmpty()) { { Text(field.getString("label")) } } else null,
                        singleLine = !field.getBoolean("multiline"),
                        visualTransformation = if (keyboard == KeyboardType.Password) PasswordVisualTransformation() else VisualTransformation.None,
                        keyboardOptions = KeyboardOptions(keyboardType = keyboard))
                }
            }
            if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            failure?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        }
    }, confirmButton = { TextButton(enabled = !busy, onClick = {
        val payload = JSONObject(editor.getJSONObject("command").toString()).put("values", JSONArray(values.map { it.value }))
        busy = true
        failure = null
        scope.launch {
            try {
                submit(payload)
                dismiss()
            } catch (cancelled: kotlinx.coroutines.CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                failure = error.localizedMessage ?: signInError
            } finally {
                busy = false
            }
        }
    }) { Text(editor.getString("confirm_label")) } }, dismissButton = { TextButton(enabled = !busy, onClick = dismiss) { Text(editor.getString("cancel_label")) } })
}
