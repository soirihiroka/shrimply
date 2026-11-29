package dev.shrimply.app

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.constrainHeight
import androidx.compose.ui.unit.constrainWidth
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import org.json.JSONArray

@Composable
internal fun SettingsRow(title: String, summary: String = "", enabled: Boolean = true,
    modifier: Modifier = Modifier, leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null) {
    val opacity = if (enabled) 1f else 0.38f
    Row(Modifier.fillMaxWidth().clip(MaterialTheme.shapes.extraSmall)
        .background(MaterialTheme.colorScheme.surfaceContainerHighest).then(modifier)
        .heightIn(min = if (summary.isEmpty()) 56.dp else 72.dp)
        .padding(horizontal = 16.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        if (leading != null) Box(Modifier.size(40.dp).alpha(opacity), contentAlignment = Alignment.Center) {
            leading()
        }
        Column(Modifier.weight(1f).alpha(opacity)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            if (summary.isNotEmpty()) Text(summary, style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        if (trailing != null) trailing()
    }
}

private val LocalMenuBottomSheet = staticCompositionLocalOf { false }

internal val LocalMenuInputSource = staticCompositionLocalOf<MutableState<String>> { error("Native menus need an input source") }

private fun Modifier.trackMenuInput(inputSource: MutableState<String>): Modifier = pointerInput(inputSource) {
    awaitPointerEventScope {
        while (true) {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            event.changes.firstOrNull()?.let { change ->
                inputSource.value = when (change.type) {
                    PointerType.Touch -> "touch"
                    PointerType.Stylus, PointerType.Eraser -> "pen"
                    else -> "pointer"
                }
            }
        }
    }
}.onPreviewKeyEvent { inputSource.value = "keyboard"; false }

/** Native dialogs have separate input roots, so anchors use this observer too. */
@Composable
internal fun MenuInputScope(inputSource: MutableState<String>, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalMenuInputSource provides inputSource) {
        Box(Modifier.fillMaxSize().trackMenuInput(inputSource)) { content() }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AdaptiveMenu(expanded: Boolean, bottomSheet: Boolean, dismiss: () -> Unit,
    offset: DpOffset = DpOffset.Zero, atPoint: Boolean = false, content: @Composable () -> Unit) {
    if (!expanded) return
    if (bottomSheet) ModalBottomSheet(onDismissRequest = dismiss) {
        CompositionLocalProvider(LocalMenuBottomSheet provides true) {
            Column(Modifier.fillMaxWidth().heightIn(max = 560.dp).verticalScroll(rememberScrollState()).navigationBarsPadding()) { content() }
        }
    } else if (atPoint) Box(Modifier.offset(offset.x, offset.y)) {
        DropdownMenu(expanded = true, onDismissRequest = dismiss) { content() }
    } else DropdownMenu(expanded = true, onDismissRequest = dismiss, offset = offset) { content() }
}

@Composable
internal fun AdaptiveMenuAnchor(anchor: @Composable (open: () -> Unit) -> Unit,
    content: @Composable (dismiss: () -> Unit) -> Unit) {
    val inputSource = LocalMenuInputSource.current
    var bottomSheet by remember { mutableStateOf<Boolean?>(null) }
    val dismiss = { bottomSheet = null }
    Box(Modifier.trackMenuInput(inputSource)) {
        anchor { bottomSheet = NativeLayout.menuUsesBottomSheet(inputSource.value) }
        AdaptiveMenu(expanded = bottomSheet != null, bottomSheet = bottomSheet == true, dismiss = dismiss) { content(dismiss) }
    }
}

@Composable
internal fun AdaptiveMenuButton(enabled: Boolean, modifier: Modifier = Modifier, icon: @Composable () -> Unit,
    content: @Composable (dismiss: () -> Unit) -> Unit) {
    AdaptiveMenuAnchor(anchor = { open -> IconButton(onClick = open, enabled = enabled, modifier = modifier) { icon() } }, content = content)
}

@Composable
internal fun InspectorInput(
    modifier: Modifier = Modifier, enabled: Boolean = true, onClick: (() -> Unit)? = null,
    focused: Boolean = false, content: @Composable RowScope.() -> Unit,
) {
    Surface(modifier, shape = MaterialTheme.shapes.small, color = MaterialTheme.colorScheme.surfaceContainerHigh,
        border = if (enabled && focused) BorderStroke(1.dp, MaterialTheme.colorScheme.primary) else null) {
        val hitTarget = if (onClick == null) Modifier else Modifier.clickable(enabled = enabled, role = Role.Button, onClick = onClick)
        Row(hitTarget.heightIn(min = 36.dp).padding(horizontal = 8.dp).alpha(if (enabled) 1f else 0.38f),
            horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically,
            content = content)
    }
}

@Composable
internal fun InspectorField(label: String, field: @Composable (Modifier) -> Unit) {
    if (label.isEmpty()) {
        field(Modifier.fillMaxWidth())
        return
    }
    val sample = remember { "0".repeat(NativeLayout.controlRowLabelColumns()) }
    val gap = remember { NativeLayout.controlRowGap().dp }
    val style = MaterialTheme.typography.bodyMedium
    val color = MaterialTheme.colorScheme.onSurfaceVariant
    val measurer = rememberTextMeasurer()
    val minimumLabelWidth = measurer.measure(sample, style, maxLines = 1).size.width
    val preferredLabelWidth = measurer.measure(label, style, maxLines = 1).size.width
        .coerceAtLeast(minimumLabelWidth)
    Layout(
        content = {
            Text(label, color = color, style = style)
            Box { field(Modifier.fillMaxWidth()) }
        },
        modifier = Modifier.fillMaxWidth(),
    ) { (label, editor), constraints ->
        val spacing = gap.roundToPx()
        val horizontalWidth = preferredLabelWidth + spacing + minimumLabelWidth
        val width = if (constraints.hasBoundedWidth) constraints.maxWidth else constraints.constrainWidth(horizontalWidth)
        val horizontal = width >= horizontalWidth
        val labelMax = if (horizontal) preferredLabelWidth else width
        val text = label.measure(Constraints(maxWidth = labelMax, maxHeight = constraints.maxHeight))
        val editorX = if (horizontal) preferredLabelWidth + spacing else 0
        val editorY = if (horizontal) 0 else text.height + spacing
        val editorWidth = width - editorX
        val editorHeight = if (constraints.hasBoundedHeight) (constraints.maxHeight - editorY).coerceAtLeast(0) else Constraints.Infinity
        val input = editor.measure(Constraints(minWidth = editorWidth, maxWidth = editorWidth, maxHeight = editorHeight))
        val height = constraints.constrainHeight(maxOf(text.height, input.height + editorY))
        layout(width, height) {
            text.placeRelative(0, if (horizontal) (height - text.height) / 2 else 0)
            input.placeRelative(editorX, if (horizontal) (height - input.height) / 2 else editorY)
        }
    }
}

@Composable
internal fun ChoiceInput(label: String, selected: String, labels: List<String>, enabled: Boolean = true,
    button: Boolean = false, buttonIcon: String? = null, select: (Int) -> Unit) {
    val active = enabled && labels.isNotEmpty()
    val anchor: @Composable (open: () -> Unit) -> Unit = { open ->
        if (button) Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            TextButton(onClick = open, enabled = active) {
                buttonIcon?.let { Icon(iconVector(it), null, Modifier.padding(end = 6.dp).size(16.dp)) }
                Text(label)
            }
        } else InspectorField(label) { modifier ->
            InspectorInput(modifier, active, onClick = open) {
                Text(selected, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodyMedium)
                Icon(iconVector("go-down-symbolic"), null, Modifier.size(16.dp))
            }
        }
    }
    AdaptiveMenuAnchor(anchor) { dismiss ->
        ChoiceMenuItems(labels, selected = labels.indexOf(selected)) { index -> dismiss(); select(index) }
    }
}

@Composable
internal fun SettingsChoice(control: JSONObject, enabled: Boolean, send: (JSONObject) -> Unit) {
    var open by rememberSaveable { mutableStateOf(false) }
    val title = control.getString("label")
    val choices = control.getJSONArray("choices").objects()
    val labels = choices.map { it.getString("label") }
    val selected = control.getString("display")
    val summary = listOf(selected, control.getString("subtitle")).filter { it.isNotEmpty() }.joinToString("\n")
    val active = enabled && choices.isNotEmpty()
    SettingsRow(title, summary, active, Modifier.clickable(enabled = active, role = Role.Button) { open = true },
        trailing = { Icon(iconVector("go-down-symbolic"), null, Modifier.size(20.dp).alpha(if (active) 1f else 0.38f)) })
    if (open && active) AlertDialog(onDismissRequest = { open = false }, title = { Text(title) },
        text = {
            val index = labels.indexOf(selected)
            Column(Modifier.verticalScroll(rememberScrollState()).selectableGroup()) {
                control.optString("choice_description").takeIf { it.isNotEmpty() }?.let {
                    Text(it, Modifier.padding(bottom = 12.dp))
                }
                ChoiceMenuItems(labels, index, radioRows = true) { choice ->
                    open = false
                    send(choices[choice].getJSONObject("command"))
                }
            }
        }, confirmButton = { TextButton(onClick = { open = false }) { Text(tr("Cancel")) } })
}

@Composable
internal fun ProjectMenuItems(menu: JSONObject, dismiss: () -> Unit, activate: (String) -> Unit) {
    var path by remember { mutableStateOf(emptyList<String>()) }
    val active = path.fold(menu) { parent, id ->
        parent.getJSONArray("entries").objects().firstOrNull { it.optString("id") == id } ?: parent
    }
    if (path.isNotEmpty()) {
        DropdownMenuItem(text = { Text(active.getString("label")) },
            leadingIcon = { Icon(iconVector("go-previous-symbolic"), tr("Back"), Modifier.size(16.dp)) },
            onClick = { path = path.dropLast(1) })
        HorizontalDivider()
    }
    active.getJSONArray("entries").objects().forEach { entry ->
        when (entry.getString("kind")) {
            "separator" -> HorizontalDivider()
            "submenu" -> DropdownMenuItem(text = { Text(entry.getString("label")) },
                trailingIcon = { Icon(iconVector("go-next-symbolic"), null, Modifier.size(16.dp)) },
                onClick = { path = path + entry.getString("id") })
            "action" -> DropdownMenuItem(text = { Text(entry.getString("label")) },
                enabled = entry.getBoolean("enabled"), onClick = { dismiss(); activate(entry.getString("action")) })
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TimelineContextMenu(menu: JSONObject, enabled: Boolean, origin: DpOffset, command: (String, Array<out Pair<String, Any>>) -> Unit) {
    val context = LocalContext.current
    val dismiss = { command("context_dismiss", emptyArray()) }
    val clipboardRequest = menu.optJSONObject("clipboard")
    LaunchedEffect(menu.getLong("serial"), clipboardRequest?.toString()) {
        val request = clipboardRequest ?: return@LaunchedEffect
        val clipboard = context.getSystemService(ClipboardManager::class.java)
        val marker = request.getString("marker")
        val arguments = if (request.getBoolean("write")) {
            clipboard.setPrimaryClip(ClipData.newPlainText("", marker))
            emptyArray()
        } else arrayOf<Pair<String, Any>>("clipboard_marker" to
            (clipboard.primaryClip?.let { it.itemCount > 0 && it.getItemAt(0).text?.toString() == marker } == true))
        command(request.getJSONObject("command").getString("op"), arguments)
    }
    if (clipboardRequest != null) return
    val bottomSheet = remember(menu.getLong("serial")) { menu.getBoolean("bottom_sheet") }
    val sections = menu.getJSONArray("sections")
    val activate: (JSONObject) -> Unit = { entry -> command("context_action", arrayOf("action" to entry.getString("action"))) }
    val content: @Composable () -> Unit = {
        if (menu.optBoolean("radio")) {
            val entries = sections.getJSONArray(0).objects()
            ChoiceMenuItems(entries.map { tr(it.getString("label")) },
                selected = entries.indexOfFirst { it.optBoolean("checked") },
                radioRows = true, enabled = enabled) { activate(entries[it]) }
        } else for (sectionIndex in 0 until sections.length()) {
            if (sectionIndex > 0) HorizontalDivider()
            val section = sections.getJSONArray(sectionIndex)
            for (index in 0 until section.length()) {
                val entry = section.getJSONObject(index)
                if (entry.has("action")) DropdownMenuItem(text = { Text(tr(entry.getString("label"))) },
                    trailingIcon = if (entry.isNull("checked")) null else { { Checkbox(checked = entry.getBoolean("checked"), onCheckedChange = null) } },
                    enabled = enabled && entry.getBoolean("enabled"), onClick = { activate(entry) }) else {
                    var value by remember(menu.getLong("serial"), sectionIndex, index, entry.getDouble("value")) { mutableFloatStateOf(entry.getDouble("value").toFloat()) }
                    Column(Modifier.widthIn(min = 240.dp).padding(horizontal = 16.dp)) {
                        Text(tr(entry.getString("label")))
                        Slider(value, { value = it }, enabled = enabled,
                            valueRange = entry.getDouble("minimum").toFloat()..entry.getDouble("maximum").toFloat(),
                            onValueChangeFinished = { command("context_control", arrayOf("section" to sectionIndex, "control" to entry.getInt("control"), "value" to value)) })
                    }
                }
            }
        }
    }
    if (!menu.isNull("delete_count")) AlertDialog(onDismissRequest = dismiss, title = { Text(tr("Delete Tracks?")) },
        text = { Text(tr("%{count} clips are about to be deleted, are you sure?", "count" to menu.getInt("delete_count"))) },
        confirmButton = { TextButton(enabled = enabled, onClick = { command("context_delete", emptyArray()) }) { Text(tr("Delete")) } },
        dismissButton = { TextButton(enabled = enabled, onClick = dismiss) { Text(tr("Cancel")) } })
    else AdaptiveMenu(expanded = true, bottomSheet = bottomSheet, dismiss = dismiss,
        offset = origin + DpOffset(menu.getDouble("x").dp, menu.getDouble("y").dp), atPoint = true, content = content)
}

/** Search eligibility and matching are the same Rust selector contract used by GTK. */
@Composable
internal fun ChoiceMenuItems(labels: List<String>, selected: Int = -1, radioRows: Boolean = false,
    enabled: Boolean = true, select: (Int) -> Unit) {
    var query by remember { mutableStateOf("") }
    val encoded = remember(labels) { JSONArray(labels).toString() }
    val matches = remember(encoded, query) { JSONArray(NativeLayout.matchingChoices(encoded, query)) }
    if (NativeLayout.choiceSearchable(labels.size)) {
        val width = if (LocalMenuBottomSheet.current || radioRows) Modifier.fillMaxWidth() else Modifier.widthIn(min = 240.dp)
        OutlinedTextField(value = query, onValueChange = { query = it }, singleLine = true, enabled = enabled,
            label = { Text(tr("Search")) }, modifier = Modifier.padding(12.dp).then(width))
    }
    for (index in 0 until matches.length()) {
        val choice = matches.getInt(index)
        if (radioRows || selected >= 0) Row(
            Modifier.fillMaxWidth().selectable(selected = choice == selected, enabled = enabled, role = Role.RadioButton,
                onClick = { select(choice) }).heightIn(min = 48.dp).padding(horizontal = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            RadioButton(selected = choice == selected, enabled = enabled, onClick = null)
            Text(labels[choice])
        } else DropdownMenuItem(text = { Text(labels[choice]) }, enabled = enabled, onClick = { select(choice) })
    }
}
